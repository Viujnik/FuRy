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
#[ignore = "requires a disposable PostgreSQL server"]
async fn invalid_static_inputs_never_dispatch_sql() {
    let db = single_slot().await;
    db.execute_affected("CREATE TEMP SEQUENCE dispatch", vec![])
        .await
        .unwrap();
    let sql = "SELECT nextval('dispatch') AS n WHERE false";
    for schema in [
        Arc::new(ModelSchema::new("Empty", vec![])),
        field(FieldType::List(Box::new(FieldType::Int64)), false),
        Arc::new(ModelSchema::new(
            "Duplicate",
            vec![
                FieldSchema::new("n", FieldType::Int64, false),
                FieldSchema::new("n", FieldType::Int64, false),
            ],
        )),
    ] {
        assert!(matches!(
            db.fetch_record(sql, vec![], &schema).await,
            Err(FuryError::InvalidSchema(_))
        ));
        assert!(matches!(
            db.fetch_records(sql, vec![], &schema, None).await,
            Err(FuryError::InvalidSchema(_))
        ));
        assert!(matches!(
            db.fetch_page(sql, vec![], &schema, 1).await,
            Err(FuryError::InvalidSchema(_))
        ));
    }
    let schema = field(FieldType::Int64, false);
    let sql = "SELECT nextval('dispatch') AS n";
    assert!(matches!(
        db.fetch_records(sql, vec![], &schema, Some(100_001)).await,
        Err(FuryError::Encoding(_))
    ));
    assert!(matches!(
        db.fetch_page(sql, vec![], &schema, 100_001).await,
        Err(FuryError::Encoding(_))
    ));
    let count: i64 = sqlx_core::query_scalar::query_scalar(
        "SELECT count(*) FROM pg_prepared_statements WHERE statement LIKE 'SELECT nextval(%'",
    )
    .fetch_one(db.pool().inner())
    .await
    .unwrap();
    assert_eq!(count, 0);
    let sql = "SELECT nextval('dispatch') AS n WHERE $1::bigint IS NOT NULL";
    for arg in [
        SqlValue::UInt64(i64::MAX as u64 + 1),
        SqlValue::TypedNull(FieldType::Object("Other".into())),
    ] {
        assert!(matches!(
            db.execute_affected(sql, vec![arg]).await,
            Err(FuryError::Encoding(_))
        ));
    }
    let sql = "SELECT nextval('dispatch') AS n";
    let one = db.fetch_record(sql, vec![], &schema).await.unwrap();
    assert_eq!(one.get_field_value("n"), Some(ValueType::Int64(1)));
    let many = db.fetch_records(sql, vec![], &schema, None).await.unwrap();
    assert_eq!(many[0].get_field_value("n"), Some(ValueType::Int64(2)));
    let page = db.fetch_page(sql, vec![], &schema, 1).await.unwrap();
    let row = fury_core::encoder::buffer::BinaryRecord::from_raw_bytes(page, &schema).unwrap();
    assert_eq!(row.get_field_value("n"), Some(ValueType::Int64(3)));
    assert_eq!(db.execute_affected(sql, vec![]).await.unwrap(), 1);
    let count: i64 = sqlx_core::query_scalar::query_scalar("SELECT last_value FROM dispatch")
        .fetch_one(db.pool().inner())
        .await
        .unwrap();
    assert_eq!(count, 4);
    println!("3B dispatch: 0 invalid, 4 executions for 4 calls");
}

async fn single_slot() -> QueryExecutor {
    let url = std::env::var("FURY_TEST_DATABASE_URL").unwrap();
    let pool = DatabasePool::connect_with_limit(&url, Some(1))
        .await
        .unwrap();
    QueryExecutor::new(pool, SchemaRegistry::default())
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn matched_empty_and_nonempty_projections() {
    let db = single_slot().await;
    let schema = field(FieldType::Int64, true);
    for (projection, duplicate) in [
        ("1::bigint AS other", false),
        ("1::bigint AS n, 2::bigint AS n", true),
        ("'wrong'::text AS n", false),
        ("NULL::text AS n", false),
    ] {
        let query = format!("SELECT {projection} WHERE $1");
        let empty = || vec![SqlValue::Bool(false)];
        assert!(
            db.fetch_page(&query, empty(), &schema, 0)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            db.fetch_records(&query, empty(), &schema, Some(0))
                .await
                .unwrap()
                .is_empty()
        );
        assert!(matches!(
            db.fetch_record(&query, empty(), &schema).await,
            Err(FuryError::QueryResultRowMismatch {
                expected: 1,
                actual: 0
            })
        ));
        let one = || vec![SqlValue::Bool(true)];
        for error in [
            db.fetch_record(&query, one(), &schema).await.err().unwrap(),
            db.fetch_records(&query, one(), &schema, None)
                .await
                .err()
                .unwrap(),
            db.fetch_page(&query, one(), &schema, 1).await.unwrap_err(),
        ] {
            if duplicate {
                assert!(matches!(error, FuryError::Encoding(_)));
            } else {
                assert!(matches!(error, FuryError::TypeMismatch { .. }));
            }
        }
    }
    let query = "SELECT 1 AS extra, NULL::bigint AS n, 2 AS extra";
    let one = db.fetch_record(query, vec![], &schema).await.unwrap();
    assert_eq!(one.get_field_value("n"), Some(ValueType::None));
    assert_eq!(
        one.as_bytes().unwrap(),
        db.fetch_page(query, vec![], &schema, 1).await.unwrap()
    );
    let required = field(FieldType::Int64, false);
    let late = "SELECT n FROM (VALUES (1::bigint), (NULL)) AS t(n) ORDER BY n NULLS LAST";
    assert!(matches!(
        db.fetch_records(late, vec![], &required, None).await,
        Err(FuryError::TypeMismatch { .. })
    ));
    assert!(matches!(
        db.fetch_page(late, vec![], &required, 2).await,
        Err(FuryError::TypeMismatch { .. })
    ));
    assert!(db.pool().is_healthy().await);
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn exact_row_cell_and_byte_limits() {
    let db = single_slot().await;
    let schema = field(FieldType::Int64, false);
    let query = "SELECT n FROM generate_series(1::bigint, $1) AS n";
    let count = |n| vec![SqlValue::Int64(n)];
    let records = db
        .fetch_records(query, count(100_000), &schema, None)
        .await
        .unwrap();
    assert_eq!(records.len(), 100_000);
    let page = db
        .fetch_page(query, count(100_000), &schema, 100_000)
        .await
        .unwrap();
    assert!(records.iter().flat_map(|r| r.as_bytes().unwrap()).eq(&page));
    assert!(matches!(
        db.fetch_records(query, count(100_001), &schema, None).await,
        Err(FuryError::Encoding(_))
    ));
    assert!(matches!(
        db.fetch_page(query, count(100_001), &schema, 100_000).await,
        Err(FuryError::Encoding(_))
    ));
    assert!(matches!(
        db.fetch_page(query, count(1), &schema, 0).await,
        Err(FuryError::Encoding(_))
    ));
    assert_eq!(
        db.execute_raw(query, count(100_001)).await.unwrap().len(),
        100_001
    );
    let wide = Arc::new(ModelSchema::new(
        "Wide",
        vec![
            FieldSchema::new("n", FieldType::Int64, false),
            FieldSchema::new("m", FieldType::Int64, false),
        ],
    ));
    let query = "SELECT n, n AS m FROM generate_series(1::bigint, $1) AS n";
    assert_eq!(
        db.fetch_records(query, count(50_000), &wide, None)
            .await
            .unwrap()
            .len(),
        50_000
    );
    assert!(matches!(
        db.fetch_page(query, count(50_001), &wide, 100_000).await,
        Err(FuryError::Encoding(_))
    ));
    assert!(matches!(
        db.fetch_records(query, count(50_001), &wide, None).await,
        Err(FuryError::Encoding(_))
    ));
    let schema = field(FieldType::String, false);
    let query = "SELECT repeat('x', $1) AS n";
    // v3 header (6), name (2), extended length (5), blob header (5).
    let limit = 16 * 1024 * 1024;
    let exact = || vec![SqlValue::Int32(limit - 18)];
    let page = db.fetch_page(query, exact(), &schema, 1).await.unwrap();
    assert_eq!(page.len(), limit as usize);
    let records = db
        .fetch_records(query, exact(), &schema, None)
        .await
        .unwrap();
    assert_eq!(records[0].as_bytes().unwrap(), page);
    drop(records);
    assert_eq!(
        db.fetch_record(query, exact(), &schema)
            .await
            .unwrap()
            .as_bytes()
            .unwrap(),
        page
    );
    let overflow = || vec![SqlValue::Int32(limit - 17)];
    assert!(matches!(
        db.fetch_page(query, overflow(), &schema, 1).await,
        Err(FuryError::Encoding(_))
    ));
    assert!(matches!(
        db.fetch_records(query, overflow(), &schema, None).await,
        Err(FuryError::Encoding(_))
    ));
    assert!(matches!(
        db.fetch_record(query, overflow(), &schema).await,
        Err(FuryError::Encoding(_))
    ));
    assert!(db.pool().is_healthy().await);
    println!("3B limits: 100000 rows, 100000 cells, {limit} bytes");
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn command_counts_and_argument_boundaries() {
    let db = single_slot().await;
    assert_eq!(
        db.execute_affected("CREATE TEMP TABLE counts (id bigint)", vec![])
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        db.execute_affected("UPDATE counts SET id = 1", vec![])
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        db.execute_affected("INSERT INTO counts VALUES (1), (2)", vec![])
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        db.execute_affected("DELETE FROM counts", vec![])
            .await
            .unwrap(),
        2
    );
    let schema = field(FieldType::UInt64, false);
    let query = "SELECT $1 AS n";
    let max = i64::MAX as u64;
    let row = db
        .fetch_record(query, vec![SqlValue::UInt64(max)], &schema)
        .await
        .unwrap();
    assert_eq!(row.get_field_value("n"), Some(ValueType::UInt64(max)));
    for bad in [max + 1, u64::MAX] {
        assert!(matches!(
            db.fetch_page(query, vec![SqlValue::UInt64(bad)], &schema, 1)
                .await,
            Err(FuryError::Encoding(_))
        ));
    }
    assert!(matches!(
        db.execute_affected("SELECT 1", vec![SqlValue::Null; 65536])
            .await,
        Err(FuryError::Encoding(_))
    ));
    let sql = "SELECT pg_typeof($1)::text AS n";
    let schema = field(FieldType::String, false);
    for (value, name) in [
        (SqlValue::Int8(-1), "smallint"),
        (SqlValue::UInt8(255), "smallint"),
        (SqlValue::Int16(-1), "smallint"),
        (SqlValue::UInt16(65535), "integer"),
        (SqlValue::Int32(-1), "integer"),
        (SqlValue::Null, "integer"),
        (SqlValue::UInt32(u32::MAX), "bigint"),
        (SqlValue::Int64(-1), "bigint"),
        (SqlValue::UInt64(max), "bigint"),
        (SqlValue::Float32(1.0), "real"),
        (SqlValue::Float64(1.0), "double precision"),
        (SqlValue::Bool(true), "boolean"),
        (SqlValue::String("x".into()), "text"),
        (SqlValue::Bytes(vec![]), "bytea"),
        (SqlValue::TypedNull(FieldType::Uuid), "uuid"),
        (SqlValue::TypedNull(FieldType::Date), "date"),
        (
            SqlValue::TypedNull(FieldType::DateTime),
            "timestamp without time zone",
        ),
    ] {
        let row = db.fetch_record(sql, vec![value], &schema).await.unwrap();
        assert_eq!(
            row.get_field_value("n"),
            Some(ValueType::String(name.into()))
        );
    }
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn first_row_is_projected_before_the_rest_of_the_stream() {
    let db = single_slot().await;
    let schema = field(FieldType::Int64, false);
    // The second large row flushes the tail of the first DataRow from
    // PostgreSQL's output buffer. The third row sleeps.
    let query =
        "SELECT repeat('x', 32768) AS n, pg_sleep((i / 3) * 2) FROM generate_series(1, 3) i";
    let start = Instant::now();
    let error = tokio::time::timeout(
        Duration::from_secs(1),
        db.fetch_page(query, vec![], &schema, 3),
    )
    .await
    .unwrap();
    assert!(matches!(error, Err(FuryError::TypeMismatch { .. })));
    println!("3B first row rejected after {:?}", start.elapsed());
    assert!(db.pool().is_healthy().await);
}

#[tokio::test]
#[ignore = "requires a disposable PostgreSQL server"]
async fn shared_user_fixture() {
    let db = single_slot().await;
    let schema = Arc::new(ModelSchema::new(
        "User",
        vec![
            FieldSchema::new("id", FieldType::Int64, false),
            FieldSchema::new("display_name", FieldType::String, false),
            FieldSchema::new("payload", FieldType::Bytes, false),
            FieldSchema::new("note", FieldType::String, true),
        ],
    ));
    let sql = "SELECT display_name, note, payload, id FROM (VALUES
        (9007199254740993::bigint, 'Ada'::text, decode('', 'hex'), $2),
        (9007199254740994::bigint, 'Лин'::text, decode('00ff', 'hex'), ''::text),
        (9007199254740995::bigint, 'Мира'::text, decode('01', 'hex'), 'Повтор')
    ) AS users(id, display_name, payload, note) WHERE id >= $1 ORDER BY id";
    let args = || {
        vec![
            SqlValue::Int64(9007199254740993),
            SqlValue::TypedNull(FieldType::String),
        ]
    };
    let records = db
        .fetch_records(sql, args(), &schema, Some(3))
        .await
        .unwrap();
    assert_eq!(records.len(), 3);
    for (index, (name, bytes, note)) in [
        ("Ada", vec![], ValueType::None),
        ("Лин", vec![0, 255], ValueType::String("".into())),
        ("Мира", vec![1], ValueType::String("Повтор".into())),
    ]
    .into_iter()
    .enumerate()
    {
        let row = &records[index];
        assert_eq!(
            row.get_field_value("id"),
            Some(ValueType::Int64(9007199254740993 + index as i64))
        );
        assert_eq!(
            row.get_field_value("display_name"),
            Some(ValueType::String(name.into()))
        );
        assert_eq!(
            row.get_field_value("payload"),
            Some(ValueType::Bytes(bytes))
        );
        assert_eq!(row.get_field_value("note"), Some(note));
    }
    let page = db.fetch_page(sql, args(), &schema, 3).await.unwrap();
    assert!(records.iter().flat_map(|r| r.as_bytes().unwrap()).eq(&page));
    db.pool().close().await;
    if let Some(path) = std::env::var_os("FURY_TEST_PAGE_OUTPUT") {
        std::fs::write(path, page).unwrap();
    }
}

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
