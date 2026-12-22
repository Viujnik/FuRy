mod support;

use fury_core::encoder::{buffer::BinaryRecord, value::ValueType, DecodeLimits};
use fury_core::schema::registry::FieldType;
use support::{id_schema, raw_frame, schema, ID42};

#[test]
fn page_budget_counts_opaque_entries_across_frames() {
    use fury_core::encoder::page::PageReader;

    let frame = raw_frame(&[("future", &[0])]);
    let page = frame.repeat(2);
    let schema = id_schema();
    let limits = DecodeLimits {
        max_total_values: 2,
        ..DecodeLimits::default()
    };
    let mut reader = PageReader::new(&page, &schema, 2, &limits).unwrap();
    for _ in 0..2 {
        let mut frame = reader.next_frame().unwrap().unwrap();
        assert!(frame.next_field(&schema).unwrap().unwrap().index.is_none());
    }
    assert!(reader.next_frame().unwrap().is_none());

    let over_budget = [raw_frame(&[("a", &[0]), ("b", &[0])]), frame].concat();
    let mut reader = PageReader::new(&over_budget, &schema, 2, &limits).unwrap();
    let mut first = reader.next_frame().unwrap().unwrap();
    assert!(first.next_field(&schema).unwrap().is_some());
    assert!(first.next_field(&schema).unwrap().is_some());
    let mut second = reader.next_frame().unwrap().unwrap();
    assert!(second.next_field(&schema).is_err());
}

#[test]
fn rejects_truncated_frames_and_unsupported_version() {
    let s = id_schema();
    for i in 0..ID42.len() {
        assert!(
            BinaryRecord::from_raw_bytes(ID42[..i].to_vec(), &s).is_err(),
            "prefix {i}"
        );
    }
    let mut different_version = ID42.to_vec();
    different_version[5] = 1;
    assert!(BinaryRecord::from_raw_bytes(different_version, &s).is_err());
    let mut trailing = ID42.to_vec();
    trailing.push(0);
    assert!(BinaryRecord::from_raw_bytes(trailing, &s).is_err());
}

#[test]
fn field_payload_is_exact_while_standalone_decoder_allows_a_prefix() {
    let s = schema(&[("ok", FieldType::Bool, false)]);
    let suffix = [1, 1, 0];
    assert_eq!(
        ValueType::from_bytes(&suffix, &FieldType::Bool),
        Some(ValueType::Bool(true))
    );
    assert_eq!(
        ValueType::from_bytes_with_rest(&suffix, &FieldType::Bool, 0),
        Some((ValueType::Bool(true), &suffix[2..]))
    );
    for invalid in [&[1, 2][..], &[0], &suffix, &[1], &[]] {
        assert!(BinaryRecord::from_raw_bytes(raw_frame(&[("ok", invalid)]), &s).is_err());
    }
}

#[test]
fn frame_budgets_count_unknown_and_superseded_entries() {
    let s = id_schema();
    let repeated = raw_frame(&[("id", &ID42[13..]), ("id", &ID42[13..])]);
    let with_unknown = raw_frame(&[("id", &ID42[13..]), ("future", &[0])]);
    let mut limits = DecodeLimits {
        max_fields: 1,
        ..DecodeLimits::default()
    };
    for frame in [&repeated, &with_unknown] {
        assert!(BinaryRecord::from_raw_bytes_with_limits(frame.clone(), &s, limits).is_err());
    }
    limits.max_fields = 2;
    limits.max_total_values = 1;
    assert!(BinaryRecord::from_raw_bytes_with_limits(repeated, &s, limits).is_err());
    assert!(BinaryRecord::from_raw_bytes_with_limits(with_unknown, &s, limits).is_ok());
}

#[test]
fn validators_agree_at_the_nesting_boundary() {
    let mut ty = FieldType::Bool;
    let mut item = ValueType::Bool(true);
    for _ in 0..17 {
        ty = FieldType::List(Box::new(ty));
        item = ValueType::List(vec![item]);
    }
    let s = schema(&[("items", ty.clone(), false)]);
    let raw = item.to_bytes();
    assert!(BinaryRecord::new(s.clone())
        .set_field("items", item.clone())
        .is_err());
    assert!(BinaryRecord::from_raw_bytes(raw_frame(&[("items", &raw)]), &s).is_err());
    let (FieldType::List(inner), ValueType::List(mut items)) = (ty, item) else {
        unreachable!()
    };
    let s = schema(&[("items", *inner, false)]);
    let item = items.pop().unwrap();
    let mut builder = BinaryRecord::new(s.clone());
    builder.set_field("items", item.clone()).unwrap();
    let parsed = BinaryRecord::from_raw_bytes(builder.finish().unwrap().to_vec(), &s).unwrap();
    assert_eq!(parsed.get_field_value("items"), Some(item));
}

#[test]
fn deterministic_wire_smoke() {
    let count = std::env::var("FURY_FUZZ_CASES")
        .map(|value| {
            value
                .parse::<u32>()
                .expect("FURY_FUZZ_CASES must be an integer")
        })
        .unwrap_or(320);
    assert!((1..=1_000_000).contains(&count));
    let s = schema(&[
        ("id", FieldType::Int64, false),
        ("name", FieldType::String, true),
        ("flags", FieldType::List(Box::new(FieldType::Bool)), false),
    ]);
    let mut state = 0x82AA_14DD_B55B_1C23_u64;
    for i in 0..count {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let input = [
            ("id", ValueType::Int64(state as i64)),
            (
                "name",
                if state.is_multiple_of(3) {
                    ValueType::None
                } else {
                    ValueType::String(format!("строка {i}"))
                },
            ),
            (
                "flags",
                ValueType::List(
                    (0..(state % 8))
                        .map(|j| ValueType::Bool(state & (1 << (j + 24)) != 0))
                        .collect(),
                ),
            ),
        ];
        let mut writer = BinaryRecord::new(s.clone());
        for (name, expected) in &input {
            writer.set_field(name, expected.clone()).unwrap();
        }
        let encoded = writer.finish().unwrap().to_vec();
        let mut reader = BinaryRecord::from_raw_bytes(encoded.clone(), &s).unwrap();
        for (name, expected) in &input {
            assert_eq!(reader.get_field_value(name).as_ref(), Some(expected));
        }
        let truncation = state as usize % encoded.len();
        assert!(BinaryRecord::from_raw_bytes(encoded[..truncation].to_vec(), &s).is_err());
        let mut changed = encoded;
        let index = state.rotate_left(17) as usize % changed.len();
        changed[index] ^= 1 << (state % 8);
        if let Ok(mut candidate) = BinaryRecord::from_raw_bytes(changed, &s) {
            candidate
                .update_field("id", ValueType::Int64(i64::from(i)))
                .unwrap();
            let reparsed =
                BinaryRecord::from_raw_bytes(candidate.finish().unwrap().to_vec(), &s).unwrap();
            assert_eq!(
                reparsed.get_field_value("id"),
                Some(ValueType::Int64(i64::from(i)))
            );
        }
        reader
            .update_field("id", ValueType::Int64(i64::from(i)))
            .unwrap();
        let edited = BinaryRecord::from_raw_bytes(reader.finish().unwrap().to_vec(), &s).unwrap();
        for (name, expected) in &input[1..] {
            assert_eq!(edited.get_field_value(name).as_ref(), Some(expected));
        }
    }
}
