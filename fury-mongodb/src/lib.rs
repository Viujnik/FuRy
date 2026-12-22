//! Convert a bounded MongoDB query or BSON document sequence to a FuRy framed page.

use fury_core::{
    encoder::{DecodeLimits, page::PageWriter, row::ProjectedValue, value::ValueType},
    error::FuryError,
    schema::registry::{FieldSchema, FieldType, ModelSchema},
};
use mongodb::{
    Collection,
    bson::{Bson, Document, spec::BinarySubtype},
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("MongoDB projection is incompatible with field '{0}'")]
    Projection(String),
    #[error("MongoDB document is missing field '{0}'")]
    Missing(String),
    #[error("BSON field '{0}' has an incompatible type or value")]
    Type(String),
    #[error("field '{0}' exceeds the page byte limit")]
    Size(String),
    #[error("document sequence exceeds the page row limit")]
    Rows,
    #[error(transparent)]
    Wire(#[from] FuryError),
    #[error(transparent)]
    Driver(#[from] mongodb::error::Error),
}

type Result<T> = std::result::Result<T, Error>;

/// Serialize up to the requested number of documents from a sorted query.
///
/// The caller supplies a trusted MongoDB filter and sort. Only fields named by
/// the schema are requested from the server. If encoding fails, no partial
/// page is returned. A zero row limit yields an empty page without a query.
pub async fn fetch_page(
    collection: &Collection<Document>,
    filter: Document,
    mut sort: Document,
    schema: &ModelSchema,
    max_rows: usize,
    limits: &DecodeLimits,
) -> Result<Vec<u8>> {
    let mut page = page_writer(schema, max_rows, limits)?;
    if page.remaining_rows() == 0 {
        return Ok(page.finish());
    }
    if !sort.contains_key("_id") {
        sort.insert("_id", 1);
    }
    let mut projection = Document::new();
    projection.insert("_id", 0);
    for field in schema.fields() {
        projection.insert(field.name(), 1);
    }
    // MongoDB interprets a projection containing only {_id: 0} as exclusion.
    // Reject empty document projections in Page::new instead of fetching all fields.
    let limit = i64::try_from(page.remaining_rows()).map_err(|_| Error::Rows)?;
    let mut cursor = collection
        .find(filter)
        .projection(projection)
        .sort(sort)
        .limit(limit)
        .batch_size(page.remaining_rows().min(128) as u32)
        .await?;
    while cursor.advance().await? {
        push_document(&mut page, &cursor.deserialize_current()?, limits)?;
    }
    Ok(page.finish())
}

/// Encode an already bounded sequence of BSON documents in iteration order.
/// Exceeding a limit rejects the entire page.
pub fn encode_documents<'a>(
    documents: impl IntoIterator<Item = &'a Document>,
    schema: &ModelSchema,
    max_rows: usize,
    limits: &DecodeLimits,
) -> Result<Vec<u8>> {
    let mut page = page_writer(schema, max_rows, limits)?;
    for document in documents {
        push_document(&mut page, document, limits)?;
    }
    Ok(page.finish())
}

fn page_writer<'a>(
    schema: &'a ModelSchema,
    max_rows: usize,
    limits: &'a DecodeLimits,
) -> Result<PageWriter<'a>> {
    if schema.fields().is_empty() {
        return Err(Error::Projection("empty field list".into()));
    }
    for field in schema.fields() {
        if field.name().starts_with('$')
            || field.name().contains(['.', '\0'])
            || !matches!(
                field.field_type(),
                FieldType::Int8
                    | FieldType::Int16
                    | FieldType::Int32
                    | FieldType::Int64
                    | FieldType::UInt8
                    | FieldType::UInt16
                    | FieldType::UInt32
                    | FieldType::UInt64
                    | FieldType::Bool
                    | FieldType::Float64
                    | FieldType::String
                    | FieldType::Bytes
                    | FieldType::DateTime
                    | FieldType::Uuid
            )
        {
            return Err(Error::Projection(field.name().to_owned()));
        }
    }
    Ok(PageWriter::new(schema, max_rows, limits)?)
}

fn push_document(
    page: &mut PageWriter<'_>,
    document: &Document,
    limits: &DecodeLimits,
) -> Result<()> {
    if page.remaining_rows() == 0 {
        return Err(Error::Rows);
    }
    let mut adapter_error = None;
    let max_bytes = limits.max_frame_bytes.saturating_sub(page.len_bytes());
    let result = page.push(|field| {
        value(document, field, max_bytes).map_err(|error| {
            adapter_error = Some(error);
            FuryError::Encoding("invalid BSON projection".into())
        })
    });
    if let Some(error) = adapter_error {
        return Err(error);
    }
    result.map_err(Error::from)
}

fn value<'a>(
    document: &'a Document,
    field: &FieldSchema,
    max_bytes: usize,
) -> Result<ProjectedValue<'a>> {
    let name = field.name();
    let source = match document.get(name) {
        Some(value) => value,
        None if field.is_nullable() => return Ok(ProjectedValue::Owned(ValueType::None)),
        None => return Err(Error::Missing(name.to_owned())),
    };
    let invalid = || Error::Type(name.to_owned());
    // Reject oversized source values before writing to the destination.
    let bounded = |size| {
        if size <= max_bytes {
            Ok(())
        } else {
            Err(Error::Size(name.to_owned()))
        }
    };
    let owned = match (field.field_type(), source) {
        (_, Bson::Null) if field.is_nullable() => ValueType::None,
        (FieldType::Bool, Bson::Boolean(value)) => ValueType::Bool(*value),
        (ty, Bson::Int32(value)) => integer(ty, i64::from(*value)).ok_or_else(invalid)?,
        (ty, Bson::Int64(value)) => integer(ty, *value).ok_or_else(invalid)?,
        (FieldType::DateTime, Bson::DateTime(value)) => {
            let timestamp = chrono::DateTime::from_timestamp_millis(value.timestamp_millis())
                .ok_or_else(invalid)?;
            ValueType::DateTime(timestamp.naive_utc())
        }
        (FieldType::Uuid, Bson::Binary(value)) if value.subtype == BinarySubtype::Uuid => {
            ValueType::Uuid(uuid::Uuid::from_bytes(
                value.bytes.as_slice().try_into().map_err(|_| invalid())?,
            ))
        }
        (FieldType::Float64, Bson::Double(value)) => ValueType::Float64(*value),
        (FieldType::String, Bson::ObjectId(value)) => {
            bounded(24)?;
            ValueType::String(value.to_hex())
        }
        (FieldType::String, Bson::String(value)) => {
            bounded(value.len())?;
            return Ok(ProjectedValue::Text(value));
        }
        (FieldType::Bytes, Bson::Binary(value)) if value.subtype == BinarySubtype::Generic => {
            bounded(value.bytes.len())?;
            return Ok(ProjectedValue::Bytes(&value.bytes));
        }
        _ => return Err(invalid()),
    };
    Ok(ProjectedValue::Owned(owned))
}

fn integer(ty: &FieldType, number: i64) -> Option<ValueType> {
    Some(match ty {
        FieldType::Int8 => ValueType::Int8(number.try_into().ok()?),
        FieldType::Int16 => ValueType::Int16(number.try_into().ok()?),
        FieldType::Int32 => ValueType::Int32(number.try_into().ok()?),
        FieldType::Int64 => ValueType::Int64(number),
        FieldType::UInt8 => ValueType::UInt8(number.try_into().ok()?),
        FieldType::UInt16 => ValueType::UInt16(number.try_into().ok()?),
        FieldType::UInt32 => ValueType::UInt32(number.try_into().ok()?),
        FieldType::UInt64 => ValueType::UInt64(number.try_into().ok()?),
        _ => return None,
    })
}
