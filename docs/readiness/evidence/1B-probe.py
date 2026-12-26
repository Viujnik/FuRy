"""Run from the root with a trusted FuRy revision. Writes per-round timings to stdout."""
import io
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

PROBE = r"""
#[cfg(test)]
mod timing {
    use super::*;
    use std::{sync::Barrier, time::Instant};

    pub(super) static HOLD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    pub(super) static SYNC: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    pub(super) static READY: OnceLock<Barrier> = OnceLock::new();

    fn model(i: usize) -> ModelSchema {
        let fields = (0..4096).map(|j| {
            let width = if i == 3 && j == 4095 { 163 } else { 243 };
            FieldSchema::new(format!("{j:0width$}"), FieldType::Int64, false)
        }).collect();
        ModelSchema::new(format!("S{i}"), fields)
    }

    #[test]
    fn sample() {
        let registry = SchemaRegistry::default();
        for i in 0..4 {
            registry.register_in_memory(model(i), false).unwrap();
        }
        let last = model(3);
        let snapshot = registry.get_all_schemas();
        assert_eq!(SchemaRegistry::encode_schemas(snapshot.iter().map(AsRef::as_ref)).unwrap().len(), 4_194_304);
        let start = READY.get_or_init(|| Barrier::new(3));
        for mode in ["memory", "required"] {
            let finish = Barrier::new(3);
            let mut writes = Vec::new();
            let results = std::thread::scope(|scope| {
                let read = || {
                    let mut samples = Vec::new();
                    for _ in 0..80 {
                        start.wait();
                        let mut times = [0; 32];
                        for value in &mut times {
                            let t = Instant::now();
                            let row = registry.get("S0").unwrap();
                            *value = t.elapsed().as_nanos();
                            assert_eq!(row.fields_count(), 4096);
                        }
                        finish.wait();
                        samples.push(times);
                    }
                    samples
                };
                let a = scope.spawn(read);
                let b = scope.spawn(read);
                for _ in 0..80 {
                    let schema = last.clone();
                    SYNC.store(0, Ordering::Relaxed);
                    let t = Instant::now();
                    if mode == "required" {
                        registry.register_with_cache(schema, true).unwrap();
                    } else {
                        MEMORY_CALL
                    }
                    let elapsed = t.elapsed().as_nanos();
                    finish.wait();
                    writes.push((elapsed, HOLD.load(Ordering::Relaxed), SYNC.load(Ordering::Relaxed)));
                }
                (a.join().unwrap(), b.join().unwrap())
            });
            for (i, (total, hold, sync)) in writes.iter().enumerate().skip(8) {
                print!("sample,{mode},{i},{total},{hold},{sync}");
                for time in results.0[i].iter().chain(&results.1[i]) {
                    print!(",{time}");
                }
                println!();
            }
            assert_eq!(registry.get("S3").as_deref(), Some(&last));
        }
        assert_eq!(registry.revision(), Some(164));
        assert_eq!(std::fs::metadata(REGISTRY_CACHE_FILE).unwrap().len(), 4_194_304);
    }
}
"""

def measure(run, revision):
    archive = subprocess.check_output(["git", "archive", "--format=tar", revision])
    with tempfile.TemporaryDirectory(prefix="fury-1b-") as directory:
        root = Path(directory)
        with tarfile.open(fileobj=io.BytesIO(archive)) as source:
            source.extractall(root, filter="data")
        registry = root / "fury-core/src/schema/registry.rs"
        text = registry.read_text()
        memory = ("registry.insert(schema).unwrap();" if "pub fn insert(" in text
                  else "registry.register_in_memory(schema, false).unwrap();")
        lock = "let mut map = self.inner.schemas.write();"
        end = "map.insert(schema.name().to_owned(), Arc::new(schema));\n        self.mark_changed();"
        sync = "file.sync_all()"
        assert text.count(end) == text.count(sync) == 1
        text = text.replace(lock, lock + """
        let hold_start = std::time::Instant::now();
        if let Some(ready) = timing::READY.get() { ready.wait(); }""", 1)
        text = text.replace(end, end + """
        drop(map);
        timing::HOLD.store(hold_start.elapsed().as_nanos() as u64, Ordering::Relaxed);""")
        text = text.replace(sync, """{
            let start = std::time::Instant::now();
            let result = file.sync_all();
            timing::SYNC.store(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
            result
        }""")
        registry.write_text(text + PROBE.replace("MEMORY_CALL", memory))
        command = ["cargo", "test", "--offline", "--locked", "--release", "-p", "fury-core",
                   "--lib", "--", "schema::registry::timing::sample", "--exact", "--nocapture"]
        output = subprocess.check_output(command, cwd=root, text=True, timeout=180)
        rows = [line for line in output.splitlines() if line.startswith("sample,")]
        assert len(rows) == 144
        for line in rows:
            print(f"{run},{revision}" + line[len("sample"):])

if __name__ == "__main__":
    print("run,revision,mode,round,total_ns,write_lock_ns,sync_ns," +
          ",".join(f"reader_{reader}_{i}_ns" for reader in "ab" for i in range(32)))
    for run, revision in enumerate(sys.argv[1:], 1):
        measure(run, revision)
