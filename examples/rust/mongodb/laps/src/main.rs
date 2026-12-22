mod flatbuffers;

use fury_core::{
    encoder::{DecodeLimits, frame::FrameReader, value::ValueType},
    schema::registry::{FieldSchema, FieldType, ModelSchema},
};
use fury_mongodb::encode_documents;
use mongodb::bson::{Bson, Document, doc, error};
use std::{hint::black_box, time::Instant};

fn notes(document: &Document) -> Result<Option<&str>, error::Error> {
    match document.get("notes") {
        Some(Bson::Null) => Ok(None),
        _ => document.get_str("notes").map(Some),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "all".into());
    let count: usize = std::env::args()
        .nth(2)
        .as_deref()
        .unwrap_or("1500")
        .parse()?;
    assert!(matches!(
        mode.as_str(),
        "all" | "fury" | "json" | "bson" | "flatbuffers"
    ));
    assert!((1..=20_000).contains(&count));
    let limits = DecodeLimits::default();
    let schema = ModelSchema::new(
        "Lap",
        vec![
            FieldSchema::new("id", FieldType::Int64, false),
            FieldSchema::new("driver", FieldType::String, false),
            FieldSchema::new("lap_ms", FieldType::Int32, false),
            FieldSchema::new("notes", FieldType::String, true),
        ],
    );
    let corpus: Vec<Document> = (0..count)
        .map(|i| {
            doc! {
                "id": 9_007_199_254_740_993_i64 + i as i64,
                "driver": format!("Пилот {i}"),
                "lap_ms": 80_000 + (i % 500) as i32,
                "notes": if i % 3 == 0 { Bson::Null } else { Bson::String(format!("Круг №{i}")) }
            }
        })
        .collect();
    let sample = encode_documents(&corpus, &schema, count, &limits)?;
    let mut remaining = sample.as_slice();
    for document in &corpus {
        let size = u32::from_le_bytes(remaining[..4].try_into()?) as usize;
        let (frame, tail) = remaining.split_at(size);
        let mut reader = FrameReader::new(frame, &limits)?;
        for expected in [
            ValueType::Int64(document.get_i64("id")?),
            ValueType::String(document.get_str("driver")?.into()),
            ValueType::Int32(document.get_i32("lap_ms")?),
            notes(document)?.map_or(ValueType::None, |note| ValueType::String(note.into())),
        ] {
            let field = reader.next_field(&schema).unwrap().unwrap();
            let ty = schema.fields()[field.index.unwrap()].field_type();
            assert_eq!(
                ValueType::from_bytes_with_limits(field.payload, ty, &limits),
                Some(expected)
            );
        }
        assert!(reader.next_field(&schema)?.is_none());
        remaining = tail;
    }
    assert!(remaining.is_empty());

    let json = serde_json::to_vec(&corpus)?;
    let parsed: Vec<serde_json::Value> = serde_json::from_slice(&json)?;
    assert_eq!(parsed.len(), corpus.len());
    for (source, decoded) in corpus.iter().zip(&parsed) {
        assert_eq!(decoded["id"].as_i64(), Some(source.get_i64("id")?));
        assert_eq!(decoded["driver"].as_str(), Some(source.get_str("driver")?));
        assert_eq!(
            decoded["lap_ms"].as_i64(),
            Some(i64::from(source.get_i32("lap_ms")?))
        );
        let value = decoded.get("notes").expect("notes in every JSON row");
        match notes(source)? {
            Some(note) => assert_eq!(value.as_str(), Some(note)),
            None => assert!(value.is_null()),
        }
    }
    let bson = doc! { "rows": corpus.clone() };
    let bson_bytes = bson.to_vec()?;
    let reread = Document::from_reader(bson_bytes.as_slice())?;
    assert_eq!(reread, bson);
    let flat_sample = flatbuffers::encode(&corpus)?;
    flatbuffers::verify(flat_sample.finished_data(), &corpus)?;

    let variants = ["fury", "json", "bson", "flatbuffers"]
        .into_iter()
        .filter(|name| mode == "all" || mode == *name)
        .collect::<Vec<_>>();
    let mut samples = vec![Vec::new(); variants.len()];
    let mut lengths = vec![0; variants.len()];
    for round in 0..350 {
        for step in 0..variants.len() {
            let index = (step + round) % variants.len();
            let start = Instant::now();
            let (storage, start_offset) = match variants[index] {
                "fury" => (
                    encode_documents(black_box(&corpus), &schema, count, &limits)?,
                    0,
                ),
                "json" => (serde_json::to_vec(black_box(&corpus))?, 0),
                "bson" => (black_box(&bson).to_vec()?, 0),
                "flatbuffers" => flatbuffers::encode(black_box(&corpus))?.collapse(),
                _ => unreachable!(),
            };
            let elapsed = start.elapsed().as_secs_f64() * 1_000_000.0;
            lengths[index] = black_box(&storage[start_offset..]).len();
            if round >= 50 {
                samples[index].push(elapsed);
            }
        }
    }
    for (index, name) in variants.iter().enumerate() {
        let times = &mut samples[index];
        times.sort_by(f64::total_cmp);
        println!(
            "{name} rows={count} bytes={} p50={:.1}us p95={:.1}us",
            lengths[index], times[149], times[284]
        );
    }
    Ok(())
}
