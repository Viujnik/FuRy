use fury_core::{
    encoder::value::ValueType,
    error::FuryError,
    schema::registry::{FieldSchema, FieldType, ModelSchema, SchemaRegistry},
};
use fury_postgres::{DatabasePool, QueryExecutor, SqlValue};
use sqlx_postgres::PgPoolOptions;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[tokio::test]
async fn timed_configuration_is_rejected_before_io() {
    assert!(matches!(
        DatabasePool::connect_timed("invalid", 1, 1, 1).await,
        Err(FuryError::Encoding(_))
    ));
    assert!(matches!(
        DatabasePool::connect_with_limit("invalid", Some(1)).await,
        Err(FuryError::Database(_))
    ));
    for bad in [0, 2_147_483_648, u32::MAX] {
        for (size, acquire, statement) in [(bad, 1, 1), (1, bad, 1), (1, 1, bad)] {
            assert!(matches!(
                DatabasePool::connect_timed("invalid", size, acquire, statement).await,
                Err(FuryError::Encoding(_))
            ));
        }
    }
    for option in [
        "options%5Bstatement_timeout%5D=1",
        "options=-c%20Statement_Timeout%3D0",
        "options=--statement-timeout%3D0",
        "options=-cstatement%5C_timeout%3D0",
        "statement_timeout=0",
    ] {
        let url = format!("postgres://localhost:1/db?{option}");
        assert!(matches!(
            DatabasePool::connect_timed(&url, 1, 1, 1).await,
            Err(FuryError::Encoding(_))
        ));
    }
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn timed_pool_bounds_wait_and_shared_shutdown() {
    let url = std::env::var("FURY_TEST_DATABASE_URL").unwrap();
    let pool = DatabasePool::connect_timed(&url, 1, 150, 250)
        .await
        .unwrap();
    let lease = pool.inner().acquire().await.unwrap();
    let db = QueryExecutor::new(pool.clone(), SchemaRegistry::default());
    let start = Instant::now();
    let error = db.execute_affected("SELECT 1", vec![]).await.unwrap_err();
    assert!(matches!(error, FuryError::Database(msg) if msg.contains("waiting")));
    assert!(start.elapsed() >= Duration::from_millis(140));
    println!("held lease acquire timeout: {:?}", start.elapsed());
    drop(lease);
    let pid: i32 = sqlx_core::query_scalar::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(pool.inner())
        .await
        .unwrap();
    let error = db
        .execute_affected("SELECT pg_sleep(2)", vec![])
        .await
        .unwrap_err();
    assert!(matches!(error, FuryError::Database(msg) if msg.contains("57014")));
    assert!(pool.is_healthy().await);
    let reused: i32 = sqlx_core::query_scalar::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(pool.inner())
        .await
        .unwrap();
    assert_eq!(pid, reused);

    let lease = pool.inner().acquire().await.unwrap();
    let clone = pool.clone();
    let closing = tokio::spawn(async move { clone.close().await });
    pool.inner().close_event().await;
    assert!(!closing.is_finished());
    assert!(!pool.is_healthy_lightweight());
    assert!(matches!(
        db.execute_affected("SELECT 1", vec![]).await,
        Err(FuryError::Database(_))
    ));
    drop(lease);
    closing.await.unwrap();
    pool.close().await;
    assert_eq!(pool.inner().size(), 0);
    assert!(!pool.is_healthy().await);
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn mismatched_new_session_is_never_leased() {
    let url = std::env::var("FURY_TEST_DATABASE_URL").unwrap();
    let pool = DatabasePool::connect_timed(&url, 2, 500, 250)
        .await
        .unwrap();
    let lease = pool.inner().acquire().await.unwrap();
    // Simulate a proxy stripping the startup setting on subsequent sessions.
    let options = url
        .parse::<sqlx_postgres::PgConnectOptions>()
        .unwrap()
        .options([("statement_timeout", 0)]);
    pool.inner().set_connect_options(options);
    assert!(matches!(
        pool.inner().acquire().await,
        Err(sqlx_core::Error::PoolTimedOut)
    ));
    drop(lease);
    pool.close().await;
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn timed_startup_applies_to_every_session_and_preserves_other_options() {
    let url = std::env::var("FURY_TEST_DATABASE_URL").unwrap();
    let separator = if url.contains('?') { '&' } else { '?' };
    let url = format!("{url}{separator}options%5Bwork_mem%5D=8MB");
    let pool = DatabasePool::connect_timed(&url, 2, 2000, 250)
        .await
        .unwrap();
    let mut first = pool.inner().acquire().await.unwrap();
    let mut second = pool.inner().acquire().await.unwrap();
    for conn in [&mut first, &mut second] {
        let settings: (String, String) = sqlx_core::query_as::query_as(
            "SELECT current_setting('statement_timeout'), current_setting('work_mem')",
        )
        .fetch_one(&mut **conn)
        .await
        .unwrap();
        assert_eq!(settings, ("250ms".into(), "8MB".into()));
    }
    drop((first, second));
    pool.close().await;
    let legacy = DatabasePool::connect_with_limit(&url, Some(1))
        .await
        .unwrap();
    legacy.close().await;
}

fn field(ty: FieldType, nullable: bool) -> Arc<ModelSchema> {
    Arc::new(ModelSchema::new(
        "Result",
        vec![FieldSchema::new("n", ty, nullable)],
    ))
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn projected_text_bytes_and_null_match_individual_records() {
    let db = database().await;
    let schema = Arc::new(ModelSchema::new(
        "Ghost",
        vec![
            FieldSchema::new("name", FieldType::String, false),
            FieldSchema::new("data", FieldType::Bytes, true),
        ],
    ));
    let query = "SELECT data, name FROM (VALUES
        (1, 'Круг', decode('00ff', 'hex')),
        (2, '', NULL)
    ) AS laps(n, name, data) ORDER BY n";
    let rows = db.execute_raw(query, vec![]).await.unwrap();
    let mut expected = Vec::new();
    for row in rows {
        let mut encoded = db.row_to_buffer(&row, &schema).unwrap();
        expected.extend_from_slice(encoded.finish().unwrap());
    }
    let streamed = db.fetch_page(query, vec![], &schema, 2).await.unwrap();
    assert_eq!(streamed, expected);
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn bounded_pages_preserve_rows_and_fail_atomically() {
    let db = database().await;
    let schema = field(FieldType::Int64, false);
    let query = "SELECT n FROM generate_series(-1::bigint, $1) AS n ORDER BY n";
    let args = vec![SqlValue::Int64(2)];
    let rows = db.execute_raw(query, args.clone()).await.unwrap();
    let mut expected = Vec::new();
    for row in rows {
        let mut record = db.row_to_buffer(&row, &schema).unwrap();
        record.finish().unwrap();
        expected.extend_from_slice(record.as_bytes().unwrap());
    }
    let page = db
        .fetch_page(query, args.clone(), &schema, 4)
        .await
        .unwrap();
    assert_eq!(page, expected);
    {
        assert!(
            db.fetch_page(query, args.clone(), &schema, 3)
                .await
                .is_err()
        );
        for invalid in [
            "SELECT 1::bigint AS n, 2::bigint AS n",
            "SELECT NULL::bigint AS n",
            "SELECT '3'::text AS n",
        ] {
            assert!(db.fetch_page(invalid, vec![], &schema, 1).await.is_err());
        }
        assert!(db.fetch_page(query, args.clone(), &schema, 4).await.is_ok());
    }
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn single_record_preserves_exact_cardinality_and_driver_errors() {
    let db = database().await;
    let schema = field(FieldType::Int64, false);
    let query = "SELECT n FROM generate_series(1::bigint, $1) AS n";
    for (count, actual) in [(0, 0), (3, 3), (10_000, 10_000)] {
        assert!(matches!(
            db.fetch_record(query, vec![SqlValue::Int64(count)], &schema)
                .await,
            Err(FuryError::QueryResultRowMismatch { expected: 1, actual: n }) if n == actual
        ));
    }

    let row = db
        .fetch_record(query, vec![SqlValue::Int64(1)], &schema)
        .await
        .unwrap();
    assert!(row.is_finished());
    assert_eq!(row.get_field_value("n"), Some(ValueType::Int64(1)));
    assert!(matches!(
        db.fetch_record("SELECT NULL::bigint AS n", vec![], &schema)
            .await,
        Err(FuryError::TypeMismatch { .. })
    ));
    assert!(matches!(
        db.fetch_record(
            "SELECT 1 / (2 - n) AS n FROM generate_series(1::bigint, $1) AS n",
            vec![SqlValue::Int64(2)],
            &schema,
        )
        .await,
        Err(FuryError::Database(_))
    ));
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn collected_records_match_page_and_fail_as_a_batch() {
    let db = database().await;
    let schema = field(FieldType::Int64, false);
    let query = "SELECT n FROM generate_series(1::bigint, 3::bigint) AS n ORDER BY n";
    let page = db.fetch_page(query, vec![], &schema, 3).await.unwrap();
    for max_rows in [None, Some(3)] {
        let records = db
            .fetch_records(query, vec![], &schema, max_rows)
            .await
            .unwrap();
        let bytes: Vec<_> = records
            .iter()
            .flat_map(|record| record.as_bytes().unwrap().iter().copied())
            .collect();
        assert_eq!(bytes, page);
    }
    for max_rows in [Some(0), Some(2)] {
        assert!(matches!(
            db.fetch_records(query, vec![], &schema, max_rows).await,
            Err(FuryError::Encoding(message)) if message.as_ref() == "query exceeds row limit"
        ));
    }
    assert!(
        db.fetch_records(
            "SELECT 1::bigint AS n WHERE false",
            vec![],
            &schema,
            Some(0)
        )
        .await
        .unwrap()
        .is_empty()
    );
    assert!(matches!(
        db.fetch_records(
            "SELECT n FROM (VALUES (1::bigint), (NULL)) AS t(n) ORDER BY n NULLS LAST",
            vec![],
            &schema,
            None,
        )
        .await,
        Err(FuryError::TypeMismatch { .. })
    ));
    assert_eq!(
        db.fetch_records(query, vec![], &schema, Some(3))
            .await
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn query_errors_do_not_expose_bound_values() {
    let db = database().await;
    let schema = field(FieldType::Int64, false);
    let query = "SELECT CAST($1 AS BIGINT) AS n";
    let synthetic_value = SqlValue::String("test-parameter-keep-private".into());
    let error = db
        .fetch_page(query, vec![synthetic_value], &schema, 1)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        FuryError::Database(message)
            if message.as_ref() == "PostgreSQL rejected the request (SQLSTATE 22P02)"
    ));
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn collected_records_obey_the_aggregate_page_byte_limit() {
    let db = database().await;
    let schema = field(FieldType::String, false);
    let query = "SELECT repeat('x', 6 * 1024 * 1024) AS n FROM generate_series(1, $1)";
    let two = vec![SqlValue::Int32(2)];
    let three = vec![SqlValue::Int32(3)];
    let records = db
        .fetch_records(query, two.clone(), &schema, None)
        .await
        .unwrap();
    let joined: Vec<_> = records
        .iter()
        .flat_map(|record| record.as_bytes().unwrap().iter().copied())
        .collect();
    assert_eq!(joined, db.fetch_page(query, two, &schema, 3).await.unwrap());
    assert!(matches!(
        db.fetch_records(query, three.clone(), &schema, None).await,
        Err(FuryError::Encoding(message)) if message.as_ref() == "query exceeds byte limit"
    ));
    assert!(matches!(
        db.fetch_page(query, three, &schema, 3).await,
        Err(FuryError::Encoding(message)) if message.as_ref() == "page exceeds byte limit"
    ));
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn reuses_the_connections_and_shutdown_of_an_application_pool() {
    let dsn = std::env::var("FURY_TEST_DATABASE_URL").expect("disposable database required");
    let existing = PgPoolOptions::new()
        .max_connections(1)
        .connect(&dsn)
        .await
        .unwrap();
    let pool = DatabasePool::from_pool(existing.clone());
    assert!(pool.is_healthy().await);
    let connection = existing.acquire().await.unwrap();
    assert!(!pool.is_healthy_lightweight());
    drop(connection);
    existing.close().await;
    assert!(pool.inner().is_closed());
    assert!(!pool.is_healthy().await);
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn statement_cache_keeps_parameter_types_independent() {
    let dsn = std::env::var("FURY_TEST_DATABASE_URL").expect("disposable database required");
    let pool = DatabasePool::connect_with_limit(&dsn, Some(1))
        .await
        .unwrap();
    let db = QueryExecutor::new(pool, SchemaRegistry::default());
    let schema = field(FieldType::String, true);
    let sql = "SELECT $1::text AS n -- trailing SQL comment";
    for (argument, expected) in [
        (SqlValue::Int64(42), ValueType::String("42".into())),
        (
            SqlValue::String("hello".into()),
            ValueType::String("hello".into()),
        ),
        (SqlValue::TypedNull(FieldType::String), ValueType::None),
        (SqlValue::Int64(13), ValueType::String("13".into())),
    ] {
        let record = db.fetch_record(sql, vec![argument], &schema).await.unwrap();
        assert_eq!(record.get_field_value("n"), Some(expected));
    }
}

async fn database() -> QueryExecutor {
    let dsn = std::env::var("FURY_TEST_DATABASE_URL").expect("disposable database required");
    QueryExecutor::new(
        DatabasePool::connect(&dsn).await.unwrap(),
        SchemaRegistry::default(),
    )
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn checked_integer_ranges() {
    let db = database().await;
    for (ty, min, max, sql) in [
        (FieldType::Int8, -128, 127, "SELECT $1::int4::int2 AS n"),
        (FieldType::UInt8, 0, 255, "SELECT $1::int4::int2 AS n"),
        (FieldType::UInt16, 0, 65535, "SELECT $1::int4 AS n"),
    ] {
        let schema = field(ty, false);
        for n in [min - 1, min, max, max + 1] {
            let rows = db.execute_raw(sql, vec![SqlValue::Int32(n)]).await.unwrap();
            let record = db.row_to_buffer(&rows[0], &schema);
            if (min..=max).contains(&n) {
                let value = match record.unwrap().get_field_value("n").unwrap() {
                    ValueType::Int8(v) => i32::from(v),
                    ValueType::UInt8(v) => i32::from(v),
                    ValueType::UInt16(v) => i32::from(v),
                    other => panic!("wrong value type: {other:?}"),
                };
                assert_eq!(value, n);
            } else {
                assert!(matches!(record, Err(FuryError::TypeMismatch { .. })));
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn mapped_column_must_be_unambiguous() {
    let db = database().await;
    let restored: Arc<ModelSchema> = Arc::new(
        serde_json::from_str(
            r#"{"name":"Result","fields":[{"name":"n","field_type":"Int32","nullable":false}]}"#,
        )
        .unwrap(),
    );
    let duplicate = db
        .execute_raw("SELECT 1 AS n, 2 AS n", vec![])
        .await
        .unwrap();
    assert_eq!(duplicate.len(), 1);
    let extra = db
        .execute_raw("SELECT 42 AS n, 1 AS x, 2 AS x", vec![])
        .await
        .unwrap();
    for schema in [field(FieldType::Int32, false), restored] {
        assert!(matches!(
            db.row_to_buffer(&duplicate[0], &schema),
            Err(FuryError::Encoding(message)) if message.contains("Ambiguous result column 'n'")
        ));
        assert_eq!(
            db.row_to_buffer(&extra[0], &schema)
                .unwrap()
                .get_field_value("n"),
            Some(ValueType::Int32(42))
        );
    }
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn statement_timeout_does_not_poison_a_single_connection_pool() {
    let dsn = std::env::var("FURY_TEST_DATABASE_URL").expect("disposable database required");
    let pool = DatabasePool::connect_with_limit(&dsn, Some(1))
        .await
        .unwrap();
    let db = QueryExecutor::new(pool, SchemaRegistry::default());
    let schema = field(FieldType::Int32, false);
    db.execute_affected("SET statement_timeout = '200ms'", vec![])
        .await
        .unwrap();
    assert!(matches!(
        db.fetch_page("SELECT 1 AS n FROM pg_sleep(1)", vec![], &schema, 1)
            .await,
        Err(FuryError::Database(_))
    ));
    let recovered = db
        .fetch_record("SELECT 7 AS n", vec![], &schema)
        .await
        .unwrap();
    assert_eq!(recovered.get_field_value("n"), Some(ValueType::Int32(7)));
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn null_type_and_bound_bigint() {
    let db = database().await;
    let nullable = field(FieldType::Int64, true);
    let required = field(FieldType::Int64, false);
    let wrong = db
        .execute_raw("SELECT NULL::text AS n", vec![])
        .await
        .unwrap();
    assert!(db.row_to_buffer(&wrong[0], &nullable).is_err());
    let rows = db
        .execute_raw("SELECT NULL::int8 AS n", vec![])
        .await
        .unwrap();
    assert_eq!(
        db.row_to_buffer(&rows[0], &nullable)
            .unwrap()
            .get_field_value("n"),
        Some(ValueType::None)
    );
    assert!(db.row_to_buffer(&rows[0], &required).is_err());
    let rows = db
        .execute_raw("SELECT $1::int8 AS n", vec![SqlValue::Int64(i64::MAX)])
        .await
        .unwrap();
    assert_eq!(
        db.row_to_buffer(&rows[0], &required)
            .unwrap()
            .get_field_value("n"),
        Some(ValueType::Int64(i64::MAX))
    );
}
