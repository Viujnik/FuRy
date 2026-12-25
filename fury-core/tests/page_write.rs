mod support;

use fury_core::encoder::{
    page::{PageReader, PageWriter, ScalarField},
    row::ProjectedValue,
    value::ValueType,
    DecodeLimits,
};
use fury_core::schema::registry::{FieldSchema, FieldType, ModelSchema};

#[test]
fn restored_models_resolve_scalar_slots_in_frame_order() {
    let limits = DecodeLimits::default();
    for model in support::row_models() {
        for (frame, expected) in support::ROW_FRAMES.into_iter().zip([
            &[(0, 42)][..],
            &[(0, 42), (1, 7)],
            &[(1, 7), (0, 42)],
        ]) {
            let mut page = PageReader::new(frame, &model, 1, &limits).unwrap();
            let mut row = page.next_frame().unwrap().unwrap();
            for &(slot, number) in expected {
                assert!(matches!(
                    row.next_scalar(&model).unwrap(),
                    Some(ScalarField::Known {
                        index,
                        value: ProjectedValue::Owned(ValueType::Int64(value))
                    }) if index == slot && value == number
                ));
            }
            assert!(row.next_scalar(&model).unwrap().is_none());
            assert!(page.next_frame().unwrap().is_none());
        }
    }
}

#[test]
fn failed_rows_do_not_consume_bytes_or_row_budget() {
    let schema = ModelSchema::new(
        "Row",
        vec![
            FieldSchema::new("id", FieldType::Int64, false),
            FieldSchema::new("name", FieldType::String, false),
        ],
    );
    let limits = DecodeLimits {
        max_total_values: 4,
        max_frame_bytes: 128,
        ..DecodeLimits::default()
    };
    let mut writer = PageWriter::new(&schema, 10, &limits).unwrap();
    assert_eq!(writer.remaining_rows(), 2);
    let add = |writer: &mut PageWriter<'_>, name: &str| {
        writer.push(|field| {
            Ok(match field.name() {
                "id" => ProjectedValue::Owned(ValueType::Int64(9)),
                _ => ProjectedValue::Text(name),
            })
        })
    };
    add(&mut writer, "Пилот").unwrap();
    let first = writer.len_bytes();
    assert!(add(&mut writer, &"x".repeat(128)).is_err());
    assert_eq!(writer.remaining_rows(), 1);
    assert_eq!(writer.len_bytes(), first);
    add(&mut writer, "Другой").unwrap();
    assert!(add(&mut writer, "").is_err());

    let bytes = writer.finish();
    let mut reader = PageReader::new(&bytes, &schema, 2, &limits).unwrap();
    for name in ["Пилот", "Другой"] {
        let mut row = reader.next_frame().unwrap().unwrap();
        assert_eq!(row.next_field(&schema).unwrap().unwrap().name, "id");
        assert_eq!(row.next_field(&schema).unwrap().unwrap().text, Some(name));
        assert!(row.next_field(&schema).unwrap().is_none());
    }
    assert!(reader.next_frame().unwrap().is_none());
}

#[test]
fn writer_and_reader_agree_at_the_exact_page_byte_limit() {
    let schema = ModelSchema::new("Row", vec![FieldSchema::new("id", FieldType::Int64, false)]);
    let frame = [11, 0, 0, 0, b'F', 3, 2, b'i', b'd', 1, 86];
    let limits = DecodeLimits {
        max_frame_bytes: frame.len() * 2,
        ..DecodeLimits::default()
    };
    let mut writer = PageWriter::new(&schema, 3, &limits).unwrap();
    assert_eq!(writer.len_bytes(), 0);
    let value = |_: &FieldSchema| Ok(ProjectedValue::Owned(ValueType::Int64(42)));
    writer.push(value).unwrap();
    assert_eq!(writer.len_bytes(), frame.len());
    writer.push(value).unwrap();
    assert_eq!(writer.len_bytes(), limits.max_frame_bytes);
    assert!(writer.push(value).is_err());
    assert_eq!(writer.remaining_rows(), 1);
    let bytes = writer.finish();
    assert_eq!(bytes, frame.repeat(2));
    let mut reader = PageReader::new(&bytes, &schema, 3, &limits).unwrap();
    while let Some(mut row) = reader.next_frame().unwrap() {
        assert!(row.next_field(&schema).unwrap().is_some());
        assert!(row.next_field(&schema).unwrap().is_none());
    }
    assert!(PageReader::new(&frame.repeat(3), &schema, 3, &limits).is_err());
}

#[test]
fn scalar_page_reads_legacy_and_current_values_with_their_own_rules() {
    let schema = ModelSchema::new("Row", vec![FieldSchema::new("id", FieldType::Int64, false)]);
    let limits = DecodeLimits::default();
    let legacy = include_bytes!("fixtures/v2-id42.fury");
    let compact = [11, 0, 0, 0, b'F', 3, 2, b'i', b'd', 1, 86];
    for bytes in [legacy.as_slice(), compact.as_slice()] {
        let mut page = PageReader::new(bytes, &schema, 1, &limits).unwrap();
        let mut row = page.next_frame().unwrap().unwrap();
        assert!(matches!(
            row.next_scalar(&schema).unwrap(),
            Some(ScalarField::Known {
                index: 0,
                value: ProjectedValue::Owned(ValueType::Int64(42))
            })
        ));
        assert!(row.next_scalar(&schema).unwrap().is_none());
    }
    let short_in_v2 = [14, 0, 0, 0, b'F', 2, 2, b'i', b'd', 1, 0, 0, 0, 86];
    let mut page = PageReader::new(&short_in_v2, &schema, 1, &limits).unwrap();
    assert!(page
        .next_frame()
        .unwrap()
        .unwrap()
        .next_scalar(&schema)
        .is_err());
}
