use fury_core::{
    error::{FuryError, Result},
    schema::registry::{FieldSchema, FieldType, ModelSchema, SchemaRegistry},
};
use std::sync::{Arc, Barrier};

fn field(name: &str) -> FieldSchema {
    FieldSchema::new(name, FieldType::Int64, false)
}

fn model(name: &str, value: &str) -> ModelSchema {
    ModelSchema::new(name, vec![field(value)])
}

// The application selects from one sorted capture. Repeated IDs reach the
// canonical encoder twice, so it rejects them instead of silently deduplicating.
fn export_selected(registry: &SchemaRegistry, ids: &[&str]) -> Result<Vec<u8>> {
    let snapshot = registry.get_all_schemas();
    if ids.len() > snapshot.len() {
        return Err(FuryError::InvalidSchema(
            "too many requested model IDs".into(),
        ));
    }
    let selected = ids
        .iter()
        .map(|&id| {
            snapshot
                .binary_search_by_key(&id, |schema| schema.name())
                .map(|index| snapshot[index].as_ref())
                .map_err(|_| FuryError::SchemaNotFound(id.into()))
        })
        .collect::<Result<Vec<_>>>()?;
    SchemaRegistry::encode_schemas(selected)
}

pub(super) fn boundary_models(last_width: usize) -> Vec<ModelSchema> {
    (0..4)
        .map(|i| {
            let fields = (0..4096)
                .map(|j| {
                    let width = if i == 3 && j == 4095 { last_width } else { 243 };
                    field(&format!("{j:0width$}"))
                })
                .collect();
            ModelSchema::new(format!("S{i}"), fields)
        })
        .collect()
}

#[test]
fn memory_and_export_have_independent_limits() {
    for width in [162, 163, 164] {
        let models = boundary_models(width);
        let expected = bincode::serialize(&models).unwrap();
        assert_eq!(expected.len(), 4_194_304 + width - 163);
        let registry = SchemaRegistry::default();
        for schema in &models {
            registry.insert(schema.clone()).unwrap();
        }
        let last = registry.get("S3").unwrap();
        let exported = export_selected(&registry, &["S3", "S2", "S1", "S0"]);
        let imported = SchemaRegistry::default();
        let result = imported.import_cache(&expected);
        if width == 164 {
            assert!(matches!(exported, Err(FuryError::InvalidSchema(_))));
            assert!(matches!(result, Err(FuryError::InvalidSchema(_))));
            assert!(imported.is_empty());
            assert_eq!(imported.revision(), Some(0));
        } else {
            assert!(exported.unwrap() == expected);
            result.unwrap();
            assert_eq!(imported.get_all_schemas(), registry.get_all_schemas());
        }
        assert_eq!(registry.len(), 4);
        assert_eq!(registry.revision(), Some(4));
        assert!(Arc::ptr_eq(&last, &registry.get("S3").unwrap()));
        let selected = export_selected(&registry, &["S3"]).unwrap();
        assert!(selected == bincode::serialize(&models[3..]).unwrap());
        assert_eq!(selected.len(), 1_048_602 + width - 243);
    }
}

#[test]
fn split_import_and_replacement_preserve_the_old_snapshot() {
    let models = boundary_models(164);
    let registry = SchemaRegistry::default();
    for (half, size) in models.chunks(2).zip([2_097_196, 2_097_117]) {
        let bytes = SchemaRegistry::encode_schemas(half).unwrap();
        assert_eq!(bytes.len(), size);
        registry.import_cache(&bytes).unwrap();
    }
    let snapshot = registry.get_all_schemas();
    let before = registry.get("S3").unwrap();
    assert_eq!(registry.revision(), Some(2));
    assert!(matches!(
        SchemaRegistry::encode_schemas(snapshot.iter().map(AsRef::as_ref)),
        Err(FuryError::InvalidSchema(_))
    ));
    let shorter = boundary_models(163).pop().unwrap();
    assert!(matches!(
        registry.insert_stable(shorter.clone()),
        Err(FuryError::InvalidSchema(_))
    ));
    assert_eq!(registry.revision(), Some(2));
    assert!(Arc::ptr_eq(&before, &registry.get("S3").unwrap()));
    registry.insert(shorter).unwrap();
    assert_eq!(registry.revision(), Some(3));
    assert_eq!(
        export_selected(&registry, &["S0", "S1", "S2", "S3"])
            .unwrap()
            .len(),
        4_194_304
    );
    assert_eq!(snapshot[3].fields()[4095].name().len(), 164);
    assert_eq!(registry.get("S3").unwrap().fields()[4095].name().len(), 163);
}

#[test]
fn stable_identity_and_explicit_selection() {
    let registry = SchemaRegistry::default();
    let observer = registry.clone();
    let row = model("Row", "id");
    registry.insert_stable(row.clone()).unwrap();
    let old = observer.get("Row").unwrap();
    registry.insert_stable(row.clone()).unwrap();
    registry.insert(row.clone()).unwrap();
    assert_eq!(observer.revision(), Some(3));
    let before = observer.get("Row").unwrap();
    for changed in [
        model("Row", "qty"),
        ModelSchema::new("Row", vec![FieldSchema::new("id", FieldType::Int32, false)]),
        ModelSchema::new("Row", vec![FieldSchema::new("id", FieldType::Int64, true)]),
        ModelSchema::new("Row", vec![field("id"), field("qty")]),
    ] {
        assert!(matches!(
            registry.insert_stable(changed),
            Err(FuryError::InvalidSchema(_))
        ));
    }
    assert!(matches!(
        registry.insert(ModelSchema::new("Row", vec![field("id"), field("id")])),
        Err(FuryError::InvalidSchema(_))
    ));
    assert_eq!(observer.revision(), Some(3));
    assert!(Arc::ptr_eq(&before, &observer.get("Row").unwrap()));
    registry.insert(model("Row", "qty")).unwrap();
    assert_eq!(observer.revision(), Some(4));
    assert_eq!(old.field_index("id"), Some(0));
    assert_eq!(observer.get("Row").unwrap().field_index("id"), None);
    registry.insert(model("Other", "id")).unwrap();
    registry.insert(model("Unrelated", "id")).unwrap();
    let ordered = ModelSchema::new("Pair", vec![field("a"), field("b")]);
    registry.insert_stable(ordered).unwrap();
    let reversed = ModelSchema::new("Pair", vec![field("b"), field("a")]);
    assert!(matches!(
        registry.insert_stable(reversed),
        Err(FuryError::InvalidSchema(_))
    ));
    let bytes = export_selected(&observer, &["Row", "Other"]).unwrap();
    assert_eq!(
        bytes,
        export_selected(&registry, &["Other", "Row"]).unwrap()
    );
    let restored = SchemaRegistry::default();
    restored.import_cache(&bytes).unwrap();
    assert_eq!(restored.list_models(), ["Other", "Row"]);
    assert!(matches!(
        export_selected(&registry, &["Row", "missing"]),
        Err(FuryError::SchemaNotFound(_))
    ));
    assert!(matches!(
        export_selected(&registry, &["Row", "Other", "Row"]),
        Err(FuryError::InvalidSchema(_))
    ));
    assert_eq!(registry.revision(), Some(7));
}

#[test]
fn model_count_limits_apply_to_import_and_registration() {
    let models: Vec<_> = (0..=4096)
        .map(|i| ModelSchema::new(i.to_string(), vec![]))
        .collect();
    let bytes = SchemaRegistry::encode_schemas(&models[..4096]).unwrap();
    let registry = SchemaRegistry::default();
    registry.import_cache(&bytes).unwrap();
    assert_eq!(registry.len(), 4096);
    let extra = &models[4096];
    assert!(matches!(
        SchemaRegistry::encode_schemas(&models),
        Err(FuryError::InvalidSchema(_))
    ));
    assert!(matches!(
        registry.insert(extra.clone()),
        Err(FuryError::InvalidSchema(_))
    ));
    assert!(matches!(
        registry.insert_stable(extra.clone()),
        Err(FuryError::InvalidSchema(_))
    ));
    assert!(matches!(
        registry.import_cache(&bincode::serialize(&models).unwrap()),
        Err(FuryError::InvalidSchema(_))
    ));
    let additional = SchemaRegistry::encode_schemas([&model("0", "changed"), extra]).unwrap();
    assert!(matches!(
        registry.import_cache(&additional),
        Err(FuryError::InvalidSchema(_))
    ));
    assert_eq!(registry.revision(), Some(1));
    assert_eq!(registry.get("0").unwrap().fields_count(), 0);
    assert_eq!(registry.len(), 4096);
    registry.insert(model("0", "changed")).unwrap();
    assert_eq!(registry.revision(), Some(2));
}

#[test]
fn byte_lengths_and_nesting_are_checked_on_both_sides() {
    let name = "я".repeat(127);
    let nested = |depth| (0..depth).fold(FieldType::Int64, |ty, _| FieldType::List(Box::new(ty)));
    let good = format!("{name}a");
    let bad = format!("{name}я");
    assert_eq!((good.len(), bad.len()), (255, 256));
    let valid = ModelSchema::new(
        &good,
        vec![
            FieldSchema::new(&good, nested(16), false),
            FieldSchema::new("opaque", FieldType::Object(good.clone()), true),
        ],
    );
    let registry = SchemaRegistry::default();
    registry
        .import_cache(&SchemaRegistry::encode_schemas([&valid]).unwrap())
        .unwrap();
    assert_eq!(registry.get(&good).as_deref(), Some(&valid));
    for invalid in [
        model(&bad, "id"),
        model("Row", &bad),
        ModelSchema::new(
            "Row",
            vec![FieldSchema::new("id", FieldType::Object(bad), false)],
        ),
        ModelSchema::new("Row", vec![FieldSchema::new("id", nested(17), false)]),
        ModelSchema::new("Row", (0..4097).map(|i| field(&i.to_string())).collect()),
    ] {
        assert!(matches!(
            registry.insert(invalid.clone()),
            Err(FuryError::InvalidSchema(_))
        ));
        assert!(matches!(
            SchemaRegistry::encode_schemas([&invalid]),
            Err(FuryError::InvalidSchema(_))
        ));
        assert!(matches!(
            registry.import_cache(&bincode::serialize(&[invalid]).unwrap()),
            Err(FuryError::InvalidSchema(_))
        ));
        assert_eq!(registry.revision(), Some(1));
        assert_eq!(registry.get(&good).as_deref(), Some(&valid));
    }
}

#[test]
fn all_type_tags_and_malformed_caches() {
    use FieldType::*;
    let types = [
        Int8,
        Int16,
        Int32,
        Int64,
        UInt8,
        UInt16,
        UInt32,
        UInt64,
        Float32,
        Float64,
        Bool,
        String,
        Bytes,
        DateTime,
        Date,
        Uuid,
        List(Box::new(Int64)),
        Map(Box::new(String), Box::new(Bool)),
        Object("Row".into()),
    ];
    let registry = SchemaRegistry::default();
    registry.import_cache(super::ROW_CACHE).unwrap();
    let original = registry.get("Row").unwrap();
    let mut invalid = super::ROW_CACHE.to_vec();
    invalid.push(0);
    assert!(registry.import_cache(&invalid).is_err());
    let mut invalid = super::ROW_CACHE.to_vec();
    *invalid.last_mut().unwrap() = 2;
    assert!(registry.import_cache(&invalid).is_err());
    let mut invalid = super::ROW_CACHE.to_vec();
    invalid[16] = 0xff;
    assert!(registry.import_cache(&invalid).is_err());
    let mut invalid = super::ROW_CACHE.to_vec();
    invalid[37..41].copy_from_slice(&19u32.to_le_bytes());
    assert!(registry.import_cache(&invalid).is_err());
    assert!(registry
        .import_cache(&bincode::serialize(&[&*original, &*original][..]).unwrap())
        .is_err());
    assert_eq!(registry.revision(), Some(1));
    assert!(Arc::ptr_eq(&original, &registry.get("Row").unwrap()));
    for (tag, ty) in types.into_iter().enumerate() {
        let schema = ModelSchema::new("Row", vec![FieldSchema::new("id", ty, true)]);
        let bytes = SchemaRegistry::encode_schemas([&schema]).unwrap();
        assert_eq!(&bytes[37..41], &(tag as u32).to_le_bytes());
        registry.import_cache(&bytes).unwrap();
        assert_eq!(registry.get("Row").as_deref(), Some(&schema));
    }
}

#[test]
fn concurrent_snapshots_never_mix_atomic_imports() {
    let registry = SchemaRegistry::default();
    let generation = |name: &str| {
        let rows: Vec<_> = (0..32).map(|i| model(&format!("S{i}"), name)).collect();
        SchemaRegistry::encode_schemas(&rows).unwrap()
    };
    let a = generation("a");
    let b = generation("b");
    registry.import_cache(&a).unwrap();
    let retained = registry.get_all_schemas();
    let start = Barrier::new(3);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            start.wait();
            for i in 0..500 {
                registry
                    .import_cache(if i % 2 == 0 { &b } else { &a })
                    .unwrap();
            }
        });
        for _ in 0..2 {
            scope.spawn(|| {
                start.wait();
                for _ in 0..500 {
                    let snapshot = registry.get_all_schemas();
                    let bytes =
                        SchemaRegistry::encode_schemas(snapshot.iter().map(AsRef::as_ref)).unwrap();
                    assert!(bytes == a || bytes == b);
                }
            });
        }
    });
    assert_eq!(registry.revision(), Some(501));
    assert_eq!(
        SchemaRegistry::encode_schemas(retained.iter().map(AsRef::as_ref)).unwrap(),
        a
    );
    assert!(!Arc::ptr_eq(&retained[0], &registry.get("S0").unwrap()));
}

#[test]
fn concurrent_stable_inserts_publish_only_one_shape() {
    let registry = SchemaRegistry::default();
    let start = Barrier::new(2);
    let (a, b) = std::thread::scope(|scope| {
        let run = |name| {
            let schema = model("Row", name);
            start.wait();
            registry.insert_stable(schema)
        };
        let first = scope.spawn(move || run("a"));
        let second = scope.spawn(move || run("b"));
        (first.join().unwrap(), second.join().unwrap())
    });
    let winner = match (a, b) {
        (Ok(()), Err(FuryError::InvalidSchema(_))) => "a",
        (Err(FuryError::InvalidSchema(_)), Ok(())) => "b",
        other => panic!("unexpected results: {other:?}"),
    };
    assert_eq!(registry.revision(), Some(1));
    assert_eq!(registry.get("Row").as_deref(), Some(&model("Row", winner)));
}
