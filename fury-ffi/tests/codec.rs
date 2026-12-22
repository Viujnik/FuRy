mod support;

use fury_core::encoder::{DecodeLimits, frame::append_row, value::ValueType};
use fury_core::schema::registry::{FieldSchema, FieldType, ModelSchema};
use fury_ffi::*;
use std::borrow::Cow;
use support::*;

#[test]
fn native_and_core_share_wire_versions() {
    let schema = Schema::new(&[field(b"id", FURY_I64, false)]);
    let v2 = include_bytes!("../../fury-core/tests/fixtures/v2-id42.fury");
    let v3 = b"\x0b\0\0\0F\x03\x02id\x01\x56";
    let mut encoded = v2.to_vec();
    encoded.extend_from_slice(v3);
    let output = schema.decode(&encoded, 2);
    encoded.fill(0);
    let (rows, columns, values, retained) = output.view();
    assert_eq!((rows, columns), (2, 1));
    assert_eq!(retained, [v2.as_slice(), v3.as_slice()].concat());
    for value in values {
        assert_eq!(value.state, FURY_PRESENT);
        assert_eq!(value.bits[0], 42);
    }
    assert_eq!(schema.encode(&[present(42)], 1).as_slice(), v3);
}

#[test]
fn decoding_owned_input_retains_the_original_allocation() {
    let schema = ModelSchema::new(
        "Model",
        vec![FieldSchema::new("text", FieldType::String, false)],
    );
    let text = "A page with UTF-8 bytes: Лин";
    let mut encoded = Vec::with_capacity(4096);
    append_row(&mut encoded, &schema, &DecodeLimits::default(), |_| {
        Ok(ValueType::String(text.into()))
    })
    .unwrap();
    let address = encoded.as_ptr();
    let page = adapter::decode_page(&schema, Cow::Owned(encoded), 1).unwrap();
    let page = Page(Box::into_raw(page));
    let (rows, columns, cells, input) = page.view();
    assert_eq!((rows, columns), (1, 1));
    assert_eq!(input.as_ptr(), address);
    assert_eq!(
        &input[cells[0].offset..cells[0].offset + cells[0].len],
        text.as_bytes()
    );
}

#[test]
fn all_scalar_kinds_round_trip() {
    let fields = [
        (
            "i8",
            FURY_I8,
            FieldType::Int8,
            present(-128_i64 as u64),
            ValueType::Int8(-128),
        ),
        (
            "i16",
            FURY_I16,
            FieldType::Int16,
            present(-32768_i64 as u64),
            ValueType::Int16(i16::MIN),
        ),
        (
            "i32",
            FURY_I32,
            FieldType::Int32,
            present(i32::MAX as u64),
            ValueType::Int32(i32::MAX),
        ),
        (
            "i64",
            FURY_I64,
            FieldType::Int64,
            present(i64::MIN as u64),
            ValueType::Int64(i64::MIN),
        ),
        (
            "u8",
            FURY_U8,
            FieldType::UInt8,
            present(255),
            ValueType::UInt8(255),
        ),
        (
            "u16",
            FURY_U16,
            FieldType::UInt16,
            present(u16::MAX.into()),
            ValueType::UInt16(u16::MAX),
        ),
        (
            "u32",
            FURY_U32,
            FieldType::UInt32,
            present(u32::MAX.into()),
            ValueType::UInt32(u32::MAX),
        ),
        (
            "u64",
            FURY_U64,
            FieldType::UInt64,
            present(u64::MAX),
            ValueType::UInt64(u64::MAX),
        ),
        (
            "flag",
            FURY_BOOL,
            FieldType::Bool,
            present(1),
            ValueType::Bool(true),
        ),
        (
            "f32",
            FURY_F32,
            FieldType::Float32,
            present(u64::from((-0.0_f32).to_bits())),
            ValueType::Float32(-0.0),
        ),
        (
            "f64",
            FURY_F64,
            FieldType::Float64,
            present((-3.125_f64).to_bits()),
            ValueType::Float64(-3.125),
        ),
        (
            "date",
            FURY_DATE,
            FieldType::Date,
            present(-1_i64 as u64),
            ValueType::Date(chrono::NaiveDate::from_ymd_opt(1969, 12, 31).unwrap()),
        ),
        (
            "ts",
            FURY_TIMESTAMP,
            FieldType::DateTime,
            present(-1234_i64 as u64),
            ValueType::DateTime(
                chrono::DateTime::from_timestamp_micros(-1234)
                    .unwrap()
                    .naive_utc(),
            ),
        ),
        (
            "uuid",
            FURY_UUID,
            FieldType::Uuid,
            FuryCell {
                bits: [1, 2],
                ..present(0)
            },
            ValueType::Uuid(uuid::Uuid::from_bytes([
                1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0,
            ])),
        ),
        (
            "text",
            FURY_STRING,
            FieldType::String,
            FuryCell {
                bytes: bytes("ёж".as_bytes()),
                ..present(0)
            },
            ValueType::String("ёж".into()),
        ),
        (
            "bytes",
            FURY_BYTES,
            FieldType::Bytes,
            FuryCell {
                bytes: bytes(&[0, 255]),
                ..present(0)
            },
            ValueType::Bytes(vec![0, 255]),
        ),
    ];
    let descriptors: Vec<_> = fields
        .iter()
        .map(|(name, kind, _, _, _)| field(name.as_bytes(), *kind, false))
        .collect();
    let cells: Vec<_> = fields.iter().map(|(_, _, _, cell, _)| *cell).collect();
    let schema = Schema::new(&descriptors);
    let encoded = schema.encode(&cells, 1);
    let rust = ModelSchema::new(
        "Model",
        fields
            .iter()
            .map(|(name, _, ty, _, _)| FieldSchema::new(*name, ty.clone(), false))
            .collect(),
    );
    let mut expected_values = fields.iter().map(|(_, _, _, _, value)| value.clone());
    let mut expected = Vec::new();
    append_row(&mut expected, &rust, &DecodeLimits::default(), |_| {
        Ok(expected_values.next().unwrap())
    })
    .unwrap();
    assert_eq!(encoded.as_slice(), expected);
    let result = schema.decode(encoded.as_slice(), 1);
    let (rows, columns, view, input) = result.view();
    assert_eq!((rows, columns), (1, fields.len()));
    for ((_, kind, _, source, _), cell) in fields.iter().zip(view) {
        assert_eq!(cell.state, FURY_PRESENT);
        if matches!(*kind, FURY_STRING | FURY_BYTES) {
            // SAFETY: these fixtures use static buffers.
            let source = unsafe { std::slice::from_raw_parts(source.bytes.data, source.bytes.len) };
            assert_eq!(&input[cell.offset..cell.offset + cell.len], source);
        } else {
            assert_eq!(cell.bits, source.bits);
        }
    }
}

#[test]
fn unknown_null_missing_empty_and_duplicate_are_distinct() {
    let writer = Schema::new(&[
        field(b"extra", FURY_I64, false),
        field(b"name", FURY_STRING, true),
        field(b"data", FURY_BYTES, true),
    ]);
    let reader = Schema::new(&[
        field(b"data", FURY_BYTES, true),
        field(b"missing", FURY_STRING, true),
        field(b"name", FURY_STRING, true),
    ]);
    let output = writer.encode(
        &[
            present(10),
            FuryCell {
                state: FURY_NULL,
                ..Default::default()
            },
            present(0),
        ],
        1,
    );
    let page = reader.decode(output.as_slice(), 1);
    let (_, _, cells, _) = page.view();
    assert_eq!(
        cells.iter().map(|cell| cell.state).collect::<Vec<_>>(),
        [FURY_PRESENT, FURY_MISSING, FURY_NULL]
    );
    assert_eq!(cells[0].len, 0);
    let one = Schema::new(&[field(b"id", FURY_I64, false)]);
    for format in [
        b"\x10\0\0\0F\x03\x02id\x01\x04\x02id\x01\x06".as_slice(),
        b"\x26\0\0\0F\x02\x02id\x09\0\0\0\x01\x01\0\0\0\0\0\0\0\x02id\x09\0\0\0\x01\x02\0\0\0\0\0\0\0".as_slice()
    ] {
        let page = one.decode(format, 1);
        let (_, _, cells, _) = page.view();
        assert_eq!(cells[0].bits[0], 2);
    }
    let page = one.decode(&[], 0);
    assert_eq!(page.view().0, 0);
    assert!(one.encode(&[], 0).as_slice().is_empty());
}
