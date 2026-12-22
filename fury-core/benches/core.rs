//! Core codec benchmarks.
//!
//! Each encoder receives the same typed row and writes a fresh buffer.
//! Criterion prepares owned inputs outside the timer for the record APIs.
//! FuRy indexes field offsets, FlatBuffers verifies and borrows the table,
//! and JSON and MessagePack materialize the complete Rust row.

#[allow(dead_code, clippy::all)]
#[path = "flatbuffers/user_generated.rs"]
mod flat;

use criterion::{black_box, criterion_group, criterion_main, BatchSize, BenchmarkId, Criterion};
use flatbuffers::FlatBufferBuilder;
use fury_core::encoder::buffer::BinaryRecord;
use fury_core::encoder::row::{append_projected_row, ProjectedValue};
use fury_core::encoder::value::ValueType;
use fury_core::encoder::DecodeLimits;
use fury_core::schema::field::FieldType;
use fury_core::schema::registry::{FieldSchema, ModelSchema};
use std::sync::Arc;

/// The same 12-field shape as the Python PostgreSQL benchmark.
fn user_schema() -> Arc<ModelSchema> {
    Arc::new(ModelSchema::new(
        "User",
        vec![
            FieldSchema::new("id", FieldType::Int64, false),
            FieldSchema::new("username", FieldType::String, false),
            FieldSchema::new("email", FieldType::String, false),
            FieldSchema::new("display_name", FieldType::String, true),
            FieldSchema::new("is_active", FieldType::Bool, false),
            FieldSchema::new("reputation", FieldType::Int64, false),
            FieldSchema::new("flags", FieldType::Int64, false),
            FieldSchema::new("external_id", FieldType::Uuid, false),
            FieldSchema::new("created_at", FieldType::DateTime, false),
            FieldSchema::new("updated_at", FieldType::DateTime, false),
            FieldSchema::new("bio", FieldType::String, true),
            FieldSchema::new("avatar", FieldType::Bytes, true),
        ],
    ))
}

/// A typed row with a medium text field and an 8 KiB avatar.
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct UserRow {
    id: i64,
    username: String,
    email: String,
    display_name: Option<String>,
    is_active: bool,
    reputation: i64,
    flags: i64,
    external_id: uuid::Uuid,
    created_at: chrono::NaiveDateTime,
    updated_at: chrono::NaiveDateTime,
    bio: Option<String>,
    #[serde(with = "avatar")]
    avatar: Option<Vec<u8>>,
}

// Match the usual representation of binary data in a JSON API. MessagePack
// has a binary type, so its native byte vector avoids base64 expansion.
mod avatar {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(value: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        if s.is_human_readable() {
            value
                .as_deref()
                .map(|bytes| STANDARD.encode(bytes))
                .serialize(s)
        } else {
            serde_bytes::serialize(value, s)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        if d.is_human_readable() {
            let value = Option::<&str>::deserialize(d)?;
            value
                .map(|text| STANDARD.decode(text))
                .transpose()
                .map_err(serde::de::Error::custom)
        } else {
            serde_bytes::deserialize(d)
        }
    }
}

fn sample_row() -> UserRow {
    use chrono::NaiveDate;
    UserRow {
        id: 42,
        username: "user_42".into(),
        email: "user_42@example.com".into(),
        display_name: Some("User 42".into()),
        is_active: true,
        reputation: 7919,
        flags: 104729,
        external_id: uuid::Uuid::nil(),
        created_at: NaiveDate::from_ymd_opt(2024, 6, 1)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap(),
        updated_at: NaiveDate::from_ymd_opt(2024, 6, 2)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap(),
        bio: Some("lorem ipsum dolor sit amet ".repeat(64)),
        avatar: Some(vec![0xABu8; 8192]),
    }
}

impl UserRow {
    fn project(&self, name: &str) -> ProjectedValue<'_> {
        let owned = match name {
            "id" => ValueType::Int64(self.id),
            "username" => return ProjectedValue::Text(&self.username),
            "email" => return ProjectedValue::Text(&self.email),
            "display_name" => return nullable_text(self.display_name.as_deref()),
            "is_active" => ValueType::Bool(self.is_active),
            "reputation" => ValueType::Int64(self.reputation),
            "flags" => ValueType::Int64(self.flags),
            "external_id" => ValueType::Uuid(self.external_id),
            "created_at" => ValueType::DateTime(self.created_at),
            "updated_at" => ValueType::DateTime(self.updated_at),
            "bio" => return nullable_text(self.bio.as_deref()),
            "avatar" => {
                return self.avatar.as_deref().map_or(
                    ProjectedValue::Owned(ValueType::None),
                    ProjectedValue::Bytes,
                )
            }
            _ => unreachable!("fixed benchmark schema"),
        };
        ProjectedValue::Owned(owned)
    }

    fn owned_fields<'schema>(
        &self,
        schema: &'schema ModelSchema,
    ) -> Vec<(&'schema str, ValueType)> {
        schema
            .fields()
            .iter()
            .map(|field| {
                let value = match self.project(field.name()) {
                    ProjectedValue::Owned(value) => value,
                    ProjectedValue::Text(text) => ValueType::String(text.into()),
                    ProjectedValue::Bytes(bytes) => ValueType::Bytes(bytes.into()),
                };
                (field.name(), value)
            })
            .collect()
    }
}

fn nullable_text(text: Option<&str>) -> ProjectedValue<'_> {
    text.map_or(ProjectedValue::Owned(ValueType::None), ProjectedValue::Text)
}

fn encode_record(schema: &Arc<ModelSchema>, values: Vec<(&str, ValueType)>) -> BinaryRecord {
    let mut rec = BinaryRecord::new(Arc::clone(schema));
    for (name, value) in values {
        rec.set_field(name, value).unwrap();
    }
    rec.finish().unwrap();
    rec
}

fn encode_projected(schema: &ModelSchema, row: &UserRow) -> Vec<u8> {
    let mut bytes = Vec::new();
    append_projected_row(&mut bytes, schema, &DecodeLimits::default(), |field| {
        Ok(row.project(field.name()))
    })
    .unwrap();
    bytes
}

fn encode_flatbuffers(row: &UserRow) -> FlatBufferBuilder<'static> {
    let mut builder = FlatBufferBuilder::new();
    let external_id = flat::Uuid::new(row.external_id.as_bytes());
    let args = flat::UserArgs {
        id: row.id,
        username: Some(builder.create_string(&row.username)),
        email: Some(builder.create_string(&row.email)),
        display_name: row
            .display_name
            .as_deref()
            .map(|s| builder.create_string(s)),
        is_active: row.is_active,
        reputation: row.reputation,
        flags: row.flags,
        external_id: Some(&external_id),
        created_at_micros: row.created_at.and_utc().timestamp_micros(),
        updated_at_micros: row.updated_at.and_utc().timestamp_micros(),
        bio: row.bio.as_deref().map(|s| builder.create_string(s)),
        avatar: row
            .avatar
            .as_deref()
            .map(|bytes| builder.create_vector(bytes)),
    };
    let root = flat::User::create(&mut builder, &args);
    flat::finish_user_buffer(&mut builder, root);
    builder
}

fn verify_flatbuffers(bytes: &[u8], row: &UserRow) {
    let table = flat::root_as_user(bytes).unwrap();
    assert_eq!(table.id(), row.id);
    assert_eq!(table.username(), row.username);
    assert_eq!(table.email(), row.email);
    assert_eq!(table.display_name(), row.display_name.as_deref());
    assert_eq!(table.is_active(), row.is_active);
    assert_eq!(table.reputation(), row.reputation);
    assert_eq!(table.flags(), row.flags);
    assert_eq!(&table.external_id().0, row.external_id.as_bytes());
    assert_eq!(
        table.created_at_micros(),
        row.created_at.and_utc().timestamp_micros()
    );
    assert_eq!(
        table.updated_at_micros(),
        row.updated_at.and_utc().timestamp_micros()
    );
    assert_eq!(table.bio(), row.bio.as_deref());
    assert_eq!(table.avatar().map(|v| v.bytes()), row.avatar.as_deref());
}

struct Fixtures {
    fury: Vec<u8>,
    json: Vec<u8>,
    msgpack: Vec<u8>,
    flatbuffers: FlatBufferBuilder<'static>,
}

impl Fixtures {
    fn new(schema: &Arc<ModelSchema>, row: &UserRow) -> Self {
        let fury = encode_projected(schema, row);
        let record = encode_record(schema, row.owned_fields(schema));
        assert_eq!(fury, record.as_bytes().unwrap());
        let parsed = BinaryRecord::from_raw_bytes(fury.clone(), schema).unwrap();
        for (name, value) in row.owned_fields(schema) {
            assert_eq!(parsed.get_field_value(name), Some(value));
        }
        let json = serde_json::to_vec(row).unwrap();
        let msgpack = rmp_serde::to_vec(row).unwrap();
        assert_eq!(serde_json::from_slice::<UserRow>(&json).unwrap(), *row);
        assert_eq!(rmp_serde::from_slice::<UserRow>(&msgpack).unwrap(), *row);
        let flatbuffers = encode_flatbuffers(row);
        verify_flatbuffers(flatbuffers.finished_data(), row);
        Self {
            fury,
            json,
            msgpack,
            flatbuffers,
        }
    }
}

// ────────────────────────────────────────────────────────────────────────
// Groups
// ────────────────────────────────────────────────────────────────────────

fn encode(c: &mut Criterion) {
    let schema = user_schema();
    let row = sample_row();

    let mut group = c.benchmark_group("encode");

    group.bench_function("fury_binary_record_owned_values", |b| {
        b.iter_batched(
            || row.owned_fields(&schema),
            |values| {
                let record = encode_record(&schema, black_box(values));
                black_box(record.as_bytes().unwrap());
            },
            BatchSize::LargeInput,
        )
    });

    group.bench_function("fury_projected_row", |b| {
        b.iter(|| black_box(encode_projected(&schema, black_box(&row))))
    });

    group.bench_function("flatbuffers", |b| {
        b.iter(|| {
            let builder = encode_flatbuffers(black_box(&row));
            black_box(builder.finished_data());
        })
    });

    group.bench_function("serde_json", |b| {
        b.iter(|| black_box(serde_json::to_vec(black_box(&row)).unwrap()))
    });

    group.bench_function("rmp_serde", |b| {
        b.iter(|| black_box(rmp_serde::to_vec(black_box(&row)).unwrap()))
    });

    group.finish();
}

fn decode_construct(c: &mut Criterion) {
    let schema = user_schema();
    let fixtures = Fixtures::new(&schema, &sample_row());

    let mut group = c.benchmark_group("decode_construct");

    group.bench_function("fury_from_owned_bytes", |b| {
        b.iter_batched(
            || fixtures.fury.clone(),
            |bytes| black_box(BinaryRecord::from_raw_bytes(black_box(bytes), &schema).unwrap()),
            BatchSize::LargeInput,
        )
    });

    group.bench_function("flatbuffers_verify", |b| {
        b.iter(|| {
            black_box(flat::root_as_user(black_box(fixtures.flatbuffers.finished_data())).unwrap())
        })
    });

    group.bench_function("serde_json_from_slice", |b| {
        b.iter(|| black_box(serde_json::from_slice::<UserRow>(black_box(&fixtures.json)).unwrap()))
    });

    group.bench_function("rmp_serde_from_slice", |b| {
        b.iter(|| {
            black_box(rmp_serde::from_slice::<UserRow>(black_box(&fixtures.msgpack)).unwrap())
        })
    });

    group.finish();
}

fn decode_access3(c: &mut Criterion) {
    let schema = user_schema();
    let fixtures = Fixtures::new(&schema, &sample_row());

    let mut group = c.benchmark_group("decode_access3");

    group.bench_function("fury_decode_three_fields_owned_bytes", |b| {
        b.iter_batched(
            || fixtures.fury.clone(),
            |bytes| {
                let record = BinaryRecord::from_raw_bytes(black_box(bytes), &schema).unwrap();
                let (
                    Some(ValueType::Int64(id)),
                    Some(ValueType::String(name)),
                    Some(ValueType::Bool(active)),
                ) = (
                    record.get_field_value("id"),
                    record.get_field_value("username"),
                    record.get_field_value("is_active"),
                )
                else {
                    unreachable!("fixed benchmark schema");
                };
                black_box((id, name, active));
            },
            BatchSize::LargeInput,
        )
    });

    group.bench_function("flatbuffers_verify_and_read_three_fields", |b| {
        b.iter(|| {
            let table =
                flat::root_as_user(black_box(fixtures.flatbuffers.finished_data())).unwrap();
            black_box((table.id(), table.username().to_owned(), table.is_active()))
        })
    });

    group.bench_function("serde_json_decode_three_fields", |b| {
        b.iter(|| {
            let r: UserRow = serde_json::from_slice(black_box(&fixtures.json)).unwrap();
            black_box((r.id, r.username, r.is_active))
        })
    });

    group.bench_function("rmp_serde_decode_three_fields", |b| {
        b.iter(|| {
            let r: UserRow = rmp_serde::from_slice(black_box(&fixtures.msgpack)).unwrap();
            black_box((r.id, r.username, r.is_active))
        })
    });

    group.finish();
}

/// Payload size is not a benchmark, but it's a number people ask for and
/// it belongs next to the timings, not in a separate doc.
fn payload_size(c: &mut Criterion) {
    let schema = user_schema();
    let fixtures = Fixtures::new(&schema, &sample_row());

    let mut group = c.benchmark_group("payload_size_bytes");
    for (name, bytes) in [
        ("fury", fixtures.fury.as_slice()),
        ("serde_json", fixtures.json.as_slice()),
        ("rmp_serde", fixtures.msgpack.as_slice()),
        ("flatbuffers", fixtures.flatbuffers.finished_data()),
    ] {
        group.bench_with_input(BenchmarkId::new(name, bytes.len()), &bytes, |b, bytes| {
            b.iter(|| black_box(bytes.len()))
        });
    }
    group.finish();
}

/// Compare fresh page buffers built from identical, pre-existing typed values.
fn page_encode(c: &mut Criterion) {
    let schema = Arc::new(ModelSchema::new(
        "LeaderboardEntry",
        vec![
            FieldSchema::new("handle", FieldType::String, false),
            FieldSchema::new("score", FieldType::Int64, false),
        ],
    ));
    let mut group = c.benchmark_group("page_encode");
    for (name, rows) in [
        (
            "quiz128",
            (1..=128)
                .map(|n| (format!("demo-{n:03}"), n % 4))
                .collect::<Vec<_>>(),
        ),
        (
            "mixed4096",
            (1i64..=4096)
                .map(|n| {
                    let text = format!("user-{n}-{}", "東京".repeat((n % 48) as usize));
                    (text, n.wrapping_mul(-7046029254386353131))
                })
                .collect::<Vec<_>>(),
        ),
    ] {
        group.bench_function(BenchmarkId::new("record", name), |b| {
            b.iter(|| {
                let mut page = Vec::new();
                for (text, n) in black_box(&rows) {
                    let mut record = BinaryRecord::new(Arc::clone(&schema));
                    record
                        .set_field("handle", ValueType::String(text.clone()))
                        .unwrap();
                    record.set_field("score", ValueType::Int64(*n)).unwrap();
                    page.extend_from_slice(record.finish().unwrap());
                }
                black_box(page)
            })
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    encode,
    decode_construct,
    decode_access3,
    page_encode,
    payload_size
);
criterion_main!(benches);
