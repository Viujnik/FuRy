use clickhouse::{Client, Compression, Row};
use fury_clickhouse::{Error, encode_rows, fetch_page};
use fury_core::{
    encoder::{DecodeLimits, buffer::BinaryRecord, row::ProjectedValue, value::ValueType},
    error::{FuryError, Result as WireResult},
    schema::registry::{FieldSchema, FieldType, ModelSchema},
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Row, Deserialize)]
struct Lap<'data> {
    id: u64,
    #[serde(borrow)]
    label: Option<&'data str>,
}

fn schema() -> Arc<ModelSchema> {
    Arc::new(ModelSchema::new(
        "Lap",
        vec![
            FieldSchema::new("id", FieldType::UInt64, false),
            FieldSchema::new("label", FieldType::String, true),
        ],
    ))
}

fn project<'row>(row: &'row Lap<'_>, field: &FieldSchema) -> WireResult<ProjectedValue<'row>> {
    let value = match field.name() {
        "id" => ProjectedValue::Owned(ValueType::UInt64(row.id)),
        "label" => row
            .label
            .map_or(ProjectedValue::Owned(ValueType::None), ProjectedValue::Text),
        _ => return Err(FuryError::Encoding("unknown projection column".into())),
    };
    Ok(value)
}

#[test]
fn borrowed_rows_emit_the_same_wire_as_an_individual_record() {
    let schema = schema();
    let rows = [
        Lap {
            id: u64::MAX,
            label: Some("Круг"),
        },
        Lap { id: 0, label: None },
    ];
    let page = encode_rows(
        &rows,
        &schema,
        rows.len(),
        &DecodeLimits::default(),
        project,
    )
    .unwrap();
    let mut expected = Vec::new();
    for row in &rows {
        let mut record = BinaryRecord::new(Arc::clone(&schema));
        record.set_field("id", ValueType::UInt64(row.id)).unwrap();
        record
            .set_field(
                "label",
                row.label
                    .map_or(ValueType::None, |s| ValueType::String(s.into())),
            )
            .unwrap();
        expected.extend_from_slice(record.finish().unwrap());
    }
    assert_eq!(page, expected);
}

#[test]
fn rejects_partially_valid_batches_and_type_mismatches() {
    let schema = schema();
    let rows = [
        Lap { id: 3, label: None },
        Lap {
            id: 2,
            label: Some("Круг"),
        },
    ];
    let limits = DecodeLimits::default();
    assert!(encode_rows(&rows, &schema, 1, &limits, project).is_err());
    let tight = DecodeLimits {
        max_frame_bytes: 32,
        ..limits
    };
    assert!(encode_rows(&rows, &schema, 2, &tight, project).is_err());
    assert!(
        encode_rows(&rows, &schema, 2, &limits, |_, _| Ok(ProjectedValue::Text(
            "wrong type"
        )))
        .is_err()
    );
}

#[tokio::test]
#[ignore = "requires a disposable ClickHouse server"]
async fn live_validated_cursor_matches_in_memory_rows() -> Result<(), Box<dyn std::error::Error>> {
    let mut client = Client::default().with_url(std::env::var("FURY_TEST_CLICKHOUSE_URL")?);
    if let Ok(user) = std::env::var("FURY_TEST_CLICKHOUSE_USER") {
        client = client.with_user(user);
    }
    if let Ok(password) = std::env::var("FURY_TEST_CLICKHOUSE_PASSWORD") {
        client = client.with_password(password);
    }
    let schema = schema();
    let limits = DecodeLimits::default();
    let expected = [
        Lap { id: 3, label: None },
        Lap {
            id: 2,
            label: Some("Круг"),
        },
    ];
    let expected = encode_rows(&expected, &schema, 2, &limits, project)?;
    for client in [
        client.clone().with_compression(Compression::None),
        client
            .with_compression(Compression::Lz4)
            .with_option("network_compression_method", "LZ4"),
    ] {
        let query = || {
            client
                .query(
                    "SELECT number AS id, CAST(if(number % 2 = 0, 'Круг', NULL) AS Nullable(String)) AS label
                     FROM numbers(?) ORDER BY number DESC LIMIT ?",
                )
                .bind(4_u64)
                .bind(2_u64)
        };
        assert_eq!(
            fetch_page::<Lap<'_>, _>(query(), &schema, 2, &limits, project).await?,
            expected
        );
        assert!(matches!(
            fetch_page::<Lap<'_>, _>(query(), &schema, 1, &limits, project).await,
            Err(Error::Wire(_))
        ));
        let invalid =
            client.query("SELECT 'wrong type' AS id, CAST(NULL AS Nullable(String)) AS label");
        assert!(matches!(
            fetch_page::<Lap<'_>, _>(invalid, &schema, 1, &limits, project).await,
            Err(Error::Driver(_))
        ));
    }
    Ok(())
}
