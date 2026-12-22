mod support;

use fury_core::{
    encoder::{value::ValueType, DecodeLimits},
    schema::registry::FieldType,
};
use support::schema;

#[test]
fn projected_blobs_match_owned_values_and_roll_back() {
    use fury_core::encoder::{
        frame::append_row,
        row::{append_projected_row, ProjectedValue},
    };

    let schema = schema(&[
        ("name", FieldType::String, false),
        ("data", FieldType::Bytes, true),
    ]);
    let limits = DecodeLimits::default();
    let text = "Заезд";
    let bytes = [3; 254];
    let mut expected = Vec::new();
    append_row(&mut expected, &schema, &limits, |field| {
        Ok(match field.field_type() {
            FieldType::String => ValueType::String(text.into()),
            _ => ValueType::Bytes(bytes.to_vec()),
        })
    })
    .unwrap();
    let mut output = Vec::new();
    let row = |field: &fury_core::schema::registry::FieldSchema| {
        Ok(match field.field_type() {
            FieldType::String => ProjectedValue::Text(text),
            _ => ProjectedValue::Bytes(&bytes),
        })
    };
    append_projected_row(&mut output, &schema, &limits, row).unwrap();
    assert_eq!(output, expected);
    let limited = DecodeLimits {
        max_frame_bytes: 2 * output.len() - 1,
        ..limits
    };
    assert!(append_projected_row(&mut output, &schema, &limited, row).is_err());
    assert_eq!(output, expected);
}
