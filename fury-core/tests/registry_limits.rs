#[cfg(not(target_arch = "wasm32"))]
#[path = "registry_limits/native.rs"]
mod native;
#[path = "registry_limits/snapshots.rs"]
mod snapshots;
mod support;

use fury_core::error::FuryError;
use fury_core::schema::registry::{FieldSchema, FieldType, ModelSchema, SchemaRegistry};
use std::cell::Cell;
use std::sync::Arc;
use support::{row_models, ROW_CACHE, ROW_JSON};

#[test]
fn restored_models_resolve_names_and_preserve_the_stored_shape() {
    let models = row_models();
    for model in &models {
        model.validate().unwrap();
        assert_eq!(model, &models[0]);
        for (index, name) in ["id", "qty"].iter().enumerate() {
            assert_eq!(model.field_index(name), Some(index));
            assert_eq!(model.find_field(name), Some(&model.fields()[index]));
        }
        assert_eq!(model.field_index("missing"), None);
        assert_eq!(model.find_field("missing"), None);
        assert_eq!(serde_json::to_string(model.as_ref()).unwrap(), ROW_JSON);
        assert_eq!(bincode::serialize(model.as_ref()).unwrap(), &ROW_CACHE[8..]);
        assert_eq!(
            SchemaRegistry::encode_schemas([model.as_ref()]).unwrap(),
            ROW_CACHE
        );
    }
    let extra = ROW_JSON.replacen('{', r#"{"future":true,"field_index":{},"#, 1);
    let model: ModelSchema = serde_json::from_str(&extra).unwrap();
    assert_eq!(model.field_index("id"), Some(0));
    assert!(serde_json::from_str::<ModelSchema>(r#"{"name":"Row"}"#).is_err());
    assert!(bincode::deserialize::<ModelSchema>(&ROW_CACHE[8..57]).is_err());
}

#[test]
fn duplicate_fields_fail_validation_without_publishing() {
    let registry = SchemaRegistry::new();
    registry.import_cache(ROW_CACHE).unwrap();
    let before = registry.get("Row").unwrap();
    let revision = registry.revision();
    let duplicate: ModelSchema = serde_json::from_str(&ROW_JSON.replace("qty", "id")).unwrap();
    assert_eq!(duplicate.field_index("id"), Some(1));
    assert!(matches!(
        duplicate.validate(),
        Err(FuryError::InvalidSchema(_))
    ));
    let cache = bincode::serialize(&[&duplicate]).unwrap();
    assert!(matches!(
        registry.register_in_memory(duplicate, false),
        Err(FuryError::InvalidSchema(_))
    ));
    assert!(matches!(
        registry.import_cache(&cache),
        Err(FuryError::InvalidSchema(_))
    ));
    assert_eq!(registry.revision(), revision);
    assert_eq!(registry.len(), 1);
    assert!(Arc::ptr_eq(&before, &registry.get("Row").unwrap()));
}

#[test]
#[ignore = "manual paired release timing, run with --ignored --nocapture"]
fn measure_model_restoration() {
    use std::{hint::black_box, time::Instant};

    fn measure(label: &str, mut operation: impl FnMut()) {
        for _ in 0..1_000 {
            operation();
        }
        for batch in 1..=15 {
            let start = Instant::now();
            for _ in 0..5_000 {
                operation();
            }
            println!("{label},{batch},{}", start.elapsed().as_nanos());
        }
    }

    let fields: Vec<_> = (0..32)
        .map(|i| FieldSchema::new(format!("field_{i}"), FieldType::Int64, false))
        .collect();
    let construct = || ModelSchema::new("Row", black_box(&fields).clone());
    let cache = SchemaRegistry::encode_schemas([&construct()]).unwrap();
    let mut duplicates = fields.clone();
    duplicates[31] = fields[0].clone();
    let invalid = bincode::serialize(&ModelSchema::new("Row", duplicates)).unwrap();
    measure("new", || {
        black_box(construct());
    });
    measure("register", || {
        let registry = SchemaRegistry::new();
        registry.register_in_memory(construct(), false).unwrap();
        assert_eq!(
            black_box(registry.get("Row").unwrap().field_index("field_31")),
            Some(31)
        );
    });
    measure("import", || {
        let registry = SchemaRegistry::new();
        registry.import_cache(black_box(&cache)).unwrap();
        assert_eq!(
            black_box(registry.get("Row").unwrap().field_index("field_31")),
            Some(31)
        );
    });
    measure("invalid_decode", || {
        let model: ModelSchema = bincode::deserialize(black_box(&invalid)).unwrap();
        black_box(model);
    });
    measure("invalid_decode_validate", || {
        let model: ModelSchema = bincode::deserialize(black_box(&invalid)).unwrap();
        assert!(black_box(model.validate()).is_err());
    });
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_directory_is_not_a_registry_cache() {
    let executable = std::env::current_exe().unwrap();
    let directory = executable.parent().unwrap();
    let error = SchemaRegistry::load_from_file(directory).err().unwrap();
    assert!(error.to_string().contains("must be a regular file"));
}

#[test]
fn encoding_checks_the_model_count_while_collecting() {
    let schema = ModelSchema::new("Reading", vec![]);
    let observed = Cell::new(0);
    let models = std::iter::repeat_n(&schema, 5_000).inspect(|_| {
        observed.set(observed.get() + 1);
    });

    let result = SchemaRegistry::encode_schemas(models);

    assert!(result.unwrap_err().to_string().contains("too many schemas"));
    assert_eq!(observed.get(), 4_097);
}

#[test]
fn a_failed_cache_import_preserves_the_existing_schema() {
    let original = ModelSchema::new(
        "Reading",
        vec![FieldSchema::new("value", FieldType::Int64, false)],
    );
    let revised = ModelSchema::new(
        "Reading",
        vec![FieldSchema::new("label", FieldType::String, true)],
    );
    let registry = SchemaRegistry::default();
    registry
        .import_cache(&SchemaRegistry::encode_schemas([&original]).unwrap())
        .unwrap();
    let encoding = SchemaRegistry::encode_schemas([&revised]).unwrap();
    let incomplete = &encoding[..encoding.len() - 1];

    let observer = registry.clone();
    let before = observer.revision().unwrap();
    assert!(registry.import_cache(incomplete).is_err());
    assert_eq!(observer.revision(), Some(before));
    assert_eq!(registry.get("Reading").as_deref(), Some(&original));

    registry.import_cache(&encoding).unwrap();
    assert_ne!(observer.revision(), Some(before));
    assert_eq!(registry.get("Reading").as_deref(), Some(&revised));
    assert!(registry
        .get("Reading")
        .unwrap()
        .find_field("label")
        .is_some());
    let before_remove = observer.revision();
    assert!(registry.remove("absent").is_none());
    assert_eq!(observer.revision(), before_remove);
    assert!(registry.remove("Reading").is_some());
    assert_ne!(observer.revision(), before_remove);
}
