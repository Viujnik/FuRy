use fury_core::{encoder::value::ValueType, error::FuryError, schema::field::FieldType};
use sqlx_core::{arguments::Arguments, encode::Encode, error::BoxDynError, types::Type};
use sqlx_postgres::{PgArguments, Postgres};

/// SQL query argument value for binding to prepared statements.
#[derive(Clone, Debug)]
pub enum SqlValue {
    Int8(i8),
    Int16(i16),
    Int32(i32),
    Int64(i64),
    UInt8(u8),
    UInt16(u16),
    UInt32(u32),
    UInt64(u64),
    Float32(f32),
    Float64(f64),
    String(String),
    Bytes(Vec<u8>),
    Bool(bool),
    DateTime(chrono::NaiveDateTime),
    Date(chrono::NaiveDate),
    Uuid(uuid::Uuid),
    Null,
    TypedNull(FieldType),
}

impl SqlValue {
    /// Binds this value to SQLx query arguments.
    ///
    /// Unsigned and sub-16-bit integers are cast to the smallest signed type
    /// supported by the concrete PostgreSQL driver.
    ///
    /// # Errors
    ///
    /// Returns an error if the value cannot be bound to the arguments.
    pub fn bind_to(self, arguments: &mut PgArguments) -> std::result::Result<(), BoxDynError> {
        self.bind_with_oid(arguments).map(drop)
    }

    // Return the same PostgreSQL type identifier SQLx appends to PgArguments.
    // Deriving it at binding keeps typed NULL and non-NULL mappings in sync.
    pub(crate) fn bind_with_oid(self, arguments: &mut PgArguments) -> Result<u32, BoxDynError> {
        fn add<'query, T>(args: &mut PgArguments, value: T) -> Result<u32, BoxDynError>
        where
            T: Encode<'query, Postgres> + Type<Postgres>,
        {
            let oid = value
                .produces()
                .unwrap_or_else(T::type_info)
                .oid()
                .ok_or("SQL argument must have a PostgreSQL type OID")?;
            args.add(value)?;
            Ok(oid.0)
        }

        match self {
            SqlValue::Int8(v) => add(arguments, i16::from(v)),
            SqlValue::UInt8(v) => add(arguments, i16::from(v)),
            SqlValue::UInt16(v) => add(arguments, i32::from(v)),
            SqlValue::UInt32(v) => add(arguments, i64::from(v)),
            SqlValue::UInt64(v) => add(
                arguments,
                i64::try_from(v).map_err(|_| BoxDynError::from("UInt64 exceeds i64::MAX"))?,
            ),
            SqlValue::Int16(v) => add(arguments, v),
            SqlValue::Int32(v) => add(arguments, v),
            SqlValue::Int64(v) => add(arguments, v),
            SqlValue::Float32(v) => add(arguments, v),
            SqlValue::Float64(v) => add(arguments, v),
            SqlValue::String(v) => add(arguments, v),
            SqlValue::Bytes(v) => add(arguments, v),
            SqlValue::Bool(v) => add(arguments, v),
            SqlValue::DateTime(v) => add(arguments, v),
            SqlValue::Date(v) => add(arguments, v),
            SqlValue::Uuid(v) => add(arguments, v),
            SqlValue::Null => add(arguments, Option::<i32>::None),
            SqlValue::TypedNull(ty) => match ty {
                FieldType::Int8 | FieldType::Int16 | FieldType::UInt8 => {
                    add(arguments, Option::<i16>::None)
                }
                FieldType::Int32 | FieldType::UInt16 => add(arguments, Option::<i32>::None),
                FieldType::Int64 | FieldType::UInt32 | FieldType::UInt64 => {
                    add(arguments, Option::<i64>::None)
                }
                FieldType::Float32 => add(arguments, Option::<f32>::None),
                FieldType::Float64 => add(arguments, Option::<f64>::None),
                FieldType::String => add(arguments, Option::<String>::None),
                FieldType::Bytes => add(arguments, Option::<Vec<u8>>::None),
                FieldType::Bool => add(arguments, Option::<bool>::None),
                FieldType::Date => add(arguments, Option::<chrono::NaiveDate>::None),
                FieldType::DateTime => add(arguments, Option::<chrono::NaiveDateTime>::None),
                FieldType::Uuid => add(arguments, Option::<uuid::Uuid>::None),
                _ => Err("unsupported typed NULL argument".into()),
            },
        }
    }
}

impl TryFrom<ValueType> for SqlValue {
    type Error = FuryError;

    fn try_from(value: ValueType) -> Result<Self, Self::Error> {
        Ok(match value {
            ValueType::None => Self::Null,
            ValueType::Int8(n) => Self::Int8(n),
            ValueType::Int16(n) => Self::Int16(n),
            ValueType::Int32(n) => Self::Int32(n),
            ValueType::Int64(n) => Self::Int64(n),
            ValueType::UInt8(n) => Self::UInt8(n),
            ValueType::UInt16(n) => Self::UInt16(n),
            ValueType::UInt32(n) => Self::UInt32(n),
            ValueType::UInt64(n) => Self::UInt64(n),
            ValueType::Float32(n) => Self::Float32(n),
            ValueType::Float64(n) => Self::Float64(n),
            ValueType::Bool(b) => Self::Bool(b),
            ValueType::String(s) => Self::String(s),
            ValueType::Bytes(b) => Self::Bytes(b),
            ValueType::Date(d) => Self::Date(d),
            ValueType::DateTime(d) => Self::DateTime(d),
            ValueType::Uuid(u) => Self::Uuid(u),
            _ => return Err(FuryError::Encoding("unsupported SQL argument type".into())),
        })
    }
}
