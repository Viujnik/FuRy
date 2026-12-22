use super::{invalid, MAX_FIELDS, MAX_MODELS, MAX_REGISTRY_BYTES, MAX_TYPE_DEPTH};
use crate::error::Result;

// Wire representation of Vec<ModelSchema> (fixed-width bincode 1.x), excluding the skipped index.
// Keep this scanner in sync with FieldType/FieldSchema and guard it with roundtrip tests.
/// Walk the fixed-width bincode layout before deserialization can allocate it.
pub(super) fn preflight_registry(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_REGISTRY_BYTES {
        return Err(invalid("registry byte limit exceeded"));
    }
    struct Scan<'a> {
        rest: &'a [u8],
    }
    impl<'a> Scan<'a> {
        /// Advance the bounded scanner cursor and return the next exact byte range.
        fn take(&mut self, n: usize) -> Result<&'a [u8]> {
            if n > self.rest.len() {
                return Err(invalid("truncated registry"));
            }
            let (head, tail) = self.rest.split_at(n);
            self.rest = tail;
            Ok(head)
        }
        /// Read a fixed-width count and reject values over the caller's limit.
        fn count(&mut self, max: usize) -> Result<usize> {
            let n = u64::from_le_bytes(self.take(8)?.try_into().unwrap());
            if n > max as u64 {
                return Err(invalid("registry count or string limit exceeded"));
            }
            Ok(n as usize)
        }
        /// Read and validate a length-prefixed schema or field name.
        fn name(&mut self) -> Result<()> {
            let n = self.count(255)?;
            if n == 0 {
                return Err(invalid("empty schema or field name"));
            }
            std::str::from_utf8(self.take(n)?).map_err(|_| invalid("invalid registry UTF-8"))?;
            Ok(())
        }
        /// Scan a field type by its bincode tag, recursing only into supported container shapes.
        fn ty(&mut self, depth: usize) -> Result<()> {
            if depth > MAX_TYPE_DEPTH {
                return Err(invalid("schema nesting limit exceeded"));
            }
            match u32::from_le_bytes(self.take(4)?.try_into().unwrap()) {
                0..=15 => Ok(()),
                16 => self.ty(depth + 1),
                17 => {
                    self.ty(depth + 1)?;
                    self.ty(depth + 1)
                }
                18 => self.name(),
                _ => Err(invalid("unknown schema type")),
            }
        }
    }
    let mut s = Scan { rest: bytes };
    let models = s.count(MAX_MODELS)?;
    for _ in 0..models {
        s.name()?;
        let fields = s.count(MAX_FIELDS)?;
        for _ in 0..fields {
            s.name()?;
            s.ty(0)?;
            if s.take(1)?[0] > 1 {
                return Err(invalid("invalid nullable flag"));
            }
        }
    }
    if !s.rest.is_empty() {
        return Err(invalid("trailing registry bytes"));
    }
    Ok(())
}
