mod cache;
mod model;

pub use super::field::FieldType;
pub use model::{FieldSchema, ModelSchema};

use crate::error::{FuryError, Result};
use bincode::Options;
use cache::preflight_registry;
use parking_lot::RwLock;
use std::collections::{HashMap, HashSet};
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

const MAX_REGISTRY_BYTES: usize = 4 * 1024 * 1024;
const MAX_MODELS: usize = 4096;
const MAX_FIELDS: usize = 4096;
const MAX_TYPE_DEPTH: usize = 16;
#[cfg(not(target_arch = "wasm32"))]
const REGISTRY_CACHE_FILE: &str = ".fury_registry.bin";
static GLOBAL_REGISTRY: OnceLock<SchemaRegistry> = OnceLock::new();

/// Returns the process-wide registry for this runtime.
pub fn get_global_registry() -> &'static SchemaRegistry {
    GLOBAL_REGISTRY.get_or_init(SchemaRegistry::new)
}

/// Thread-safe runtime registry whose schemas are shared by readers.
#[derive(Clone, Default)]
pub struct SchemaRegistry {
    inner: Arc<RegistryState>,
}

#[derive(Default)]
struct RegistryState {
    schemas: RwLock<HashMap<String, Arc<ModelSchema>>>,
    revision: AtomicUsize,
}

#[derive(PartialEq, Eq)]
enum CachePolicy {
    MemoryOnly,
    BestEffort,
    Required,
}

impl CachePolicy {
    fn for_export(required: bool) -> Self {
        if required {
            Self::Required
        } else {
            Self::BestEffort
        }
    }
}

impl SchemaRegistry {
    /// The maximum number of bytes in an encoded registry.
    pub const MAX_ENCODED_BYTES: usize = MAX_REGISTRY_BYTES;

    /// Loads the working-directory cache when present and valid.
    #[must_use]
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        if let Ok(registry) = Self::load_from_file(REGISTRY_CACHE_FILE) {
            return registry;
        }
        Self::default()
    }

    /// Insert or replace a model in memory, without loading or exporting a cache.
    ///
    /// Clones share the change. Every success advances the revision once, even
    /// for an identical model. Invalid schemas and new names beyond the model
    /// limit return `InvalidSchema` without changing the registry.
    pub fn insert(&self, schema: ModelSchema) -> Result<()> {
        self.register_in_memory(schema, false)
    }

    /// Like [Self::insert], but reject a different descriptor under an existing name.
    ///
    /// Identity includes field order, names, types and nullability. A conflict
    /// returns `InvalidSchema` and preserves the existing model and revision.
    pub fn insert_stable(&self, schema: ModelSchema) -> Result<()> {
        self.register_in_memory(schema, true)
    }

    /// Registers a valid model and attempts to persist the native cache.
    pub fn register(&self, schema: ModelSchema) {
        if let Err(error) = self.register_with_cache(schema, false) {
            eprintln!("[fury] registration failed: {error}");
        }
    }

    /// Registers a valid model and persists the working-directory cache.
    /// Encoding failure prevents registration in either mode. A failed native
    /// write prevents registration if required, otherwise it logs and publishes
    /// in memory. On wasm32 optional registration skips I/O and required fails.
    pub fn register_with_cache(&self, schema: ModelSchema, require_cache: bool) -> Result<()> {
        self.save_schema(schema, CachePolicy::for_export(require_cache), false)
    }

    /// Register an explicit schema ID. Reuse requires an identical descriptor.
    pub fn register_stable_with_cache(
        &self,
        schema: ModelSchema,
        require_cache: bool,
    ) -> Result<()> {
        self.save_schema(schema, CachePolicy::for_export(require_cache), true)
    }

    /// Register a schema without reading or writing a cache.
    /// A stable registration rejects an existing ID with a different descriptor.
    pub fn register_in_memory(&self, schema: ModelSchema, stable: bool) -> Result<()> {
        self.save_schema(schema, CachePolicy::MemoryOnly, stable)
    }

    /// Cache generation shared by clones. At saturation callers must look up every schema.
    pub fn revision(&self) -> Option<usize> {
        let revision = self.inner.revision.load(Ordering::Acquire);
        (revision != usize::MAX).then_some(revision)
    }

    // Writers hold the schema map lock through both the mutation and this update.
    fn mark_changed(&self) {
        let revision = self.inner.revision.load(Ordering::Relaxed);
        self.inner
            .revision
            .store(revision.saturating_add(1), Ordering::Release);
    }

    fn save_schema(&self, schema: ModelSchema, cache: CachePolicy, stable: bool) -> Result<()> {
        schema.validate()?;
        let mut map = self.inner.schemas.write();
        if stable
            && map
                .get(schema.name())
                .is_some_and(|old| old.as_ref() != &schema)
        {
            return Err(invalid(format!(
                "duplicate schema ID '{}' with different fields; use a new version",
                schema.name(),
            )));
        }
        if map.len() >= MAX_MODELS && !map.contains_key(schema.name()) {
            return Err(invalid("too many schemas"));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if cache != CachePolicy::MemoryOnly {
            let models = map
                .values()
                .map(Arc::as_ref)
                .filter(|old| old.name() != schema.name())
                .chain(std::iter::once(&schema));
            let encoded = Self::encode_schemas(models)?;
            if let Err(error) = write_cache(Path::new(REGISTRY_CACHE_FILE), &encoded) {
                if cache == CachePolicy::Required {
                    return Err(error);
                }
                eprintln!("[fury] registry persist failed: {error}");
            }
        }
        #[cfg(target_arch = "wasm32")]
        if cache == CachePolicy::Required {
            return Err(invalid("this platform has no registry cache file"));
        }
        map.insert(schema.name().to_owned(), Arc::new(schema));
        self.mark_changed();
        Ok(())
    }

    /// Read an entire validated cache and then add or replace its entries atomically.
    pub fn import_cache(&self, bytes: &[u8]) -> Result<()> {
        let parsed = Self::decode_cache(bytes)?;
        let mut map = self.inner.schemas.write();
        let added = parsed
            .iter()
            .filter(|s| !map.contains_key(s.name()))
            .count();
        if added > MAX_MODELS - map.len() {
            return Err(invalid("too many schemas"));
        }
        if parsed.is_empty() {
            return Ok(());
        }
        for schema in parsed {
            map.insert(schema.name().to_owned(), Arc::new(schema));
        }
        self.mark_changed();
        Ok(())
    }

    /// Encode the selected models in name order into caller-owned bytes.
    ///
    /// Duplicate names, invalid schemas and output larger than
    /// [Self::MAX_ENCODED_BYTES] return `InvalidSchema`. This operation does
    /// not write files or modify a registry.
    pub fn encode_schemas<'a>(
        schemas: impl IntoIterator<Item = &'a ModelSchema>,
    ) -> Result<Vec<u8>> {
        let mut schemas: Vec<_> = schemas.into_iter().take(MAX_MODELS + 1).collect();
        if schemas.len() > MAX_MODELS {
            return Err(invalid("too many schemas"));
        }
        schemas.sort_by(|a, b| a.name().cmp(b.name()));
        if schemas
            .windows(2)
            .any(|pair| pair[0].name() == pair[1].name())
        {
            return Err(invalid("duplicate model name"));
        }
        for schema in &schemas {
            schema.validate()?;
        }
        bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(MAX_REGISTRY_BYTES as u64)
            .serialize(&schemas)
            .map_err(|e| invalid(format!("registry encoding: {e}")))
    }

    fn decode_cache(bytes: &[u8]) -> Result<Vec<ModelSchema>> {
        preflight_registry(bytes)?;
        let schemas: Vec<ModelSchema> = bincode::DefaultOptions::new()
            .with_fixint_encoding()
            .with_limit(MAX_REGISTRY_BYTES as u64)
            .reject_trailing_bytes()
            .deserialize(bytes)
            .map_err(|e| invalid(format!("registry decoding: {e}")))?;
        let mut names = HashSet::with_capacity(schemas.len());
        for schema in &schemas {
            schema.validate()?;
            if !names.insert(schema.name().to_owned()) {
                return Err(invalid("duplicate model name"));
            }
        }
        Ok(schemas)
    }

    /// Load a validated native cache without changing the process-wide registry.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_from_file(path: impl AsRef<Path>) -> Result<Self> {
        use std::io::Read;
        let path = path.as_ref();
        let metadata =
            std::fs::metadata(path).map_err(|e| invalid(format!("read registry: {e}")))?;
        if !metadata.is_file() {
            return Err(invalid("registry cache must be a regular file"));
        }
        let file = std::fs::File::open(path).map_err(|e| invalid(format!("read registry: {e}")))?;
        let mut bytes = Vec::new();
        file.take((MAX_REGISTRY_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| invalid(format!("read registry: {e}")))?;
        let registry = Self::default();
        registry.import_cache(&bytes)?;
        Ok(registry)
    }

    /// Retrieves a model schema by name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Arc<ModelSchema>> {
        let map = self.inner.schemas.read();
        map.get(name).cloned()
    }

    /// Checks if a schema with the given name exists.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        let map = self.inner.schemas.read();
        map.contains_key(name)
    }

    /// Removes a schema by name and returns it if found.
    pub fn remove(&self, name: &str) -> Option<Arc<ModelSchema>> {
        let mut map = self.inner.schemas.write();
        let removed = map.remove(name);
        if removed.is_some() {
            self.mark_changed();
        }
        removed
    }

    /// Returns the number of registered schemas.
    #[must_use]
    pub fn len(&self) -> usize {
        let map = self.inner.schemas.read();
        map.len()
    }

    /// Returns `true` if no schemas are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let map = self.inner.schemas.read();
        map.is_empty()
    }

    /// Returns a list of all registered model names.
    #[must_use]
    pub fn list_models(&self) -> Vec<String> {
        let mut names: Vec<_> = self.inner.schemas.read().keys().cloned().collect();
        names.sort();
        names
    }

    /// Capture all current models in name order under one read lock.
    ///
    /// The returned Arcs retain their descriptors across later updates. Select
    /// all requested names from this one capture before calling [Self::encode_schemas].
    #[must_use]
    pub fn get_all_schemas(&self) -> Vec<Arc<ModelSchema>> {
        let mut schemas: Vec<_> = {
            let map = self.inner.schemas.read();
            map.values().cloned().collect()
        };
        schemas.sort_by(|a, b| a.name().cmp(b.name()));
        schemas
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write_cache(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let temp = path.with_file_name(format!(".fury-registry-{}.tmp", uuid::Uuid::new_v4()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| invalid(format!("create registry temporary file: {e}")))?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.map_err(|e| invalid(format!("save registry: {e}")))
}

/// Create a schema error with its diagnostic text.
fn invalid(message: impl Into<Box<str>>) -> FuryError {
    FuryError::InvalidSchema(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revision_stays_saturated_across_successful_inserts() {
        let registry = SchemaRegistry::default();
        let observer = registry.clone();
        registry
            .inner
            .revision
            .store(usize::MAX - 1, Ordering::Relaxed);
        registry.insert(ModelSchema::new("Row", vec![])).unwrap();
        assert_eq!(observer.revision(), None);
        registry
            .insert_stable(ModelSchema::new("Row", vec![]))
            .unwrap();
        assert_eq!(observer.revision(), None);
        assert_eq!(observer.len(), 1);
    }
}
