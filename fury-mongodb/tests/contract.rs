use fury_core::{
    encoder::{DecodeLimits, buffer::BinaryRecord, frame::FrameReader, value::ValueType},
    schema::registry::{FieldSchema, FieldType, ModelSchema},
};
use fury_mongodb::{Error, encode_documents, fetch_page};
use mongodb::{
    Client,
    bson::{Binary, Bson, Document, doc, spec::BinarySubtype},
    event::{EventHandler, command::CommandEvent},
    options::ClientOptions,
};
use std::{sync::Arc, time::Duration};

fn schema() -> Arc<ModelSchema> {
    Arc::new(ModelSchema::new(
        "MongoRow",
        vec![
            FieldSchema::new("id", FieldType::Int64, false),
            FieldSchema::new("label", FieldType::String, true),
        ],
    ))
}

#[test]
fn invalid_projections_fail_even_without_documents() {
    let limits = DecodeLimits::default();
    for model in [
        ModelSchema::new("Empty", vec![]),
        ModelSchema::new(
            "EmptyName",
            vec![FieldSchema::new("", FieldType::String, true)],
        ),
        ModelSchema::new(
            "Dotted",
            vec![FieldSchema::new("a.b", FieldType::String, true)],
        ),
        ModelSchema::new(
            "Operator",
            vec![FieldSchema::new("$name", FieldType::String, true)],
        ),
        ModelSchema::new(
            "Nul",
            vec![FieldSchema::new("a\0b", FieldType::String, true)],
        ),
        ModelSchema::new(
            "Unsupported",
            vec![FieldSchema::new("score", FieldType::Float32, false)],
        ),
        ModelSchema::new(
            "Nested",
            vec![FieldSchema::new(
                "list",
                FieldType::List(Box::new(FieldType::Int32)),
                false,
            )],
        ),
    ] {
        assert!(
            matches!(
                encode_documents([], &model, 0, &limits),
                Err(Error::Projection(_))
            ),
            "{}",
            model.name()
        );
    }
}

#[test]
fn bson_milliseconds_uuid_and_integer_edges_match_core() {
    let limits = DecodeLimits::default();
    let model = Arc::new(ModelSchema::new(
        "Time",
        vec![
            FieldSchema::new("time", FieldType::DateTime, false),
            FieldSchema::new("uuid", FieldType::Uuid, false),
        ],
    ));
    let uuid = uuid::Uuid::from_bytes([0xab; 16]);
    for (millis, micros) in [(-1, -1000), (0, 0), (1234, 1_234_000)] {
        let document = doc! {
            "time": mongodb::bson::DateTime::from_millis(millis),
            "uuid": Binary { subtype: BinarySubtype::Uuid, bytes: uuid.as_bytes().to_vec() },
        };
        let mut record = BinaryRecord::new(Arc::clone(&model));
        record
            .set_field(
                "time",
                ValueType::DateTime(
                    chrono::DateTime::from_timestamp_micros(micros)
                        .unwrap()
                        .naive_utc(),
                ),
            )
            .unwrap();
        record.set_field("uuid", ValueType::Uuid(uuid)).unwrap();
        assert_eq!(
            encode_documents([&document], &model, 1, &limits).unwrap(),
            record.finish().unwrap()
        );
    }
    let bad_time = doc! { "time": mongodb::bson::DateTime::from_millis(i64::MAX) };
    assert!(
        matches!(encode_documents([&bad_time], &model, 1, &limits), Err(Error::Type(name)) if name == "time")
    );
    let invalid_uuid = doc! {
        "time": mongodb::bson::DateTime::from_millis(0),
        "uuid": Binary { subtype: BinarySubtype::Uuid, bytes: vec![0; 15] },
    };
    assert!(
        matches!(encode_documents([&invalid_uuid], &model, 1, &limits), Err(Error::Type(name)) if name == "uuid")
    );
    for (ty, min, max) in [
        (FieldType::Int8, -128, 127),
        (FieldType::UInt8, 0, 255),
        (FieldType::Int16, -32768, 32767),
        (FieldType::UInt16, 0, 65535),
        (FieldType::Int32, i64::from(i32::MIN), i64::from(i32::MAX)),
        (FieldType::UInt32, 0, i64::from(u32::MAX)),
        (FieldType::Int64, i64::MIN, i64::MAX),
        (FieldType::UInt64, 0, i64::MAX),
    ] {
        let model = ModelSchema::new("Number", vec![FieldSchema::new("n", ty, false)]);
        for value in [min, max] {
            assert!(encode_documents([&doc! {"n": value}], &model, 1, &limits).is_ok());
        }
        for value in [min.checked_sub(1), max.checked_add(1)]
            .into_iter()
            .flatten()
        {
            assert!(
                matches!(encode_documents([&doc! {"n": value}], &model, 1, &limits), Err(Error::Type(name)) if name == "n")
            );
        }
    }
}

#[test]
fn documents_match_core_frames_byte_for_byte() {
    let schema = schema();
    let documents = [
        doc! { "label": "Круг", "other": {"unused": true}, "id": 9007199254740993_i64 },
        doc! { "label": Bson::Null, "id": -1_i32 },
    ];
    let page = encode_documents(&documents, &schema, 2, &DecodeLimits::default()).unwrap();
    let mut expected = Vec::new();
    for (id, label) in [
        (9007199254740993, ValueType::String("Круг".into())),
        (-1, ValueType::None),
    ] {
        let mut record = BinaryRecord::new(Arc::clone(&schema));
        record.set_field("id", ValueType::Int64(id)).unwrap();
        record.set_field("label", label).unwrap();
        expected.extend_from_slice(record.finish().unwrap());
    }
    assert_eq!(page, expected);
}

#[test]
fn borrowed_blobs_match_the_record_writer_at_length_boundaries() {
    let schema = Arc::new(ModelSchema::new(
        "Blobs",
        vec![
            FieldSchema::new("text", FieldType::String, false),
            FieldSchema::new("bytes", FieldType::Bytes, false),
        ],
    ));
    for length in [0, 252, 253, 254, 255, 256, 1024] {
        let text = "x".repeat(length);
        let bytes = vec![0xfe; length];
        let document = doc! {
            "text": &text,
            "bytes": Binary { subtype: BinarySubtype::Generic, bytes: bytes.clone() },
        };
        let page = encode_documents([&document], &schema, 1, &DecodeLimits::default()).unwrap();
        let mut record = BinaryRecord::new(Arc::clone(&schema));
        record.set_field("text", ValueType::String(text)).unwrap();
        record.set_field("bytes", ValueType::Bytes(bytes)).unwrap();
        assert_eq!(page, record.finish().unwrap());
    }
}

#[test]
fn enforces_schema_and_resource_limits() {
    let schema = schema();
    let limits = DecodeLimits::default();
    let document = doc! { "id": 1, "label": "short" };
    assert!(
        encode_documents([], &schema, 0, &limits)
            .unwrap()
            .is_empty()
    );
    for limited in [
        DecodeLimits {
            max_collection_items: 1,
            ..limits
        },
        DecodeLimits {
            max_total_values: 3,
            ..limits
        },
    ] {
        assert!(matches!(
            encode_documents([&document, &document], &schema, 2, &limited),
            Err(Error::Rows)
        ));
    }
    assert!(matches!(
        encode_documents([&document], &schema, 0, &limits),
        Err(Error::Rows)
    ));
    assert!(
        matches!(encode_documents([&doc! {"label": "orphan"}], &schema, 1, &limits), Err(Error::Missing(field)) if field == "id")
    );
    assert!(
        matches!(encode_documents([&document, &doc! {"id": "private value", "label": "last"}], &schema, 2, &limits), Err(Error::Type(field)) if field == "id")
    );
    assert!(
        matches!(encode_documents([&doc! {"id": Bson::Null, "label": "x"}], &schema, 1, &limits), Err(Error::Type(field)) if field == "id")
    );
    assert_eq!(
        encode_documents([&doc! {"id": 1}], &schema, 1, &limits).unwrap(),
        encode_documents([&doc! {"id": 1, "label": Bson::Null}], &schema, 1, &limits).unwrap()
    );
    let tiny = DecodeLimits {
        max_frame_bytes: 16,
        ..limits
    };
    assert!(
        matches!(encode_documents([&doc! {"id": 1, "label": "x".repeat(17)}], &schema, 1, &tiny), Err(Error::Size(field)) if field == "label")
    );
    assert!(matches!(
        encode_documents([&document], &schema, 1, &tiny),
        Err(Error::Wire(_))
    ));
}

#[test]
fn scalar_conversion_has_no_implicit_lossy_fallbacks() {
    let limits = DecodeLimits::default();
    let schema = ModelSchema::new(
        "Scalars",
        vec![
            FieldSchema::new("_id", FieldType::String, false),
            FieldSchema::new("bytes", FieldType::Bytes, false),
            FieldSchema::new("count", FieldType::Int32, false),
            FieldSchema::new("enabled", FieldType::Bool, false),
            FieldSchema::new("score", FieldType::Float64, false),
        ],
    );
    let id = mongodb::bson::oid::ObjectId::from_bytes([0xab; 12]);
    let mut row = doc! {
        "_id": id, "bytes": Binary { subtype: BinarySubtype::Generic, bytes: vec![1, 2] },
        "count": i64::from(i32::MAX), "enabled": true, "score": 1.25
    };
    let page = encode_documents([&row], &schema, 1, &limits).unwrap();
    let mut frame = FrameReader::new(&page, &limits).unwrap();
    for expected in [
        ValueType::String(id.to_hex()),
        ValueType::Bytes(vec![1, 2]),
        ValueType::Int32(i32::MAX),
        ValueType::Bool(true),
        ValueType::Float64(1.25),
    ] {
        let field = frame.next_field(&schema).unwrap().unwrap();
        let ty = schema.fields()[field.index.unwrap()].field_type();
        assert_eq!(
            ValueType::from_bytes_with_limits(field.payload, ty, &limits),
            Some(expected)
        );
    }
    row.insert("count", i64::from(i32::MAX) + 1);
    assert!(
        matches!(encode_documents([&row], &schema, 1, &limits), Err(Error::Type(field)) if field == "count")
    );
    row.insert("count", 1);
    row.insert(
        "bytes",
        Binary {
            subtype: BinarySubtype::Uuid,
            bytes: vec![1; 16],
        },
    );
    assert!(
        matches!(encode_documents([&row], &schema, 1, &limits), Err(Error::Type(field)) if field == "bytes")
    );
    let dotted = ModelSchema::new(
        "Nested",
        vec![FieldSchema::new("a.b", FieldType::String, false)],
    );
    assert!(matches!(
        encode_documents([], &dotted, 0, &limits),
        Err(Error::Projection(_))
    ));
}

#[tokio::test]
#[ignore = "requires a disposable MongoDB server"]
async fn live_empty_sparse_and_effective_limit() -> Result<(), Box<dyn std::error::Error>> {
    let mut options = ClientOptions::parse(std::env::var("FURY_TEST_MONGODB_URI")?).await?;
    options.connect_timeout = Some(Duration::from_secs(5));
    options.server_selection_timeout = Some(Duration::from_secs(5));
    let (send, mut commands) = tokio::sync::mpsc::unbounded_channel();
    options.command_event_handler = Some(EventHandler::callback(move |event| {
        if let CommandEvent::Started(event) = event
            && event.command_name == "find"
        {
            let _ = send.send(event.command);
        }
    }));
    let client = Client::with_options(options)?;
    let db = client.database("fury_adapter_tests");
    let version = db.run_command(doc! {"buildInfo": 1}).await?;
    println!("MongoDB {}", version.get_str("version")?);
    let collection = db.collection::<Document>(&mongodb::bson::oid::ObjectId::new().to_hex());
    let model = schema();
    let limits = DecodeLimits::default();
    let sort = doc! {"id": -1};
    let page = fetch_page(&collection, doc! {}, sort.clone(), &model, 0, &limits).await?;
    assert!(page.is_empty());
    let invalid = ModelSchema::new(
        "Invalid",
        vec![FieldSchema::new("$name", FieldType::String, true)],
    );
    assert!(matches!(
        fetch_page(&collection, doc! {}, sort.clone(), &invalid, 2, &limits).await,
        Err(Error::Projection(_))
    ));
    assert!(commands.try_recv().is_err());
    assert!(
        fetch_page(&collection, doc! {}, sort.clone(), &model, 2, &limits)
            .await?
            .is_empty()
    );
    assert_eq!(commands.try_recv()?.get_i64("limit")?, 2);

    let rows = [
        doc! {"_id": 3, "id": 8, "label": "excluded"},
        doc! {"_id": 2, "id": 9, "label": Bson::Null},
        doc! {"_id": 1, "id": 9, "extra": true},
    ];
    collection.insert_many(rows.clone()).await?;
    let cap = DecodeLimits {
        max_total_values: 4,
        ..limits
    };
    let page = fetch_page(&collection, doc! {}, sort, &model, 10, &cap).await?;
    let query = commands.try_recv()?;
    assert_eq!(query.get_i64("limit")?, 2);
    assert_eq!(query.get_document("sort")?, &doc! {"id": -1, "_id": 1});
    assert_eq!(
        query.get_document("projection")?,
        &doc! {"_id": 0, "id": 1, "label": 1}
    );
    let mut record = BinaryRecord::new(Arc::clone(&model));
    record.set_field("id", ValueType::Int64(9))?;
    record.set_field("label", ValueType::None)?;
    assert_eq!(page, record.finish()?.repeat(2));
    assert!(matches!(
        encode_documents(&rows, &model, 10, &cap),
        Err(Error::Rows)
    ));
    let by_id = ModelSchema::new("Id", vec![FieldSchema::new("_id", FieldType::Int64, false)]);
    let descending = doc! {"_id": -1};
    let page = fetch_page(&collection, doc! {}, descending.clone(), &by_id, 3, &limits).await?;
    assert_eq!(commands.try_recv()?.get_document("sort")?, &descending);
    assert_eq!(page, encode_documents(rows.iter(), &by_id, 3, &limits)?);
    collection.drop().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires a disposable MongoDB server"]
async fn live_late_error_drops_cursor_and_allows_next_query()
-> Result<(), Box<dyn std::error::Error>> {
    let deadline = Duration::from_secs(5);
    let mut options = ClientOptions::parse(std::env::var("FURY_TEST_MONGODB_URI")?).await?;
    options.connect_timeout = Some(deadline);
    options.server_selection_timeout = Some(deadline);
    options.max_pool_size = Some(1);
    let (send, mut killed) = tokio::sync::mpsc::unbounded_channel();
    options.command_event_handler = Some(EventHandler::callback(move |event| {
        if let CommandEvent::Succeeded(event) = event
            && event.command_name == "killCursors"
        {
            let _ = send.send(event.reply);
        }
    }));
    let client = Client::with_options(options)?;
    let db = client.database("fury_adapter_tests");
    let collection = db.collection::<Document>(&mongodb::bson::oid::ObjectId::new().to_hex());
    let rows = (0..130).map(|id| {
        if id == 1 {
            doc! {"_id": id, "id": "bad"}
        } else {
            doc! {"_id": id, "id": id}
        }
    });
    collection.insert_many(rows).await?;
    let model = schema();
    let limits = DecodeLimits::default();
    // The first batch holds 128 documents. Conversion fails on the second
    // with an open server cursor and a valid first row in the private page.
    let result = tokio::time::timeout(
        deadline,
        fetch_page(&collection, doc! {}, doc! {}, &model, 130, &limits),
    )
    .await?;
    assert!(matches!(result, Err(Error::Type(name)) if name == "id"));
    let reply = tokio::time::timeout(deadline, killed.recv())
        .await?
        .unwrap();
    assert_eq!(reply.get_array("cursorsKilled")?.len(), 1);
    let page = tokio::time::timeout(
        deadline,
        fetch_page(&collection, doc! {"_id": 0}, doc! {}, &model, 1, &limits),
    )
    .await??;
    assert_eq!(
        page,
        encode_documents([&doc! {"id": 0}], &model, 1, &limits)?
    );
    println!("MongoDB late Type error, killCursors confirmed, next query succeeded");
    collection.drop().await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires a disposable MongoDB server"]
async fn live_cursor_honors_projection_order_and_limit() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::with_uri_str(std::env::var("FURY_TEST_MONGODB_URI")?).await?;
    let db = client.database("fury_adapter_tests");
    let name = mongodb::bson::oid::ObjectId::new().to_hex();
    let collection = db.collection::<Document>(&name);
    let first = doc! { "_id": 1, "id": 9, "label": "first", "extra": { "unused": [1, 2, 3] } };
    let second = doc! { "_id": 2, "id": 9, "label": "second", "extra": false };
    collection
        .insert_many([
            second.clone(),
            first.clone(),
            doc! { "_id": 3, "label": "missing required source" },
        ])
        .await?;
    let schema = schema();
    let limits = DecodeLimits::default();
    let filter = doc! { "id": 9 };
    let sort = doc! { "id": -1 };
    let bytes = fetch_page(
        &collection,
        filter.clone(),
        sort.clone(),
        &schema,
        2,
        &limits,
    )
    .await?;
    assert_eq!(
        bytes,
        encode_documents([&first, &second], &schema, 2, &limits)?
    );
    let one = fetch_page(&collection, filter, sort, &schema, 1, &limits).await?;
    assert_eq!(one, encode_documents([&first], &schema, 1, &limits)?);
    assert!(matches!(
        fetch_page(
            &collection,
            doc! {"_id": 3},
            doc! {"id": -1},
            &schema,
            3,
            &limits
        )
        .await,
        Err(Error::Missing(_))
    ));
    collection.drop().await?;
    Ok(())
}
