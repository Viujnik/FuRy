use fury_core::{
    encoder::{DecodeLimits, buffer::BinaryRecord, frame::FrameReader, value::ValueType},
    schema::registry::{FieldSchema, FieldType, ModelSchema},
};
use fury_mongodb::{Error, encode_documents, fetch_page};
use mongodb::{
    Client,
    bson::{Binary, Bson, Document, doc, spec::BinarySubtype},
};
use std::sync::Arc;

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
