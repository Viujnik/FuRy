use crate::driver_error;
use fury_core::encoder::row::ProjectedValue;
use fury_core::encoder::value::ValueType;
use fury_core::error::{FuryError, Result};
use fury_core::schema::registry::{FieldSchema, FieldType, ModelSchema};
use sqlx_core::{column::Column, decode::Decode, row::Row, types::Type, value::ValueRef};
use sqlx_postgres::{PgRow, Postgres};

pub(crate) fn borrow_value<'row>(
    row: &'row PgRow,
    ordinal: usize,
    field: &FieldSchema,
) -> Result<ProjectedValue<'row>> {
    let name = field.name();
    let ty = field.field_type();
    let null = ProjectedValue::Owned(ValueType::None);
    let value = match ty {
        FieldType::String => checked_get::<&str>(row, ordinal)
            .map_err(|err| type_mismatch(name, "String", err))?
            .map_or(null, ProjectedValue::Text),
        FieldType::Bytes => checked_get::<&[u8]>(row, ordinal)
            .map_err(|err| type_mismatch(name, "Bytes", err))?
            .map_or(null, ProjectedValue::Bytes),
        _ => ProjectedValue::Owned(extract_at(row, ordinal, name, ty)?),
    };
    if !field.is_nullable() && matches!(value, ProjectedValue::Owned(ValueType::None)) {
        return Err(type_mismatch(name, &format!("{ty:?}"), "SQL NULL"));
    }
    Ok(value)
}

/// Projected columns keep their ordinal throughout one prepared SELECT.
pub(crate) fn projection_ordinals(row: &PgRow, schema: &ModelSchema) -> Result<Vec<usize>> {
    validate_projection(row, schema)?;
    schema
        .fields()
        .iter()
        .map(|field| {
            row.try_column(field.name())
                .map(Column::ordinal)
                .map_err(|_| {
                    type_mismatch(
                        field.name(),
                        &format!("{:?}", field.field_type()),
                        "missing SQL column",
                    )
                })
        })
        .collect()
}

fn validate_projection(row: &PgRow, schema: &ModelSchema) -> Result<()> {
    for column in row.columns() {
        let name = column.name();
        if schema.find_field(name).is_some()
            && row.try_column(name).map_err(driver_error)?.ordinal() != column.ordinal()
        {
            return Err(FuryError::Encoding(
                format!("Ambiguous result column '{name}'; use a unique SQL alias").into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn extract_at(
    row: &PgRow,
    column: usize,
    field_name: &str,
    field_type: &FieldType,
) -> Result<ValueType> {
    macro_rules! extract {
        ($source:ty, $variant:ident) => {{
            checked_get::<$source>(row, column)
                .map(|v| v.map(ValueType::$variant).unwrap_or(ValueType::None))
                .map_err(|err| type_mismatch(field_name, stringify!($variant), err))
        }};
    }

    macro_rules! convert {
        ($source:ty, $variant:ident, $target:ty) => {{
            match checked_get::<$source>(row, column) {
                Ok(None) => Ok(ValueType::None),
                Ok(Some(value)) => {
                    <$target>::try_from(value)
                        .map(ValueType::$variant)
                        .map_err(|_| {
                            type_mismatch(
                                field_name,
                                stringify!($variant),
                                "SQL integer out of range",
                            )
                        })
                }
                Err(err) => Err(type_mismatch(field_name, stringify!($variant), err)),
            }
        }};
    }

    match field_type {
        FieldType::Int8 => convert!(i16, Int8, i8),
        FieldType::Int16 => extract!(i16, Int16),
        FieldType::Int32 => extract!(i32, Int32).or_else(|_| convert!(i16, Int32, i32)),
        FieldType::Int64 => extract!(i64, Int64).or_else(|_| convert!(i32, Int64, i64)),
        FieldType::UInt8 => convert!(i16, UInt8, u8),
        FieldType::UInt16 => convert!(i32, UInt16, u16),
        FieldType::UInt32 => match checked_get::<i64>(row, column) {
            Ok(None) => Ok(ValueType::None),
            Ok(Some(value)) => u32::try_from(value)
                .map(ValueType::UInt32)
                .map_err(|_| type_mismatch(field_name, "UInt32", "SQL integer out of range")),
            Err(_) => convert!(i32, UInt32, u32),
        },
        FieldType::UInt64 => convert!(i64, UInt64, u64),
        FieldType::Float32 => extract!(f32, Float32),
        FieldType::Float64 => extract!(f64, Float64).or_else(|_| convert!(f32, Float64, f64)),
        FieldType::Bool => extract!(bool, Bool),
        FieldType::String => extract!(String, String),
        FieldType::Bytes => extract!(Vec<u8>, Bytes),
        FieldType::Date => extract!(chrono::NaiveDate, Date),
        FieldType::DateTime => extract!(chrono::NaiveDateTime, DateTime),
        FieldType::Uuid => extract!(uuid::Uuid, Uuid),
        FieldType::List(_) | FieldType::Map(_, _) | FieldType::Object(_) => {
            Err(FuryError::Encoding(
                format!(
                    "Collection/Object types cannot be extracted directly from row \
             for field '{}'",
                    field_name
                )
                .into(),
            ))
        }
    }
}

// Row::try_get skips SQLx type checks for null. The column contract still applies.
fn checked_get<'r, T>(row: &'r PgRow, column: usize) -> std::result::Result<Option<T>, &'static str>
where
    T: Decode<'r, Postgres> + Type<Postgres>,
{
    let value = row.try_get_raw(column).map_err(|_| "missing SQL column")?;
    let ty = value.type_info();
    if !T::compatible(&ty) {
        return Err("incompatible SQL column type");
    }
    Option::<T>::decode(value).map_err(|_| "invalid SQL column value")
}

/// Helper function to create type mismatch errors.
fn type_mismatch(field: &str, expected: &str, actual: &str) -> FuryError {
    FuryError::TypeMismatch {
        field: field.into(),
        expected: expected.into(),
        actual: actual.into(),
    }
}
