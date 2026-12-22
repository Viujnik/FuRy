use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use fury_core::encoder::{
    DecodeLimits, frame::append_row, page::PageWriter, row::ProjectedValue, value::ValueType,
};
use fury_core::schema::registry::{FieldSchema, FieldType, ModelSchema};
use fury_ffi::*;
use std::{borrow::Cow, hint::black_box, ptr};

fn bytes(data: &[u8]) -> FurySlice {
    FurySlice {
        data: data.as_ptr(),
        len: data.len(),
    }
}

fn benchmark(c: &mut Criterion) {
    let fields = [FuryField {
        name: bytes(b"id"),
        kind: FURY_I64,
        nullable: 0,
    }];
    let mut native_schema = ptr::null_mut();
    // SAFETY: the names and descriptors are live while compiling the schema.
    assert_eq!(
        unsafe {
            fury_schema_new(
                bytes(b"User"),
                fields.as_ptr(),
                fields.len(),
                &mut native_schema,
            )
        },
        FURY_OK
    );
    let schema = ModelSchema::new(
        "User",
        vec![FieldSchema::new("id", FieldType::Int64, false)],
    );
    let limits = DecodeLimits::default();
    let mut group = c.benchmark_group("native_page");
    for rows in [1, 50, 250, 1500] {
        let cells: Vec<_> = (1..=rows)
            .map(|id| FuryCell {
                bits: [id as u64, 0],
                state: FURY_PRESENT,
                ..Default::default()
            })
            .collect();
        let encode = |cells: &[FuryCell]| {
            let mut output = FuryBuffer::default();
            // SAFETY: the schema, cells and output are live for the call.
            assert_eq!(
                unsafe {
                    fury_encode_page(
                        native_schema,
                        cells.as_ptr(),
                        cells.len(),
                        cells.len(),
                        &mut output,
                    )
                },
                FURY_OK
            );
            output
        };
        let core = || {
            let mut page = Vec::new();
            for id in 1..=rows {
                append_row(&mut page, &schema, &limits, |_| {
                    Ok(ValueType::Int64(id as i64))
                })
                .unwrap();
            }
            page
        };
        let output = encode(&cells);
        // SAFETY: the benchmark owns the Rust buffer and has not freed it.
        let payload = unsafe { std::slice::from_raw_parts(output.data, output.len) };
        assert_eq!(payload, core());
        group.bench_function(BenchmarkId::new("encode_core", rows), |b| {
            b.iter(|| black_box(core()))
        });
        group.bench_function(BenchmarkId::new("encode_abi", rows), |b| {
            b.iter(|| {
                let output = encode(black_box(&cells));
                black_box(output.len);
                // SAFETY: this iteration owns the buffer and releases it once.
                unsafe { fury_buffer_free(output) };
            })
        });
        group.bench_function(BenchmarkId::new("decode_abi", rows), |b| {
            b.iter(|| {
                let mut page = ptr::null_mut();
                // SAFETY: the frame and schema remain live during decoding.
                assert_eq!(
                    unsafe {
                        fury_decode_page(native_schema, bytes(black_box(payload)), rows, &mut page)
                    },
                    FURY_OK
                );
                // SAFETY: this iteration owns the page and releases it once.
                unsafe { fury_page_free(black_box(page)) };
            })
        });
        // SAFETY: no benchmark borrows the payload after this point.
        unsafe { fury_buffer_free(output) };
    }
    group.finish();
    // SAFETY: every benchmark call using the schema has returned.
    unsafe { fury_schema_free(native_schema) };
}

// The measured section starts at a completed Rust page and ends at the
// decoded native cell view. Both paths use the same scalar decoder.
fn decode_page_ownership(c: &mut Criterion) {
    let schema = ModelSchema::new(
        "Packet",
        vec![
            FieldSchema::new("id", FieldType::Int64, false),
            FieldSchema::new("payload", FieldType::Bytes, false),
        ],
    );
    let payload = vec![0xa7; 1024];
    let limits = DecodeLimits::default();
    let mut group = c.benchmark_group("native_page_ownership");
    for rows in [50, 1500] {
        let mut writer = PageWriter::new(&schema, rows, &limits).unwrap();
        for id in 0..rows {
            writer
                .push(|field| {
                    Ok(if field.name() == "id" {
                        ProjectedValue::Owned(ValueType::Int64(id as i64))
                    } else {
                        ProjectedValue::Bytes(&payload)
                    })
                })
                .unwrap();
        }
        let page = writer.finish();
        group.throughput(Throughput::Bytes(page.len() as u64));
        group.bench_function(BenchmarkId::new("copy_twice", rows), |b| {
            b.iter_batched(
                || page.clone(),
                |source| {
                    let host_copy = black_box(source.as_slice()).to_vec();
                    drop(source);
                    adapter::decode_page(&schema, Cow::Borrowed(black_box(&host_copy)), rows)
                        .unwrap()
                },
                BatchSize::PerIteration,
            )
        });
        group.bench_function(BenchmarkId::new("move_owned", rows), |b| {
            b.iter_batched(
                || page.clone(),
                |source| {
                    adapter::decode_page(&schema, Cow::Owned(black_box(source)), rows).unwrap()
                },
                BatchSize::PerIteration,
            )
        });
    }
    group.finish();
}

criterion_group!(benches, benchmark, decode_page_ownership);
criterion_main!(benches);
