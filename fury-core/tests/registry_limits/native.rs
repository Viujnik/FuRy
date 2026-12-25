use super::snapshots::boundary_models;
use fury_core::{
    error::FuryError,
    schema::registry::{ModelSchema, SchemaRegistry},
};
use std::{fs, path::PathBuf, process::Command, sync::Arc};

const CACHE: &str = ".fury_registry.bin";
const CHILD_DIR: &str = "FURY_TEST_REGISTRY_PRIVATE_DIR";

struct PrivateDirectory(PathBuf);

impl Drop for PrivateDirectory {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn legacy_cache_policies_in_private_directory() {
    let path = std::env::temp_dir().join(format!("fury-registry-{}", uuid::Uuid::new_v4()));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&path).unwrap();
    let directory = PrivateDirectory(path);
    let output = Command::new(std::env::current_exe().unwrap())
        .current_dir(&directory.0)
        .env(CHILD_DIR, directory.0.canonicalize().unwrap())
        .args([
            "--exact",
            "native::legacy_cache_child",
            "--ignored",
            "--nocapture",
        ])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains("1 passed"), "{stdout}");
    assert!(stderr.contains("registry persist failed"), "{stderr}");
    assert!(stderr.contains("registration failed"), "{stderr}");
}

#[test]
#[ignore = "only run by legacy_cache_policies_in_private_directory"]
fn legacy_cache_child() {
    let Some(path) = std::env::var_os(CHILD_DIR) else {
        return;
    };
    assert_eq!(
        std::env::current_dir().unwrap().canonicalize().unwrap(),
        PathBuf::from(path)
    );
    assert!(fs::read_dir(".").unwrap().next().is_none());
    for width in [162, 163, 164] {
        let models = boundary_models(width);
        let expected = bincode::serialize(&models).unwrap();
        for required in [false, true] {
            let registry = SchemaRegistry::default();
            for model in &models[..3] {
                registry.register_in_memory(model.clone(), false).unwrap();
            }
            let previous = SchemaRegistry::encode_schemas(&models[..3]).unwrap();
            fs::write(CACHE, &previous).unwrap();
            let before = registry.get_all_schemas();
            let result = registry.register_with_cache(models[3].clone(), required);
            if width == 164 {
                assert!(matches!(result, Err(FuryError::InvalidSchema(_))));
                assert_eq!(registry.revision(), Some(3));
                assert_eq!(registry.len(), 3);
                assert!(before
                    .iter()
                    .zip(registry.get_all_schemas())
                    .all(|(a, b)| Arc::ptr_eq(a, &b)));
                assert!(fs::read(CACHE).unwrap() == previous);
                registry.register(models[3].clone());
                assert_eq!(registry.revision(), Some(3));
            } else {
                result.unwrap();
                assert_eq!(registry.revision(), Some(4));
                assert_eq!(registry.len(), 4);
                assert!(fs::read(CACHE).unwrap() == expected);
                assert_eq!(
                    SchemaRegistry::load_from_file(CACHE)
                        .unwrap()
                        .get_all_schemas(),
                    registry.get_all_schemas()
                );
            }
            assert_eq!(fs::read_dir(".").unwrap().count(), 1);
        }
    }

    let registry = SchemaRegistry::new();
    assert_eq!(registry.len(), 3);
    let old = registry.get("S0").unwrap();
    let previous = fs::read(CACHE).unwrap();
    fs::write(
        "oversized",
        bincode::serialize(&boundary_models(164)).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        SchemaRegistry::load_from_file("oversized"),
        Err(FuryError::InvalidSchema(_))
    ));
    fs::remove_file("oversized").unwrap();
    let clean = SchemaRegistry::default();
    assert!(clean.is_empty());
    clean.insert(ModelSchema::new("Memory", vec![])).unwrap();
    clean
        .insert_stable(ModelSchema::new("Memory", vec![]))
        .unwrap();
    let snapshot = clean.get_all_schemas();
    let bytes = SchemaRegistry::encode_schemas(snapshot.iter().map(AsRef::as_ref)).unwrap();
    assert_eq!(clean.revision(), Some(2));
    assert_eq!(clean.list_models(), ["Memory"]);
    assert!(fs::read(CACHE).unwrap() == previous);
    assert!(bytes != previous);
    assert_eq!(fs::read_dir(".").unwrap().count(), 1);
    let replacement = ModelSchema::new("S0", vec![]);
    for required in [true, false] {
        assert!(registry
            .register_stable_with_cache(replacement.clone(), required)
            .is_err());
    }
    assert!(fs::read(CACHE).unwrap() == previous);
    assert_eq!(registry.revision(), Some(1));

    // Keep the old artifact in place inside the directory that blocks rename.
    fs::rename(CACHE, "previous").unwrap();
    fs::create_dir(CACHE).unwrap();
    let saved = std::path::Path::new(CACHE).join("previous");
    fs::rename("previous", &saved).unwrap();
    let error = registry
        .register_with_cache(replacement.clone(), true)
        .unwrap_err();
    assert!(
        matches!(error, FuryError::InvalidSchema(message) if message.contains("save registry"))
    );
    assert_eq!(registry.revision(), Some(1));
    assert!(Arc::ptr_eq(&old, &registry.get("S0").unwrap()));
    assert!(fs::read(&saved).unwrap() == previous);
    assert_eq!(fs::read_dir(".").unwrap().count(), 1);
    registry
        .register_with_cache(replacement.clone(), false)
        .unwrap();
    assert_eq!(registry.revision(), Some(2));
    assert_eq!(registry.get("S0").as_deref(), Some(&replacement));
    assert!(fs::read(&saved).unwrap() == previous);
    assert_eq!(fs::read_dir(".").unwrap().count(), 1);
    assert!(registry
        .register_stable_with_cache(replacement.clone(), true)
        .is_err());
    registry
        .register_stable_with_cache(replacement, false)
        .unwrap();
    assert_eq!(registry.revision(), Some(3));
    assert!(fs::read(&saved).unwrap() == previous);
    assert_eq!(fs::read_dir(".").unwrap().count(), 1);
}
