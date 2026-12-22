#[allow(dead_code, clippy::all)]
#[path = "flatbuffers/feed_generated.rs"]
mod flat;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use flatbuffers::FlatBufferBuilder;
use fury_core::encoder::{
    DecodeLimits,
    page::{PageReader, PageWriter},
    row::ProjectedValue,
    value::ValueType,
};
use fury_core::schema::registry::{FieldSchema, FieldType, ModelSchema, SchemaRegistry};
use fury_postgres::{DatabasePool, QueryExecutor, SqlValue};
use serde::{Deserialize, Serialize};
use sqlx_core::row::Row;
use std::{hint::black_box, sync::Arc};

const QUERY: &str = "SELECT id, 'Pilot ' || (id % 17) AS name
    FROM generate_series(1::bigint, $1) AS id ORDER BY id";

#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct FeedRow {
    id: i64,
    name: String,
}

struct Source<'a> {
    name: &'static str,
    load: Box<dyn Fn(usize) -> Vec<FeedRow> + 'a>,
}

struct Format {
    name: &'static str,
    encode: fn(&[FeedRow], &ModelSchema) -> EncodedPage,
}

// FlatBuffers writes backward from the end of the allocation. Preserve its
// finished slice instead of copying it into another allocation.
struct EncodedPage {
    storage: Vec<u8>,
    start: usize,
}

impl EncodedPage {
    fn bytes(&self) -> &[u8] {
        &self.storage[self.start..]
    }
}

impl From<Vec<u8>> for EncodedPage {
    fn from(storage: Vec<u8>) -> Self {
        Self { storage, start: 0 }
    }
}

fn memory(n: usize) -> Vec<FeedRow> {
    (1..=n as i64)
        .map(|id| FeedRow {
            id,
            name: format!("Pilot {}", id % 17),
        })
        .collect()
}

fn encode_fury(rows: &[FeedRow], schema: &ModelSchema) -> EncodedPage {
    let limits = DecodeLimits::default();
    let mut page = PageWriter::new(schema, rows.len(), &limits).unwrap();
    for row in rows {
        page.push(|field| {
            Ok(match field.name() {
                "id" => ProjectedValue::Owned(ValueType::Int64(row.id)),
                "name" => ProjectedValue::Text(&row.name),
                _ => unreachable!("fixed benchmark schema"),
            })
        })
        .unwrap();
    }
    page.finish().into()
}

fn encode_flatbuffers(rows: &[FeedRow], _schema: &ModelSchema) -> EncodedPage {
    let mut builder = FlatBufferBuilder::new();
    let offsets = rows
        .iter()
        .map(|row| {
            let name = builder.create_string(&row.name);
            flat::FeedRow::create(
                &mut builder,
                &flat::FeedRowArgs {
                    id: row.id,
                    name: Some(name),
                },
            )
        })
        .collect::<Vec<_>>();
    let rows = builder.create_vector(&offsets);
    let root = flat::FeedPage::create(&mut builder, &flat::FeedPageArgs { rows: Some(rows) });
    flat::finish_feed_page_buffer(&mut builder, root);
    let (storage, start) = builder.collapse();
    EncodedPage { storage, start }
}

fn verify_flatbuffers(bytes: &[u8], expected: &[FeedRow]) {
    let rows = flat::root_as_feed_page(bytes).unwrap().rows();
    assert_eq!(rows.len(), expected.len());
    for (row, want) in rows.iter().zip(expected) {
        assert_eq!((row.id(), row.name()), (want.id, want.name.as_str()));
    }
}

fn verify_fury(page: &[u8], schema: &ModelSchema, rows: &[FeedRow]) {
    let limits = DecodeLimits::default();
    let mut page = PageReader::new(page, schema, rows.len(), &limits).unwrap();
    for row in rows {
        let mut frame = page.next_frame().unwrap().unwrap();
        let id = frame.next_field(schema).unwrap().unwrap();
        assert_eq!(
            ValueType::from_bytes(id.payload, &FieldType::Int64),
            Some(ValueType::Int64(row.id))
        );
        let name = frame.next_field(schema).unwrap().unwrap();
        assert_eq!(name.text, Some(row.name.as_str()));
        assert!(frame.next_field(schema).unwrap().is_none());
    }
    assert!(page.next_frame().unwrap().is_none());
}

fn query_page(c: &mut Criterion) {
    let schema = Arc::new(ModelSchema::new(
        "FeedRow",
        vec![
            FieldSchema::new("id", FieldType::Int64, false),
            FieldSchema::new("name", FieldType::String, false),
        ],
    ));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let database = std::env::var("FURY_TEST_DATABASE_URL").ok().map(|url| {
        let pool = runtime.block_on(DatabasePool::connect(&url)).unwrap();
        QueryExecutor::new(pool, SchemaRegistry::default())
    });
    let mut sources = vec![Source {
        name: "memory",
        load: Box::new(memory),
    }];
    if let Some(db) = database.as_ref() {
        sources.push(Source {
            name: "postgres",
            load: Box::new(|n| {
                let rows = runtime
                    .block_on(db.execute_raw(QUERY, vec![SqlValue::Int64(n as i64)]))
                    .unwrap();
                rows.iter()
                    .map(|row| FeedRow {
                        id: row.try_get(0).unwrap(),
                        name: row.try_get(1).unwrap(),
                    })
                    .collect()
            }),
        });
    }
    let formats = [
        Format {
            name: "fury_v3",
            encode: encode_fury,
        },
        Format {
            name: "json",
            encode: |rows, _| serde_json::to_vec(rows).unwrap().into(),
        },
        Format {
            name: "flatbuffers",
            encode: encode_flatbuffers,
        },
    ];
    let mut group = c.benchmark_group("query_encode");
    for rows in [1, 50, 250, 1500] {
        let expected = memory(rows);
        let fury = encode_fury(&expected, &schema);
        verify_fury(fury.bytes(), &schema, &expected);
        verify_flatbuffers(encode_flatbuffers(&expected, &schema).bytes(), &expected);
        let json = serde_json::to_vec(&expected).unwrap();
        assert_eq!(
            serde_json::from_slice::<Vec<FeedRow>>(&json).unwrap(),
            expected
        );
        for source in &sources {
            assert_eq!((source.load)(rows), expected);
            for format in &formats {
                let name = format!("{}/{}", source.name, format.name);
                group.bench_function(BenchmarkId::new(name, rows), |b| {
                    b.iter(|| {
                        let data = (source.load)(black_box(rows));
                        black_box((format.encode)(&data, &schema))
                    })
                });
            }
        }
        if let Some(db) = database.as_ref() {
            let direct = || {
                runtime
                    .block_on(db.fetch_page(
                        QUERY,
                        vec![SqlValue::Int64(rows as i64)],
                        &schema,
                        rows,
                    ))
                    .unwrap()
            };
            assert_eq!(direct(), fury.bytes());
            group.bench_function(BenchmarkId::new("postgres/fury_stream", rows), |b| {
                b.iter(|| black_box(direct()))
            });
        }
    }
    group.finish();
}

criterion_group!(benches, query_page);
criterion_main!(benches);
