#[allow(dead_code, clippy::all)]
mod lap_generated;

use super::notes;
use ::flatbuffers::FlatBufferBuilder;
use lap_generated::{Lap, LapArgs, LapPage, LapPageArgs, finish_lap_page_buffer, root_as_lap_page};
use mongodb::bson::{Document, error};

pub(super) fn encode(documents: &[Document]) -> Result<FlatBufferBuilder<'static>, error::Error> {
    let mut builder = FlatBufferBuilder::new();
    let mut offsets = Vec::with_capacity(documents.len());
    for document in documents {
        let args = LapArgs {
            id: document.get_i64("id")?,
            driver: Some(builder.create_string(document.get_str("driver")?)),
            lap_ms: document.get_i32("lap_ms")?,
            notes: notes(document)?.map(|note| builder.create_string(note)),
        };
        offsets.push(Lap::create(&mut builder, &args));
    }
    let rows = builder.create_vector(&offsets);
    let page = LapPage::create(&mut builder, &LapPageArgs { rows: Some(rows) });
    finish_lap_page_buffer(&mut builder, page);
    Ok(builder)
}

pub(super) fn verify(
    bytes: &[u8],
    documents: &[Document],
) -> Result<(), Box<dyn std::error::Error>> {
    let rows = root_as_lap_page(bytes)?.rows();
    assert_eq!(rows.len(), documents.len());
    for (row, document) in rows.iter().zip(documents) {
        assert_eq!(row.id(), document.get_i64("id")?);
        assert_eq!(row.driver(), document.get_str("driver")?);
        assert_eq!(row.lap_ms(), document.get_i32("lap_ms")?);
        assert_eq!(row.notes(), notes(document)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mongodb::bson::{Bson, doc};

    #[test]
    fn preserves_note_null_and_empty_string() {
        let rows = [
            doc! {"id": 9_007_199_254_740_993_i64, "driver": "Пилот", "lap_ms": 80_123, "notes": Bson::Null},
            doc! {"id": 9_007_199_254_740_994_i64, "driver": "飛行", "lap_ms": 80_124, "notes": ""},
        ];
        let page = encode(&rows).unwrap();
        verify(page.finished_data(), &rows).unwrap();
    }
}
