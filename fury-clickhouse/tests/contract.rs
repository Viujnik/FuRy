use clickhouse::{Client, Compression, Row};
use fury_clickhouse::{Error, encode_rows, fetch_page};
use fury_core::{
    encoder::{DecodeLimits, buffer::BinaryRecord, row::ProjectedValue, value::ValueType},
    error::{FuryError, Result as WireResult},
    schema::registry::{FieldSchema, FieldType, ModelSchema},
};
use serde::Deserialize;
use std::{sync::Arc, time::Duration};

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
    assert_eq!(page, core_page(&schema, &rows));
}

fn core_page(schema: &Arc<ModelSchema>, rows: &[Lap<'_>]) -> Vec<u8> {
    let mut expected = Vec::new();
    for row in rows {
        let mut record = BinaryRecord::new(Arc::clone(schema));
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
    expected
}

#[test]
fn local_empty_ties_and_late_projection_failure() {
    let model = schema();
    let limits = DecodeLimits::default();
    let rows = [
        Lap {
            id: 8,
            label: Some("first"),
        },
        Lap { id: 8, label: None },
        Lap {
            id: 8,
            label: Some(""),
        },
    ];
    assert!(
        encode_rows(&rows[..0], &model, 0, &limits, project)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        encode_rows(&rows, &model, 3, &limits, project).unwrap(),
        core_page(&model, &rows)
    );
    assert!(encode_rows(&rows, &model, 0, &limits, project).is_err());
    let cap = DecodeLimits {
        max_total_values: 4,
        ..limits
    };
    assert!(encode_rows(&rows, &model, 3, &cap, project).is_err());
    let invalid = ModelSchema::new(
        "Invalid",
        vec![FieldSchema::new("unknown", FieldType::String, false)],
    );
    assert!(matches!(
        encode_rows(&rows, &invalid, 3, &limits, project),
        Err(FuryError::Encoding(_))
    ));
    let required = ModelSchema::new(
        "Required",
        vec![
            FieldSchema::new("id", FieldType::UInt64, false),
            FieldSchema::new("label", FieldType::String, false),
        ],
    );
    assert!(matches!(
        encode_rows(&rows, &required, 3, &limits, project),
        Err(FuryError::InvalidSchema(_))
    ));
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

fn client() -> Result<Client, std::env::VarError> {
    let mut client = Client::default().with_url(std::env::var("FURY_TEST_CLICKHOUSE_URL")?);
    if let Ok(user) = std::env::var("FURY_TEST_CLICKHOUSE_USER") {
        client = client.with_user(user);
    }
    if let Ok(password) = std::env::var("FURY_TEST_CLICKHOUSE_PASSWORD") {
        client = client.with_password(password);
    }
    Ok(client.with_option("max_execution_time", "5"))
}

#[tokio::test]
#[ignore = "requires a disposable ClickHouse server"]
async fn live_validated_cursor_matches_in_memory_rows() -> Result<(), Box<dyn std::error::Error>> {
    let client = client()?;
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

#[tokio::test]
#[ignore = "requires a disposable ClickHouse server"]
async fn live_ordered_ties_empty_and_late_cursor_failure() -> Result<(), Box<dyn std::error::Error>>
{
    let client = client()?.with_compression(Compression::None);
    let version = client
        .query("SELECT version()")
        .fetch_one::<String>()
        .await?;
    println!("ClickHouse {version}");
    let model = schema();
    let limits = DecodeLimits::default();
    let query = |count: u64| {
        client
            .query(
                "SELECT toUInt64(number % 2) AS id,
                        CAST(if(number = 0, NULL, toString(number)) AS Nullable(String)) AS label
                 FROM numbers(?) ORDER BY id, number DESC",
            )
            .bind(count)
    };
    assert!(
        fetch_page::<Lap<'_>, _>(query(0), &model, 0, &limits, project)
            .await?
            .is_empty()
    );
    let rows = [
        Lap {
            id: 0,
            label: Some("2"),
        },
        Lap { id: 0, label: None },
        Lap {
            id: 1,
            label: Some("3"),
        },
        Lap {
            id: 1,
            label: Some("1"),
        },
    ];
    let expected = core_page(&model, &rows);
    assert_eq!(
        fetch_page::<Lap<'_>, _>(query(4), &model, 4, &limits, project).await?,
        expected
    );
    for max_rows in [0, 3] {
        assert!(matches!(
            fetch_page::<Lap<'_>, _>(query(4), &model, max_rows, &limits, project).await,
            Err(Error::Wire(_))
        ));
    }
    let bad = client
        .query("SELECT number AS missing, CAST(NULL AS Nullable(String)) AS label FROM numbers(1)");
    assert!(matches!(
        fetch_page::<Lap<'_>, _>(bad, &model, 1, &limits, project).await,
        Err(Error::Driver(_))
    ));
    let required = ModelSchema::new(
        "Required",
        vec![
            FieldSchema::new("id", FieldType::UInt64, false),
            FieldSchema::new("label", FieldType::String, false),
        ],
    );
    let deadline = Duration::from_secs(5);
    let result = tokio::time::timeout(
        deadline,
        fetch_page::<Lap<'_>, _>(query(4), &required, 4, &limits, project),
    )
    .await?;
    assert!(matches!(
        result,
        Err(Error::Wire(FuryError::InvalidSchema(_)))
    ));
    let recovered = tokio::time::timeout(
        deadline,
        fetch_page::<Lap<'_>, _>(query(4), &model, 4, &limits, project),
    )
    .await??;
    assert_eq!(recovered, expected);
    println!(
        "ClickHouse late Wire error, next query matched {} core bytes",
        expected.len()
    );
    Ok(())
}
