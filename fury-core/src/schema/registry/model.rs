use super::{invalid, FieldType, MAX_FIELDS, MAX_TYPE_DEPTH};
use crate::error::Result;
use std::collections::{HashMap, HashSet};

/// Check nested type depth and the names of referenced opaque objects.
fn validate_type(ty: &FieldType, depth: usize) -> Result<()> {
    if depth > MAX_TYPE_DEPTH {
        return Err(invalid("schema nesting limit exceeded"));
    }
    match ty {
        FieldType::List(inner) => validate_type(inner, depth + 1)?,
        FieldType::Map(k, v) => {
            validate_type(k, depth + 1)?;
            validate_type(v, depth + 1)?;
        }
        FieldType::Object(name) if name.is_empty() || name.len() > 255 => {
            return Err(invalid("invalid object schema name"))
        }
        _ => {}
    }
    Ok(())
}

/// Schema definition for a model.
///
/// Contains the model name, field definitions, and a pre-computed index
/// for fast field lookup by name.
///
/// Deserialization builds the index just like [Self::new]. Call [Self::validate]
/// separately to check the descriptor before using it.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(from = "StoredModel")]
pub struct ModelSchema {
    name: String,
    fields: Vec<FieldSchema>,
    #[serde(skip)]
    field_index: HashMap<String, usize>,
}

#[derive(serde::Deserialize)]
#[serde(rename = "ModelSchema")]
struct StoredModel {
    name: String,
    fields: Vec<FieldSchema>,
}

impl From<StoredModel> for ModelSchema {
    fn from(stored: StoredModel) -> Self {
        Self::new(stored.name, stored.fields)
    }
}

impl ModelSchema {
    /// Creates a new model schema with the given name and fields.
    ///
    /// The field index is built immediately for fast lookup.
    #[must_use]
    pub fn new(name: impl Into<String>, fields: Vec<FieldSchema>) -> Self {
        let field_index = Self::build_field_index(&fields);
        Self {
            name: name.into(),
            fields,
            field_index,
        }
    }

    /// Check model and field names, uniqueness, field count and nested type validity.
    pub fn validate(&self) -> Result<()> {
        if self.name.is_empty() || self.name.len() > 255 {
            return Err(invalid("model name must contain 1..255 UTF-8 bytes"));
        }
        if self.fields.len() > MAX_FIELDS {
            return Err(invalid("too many schema fields"));
        }
        let mut names = HashSet::with_capacity(self.fields.len());
        for field in &self.fields {
            if field.name.is_empty() || field.name.len() > 255 {
                return Err(invalid("field name must contain 1..255 UTF-8 bytes"));
            }
            if !names.insert(field.name.as_str()) {
                return Err(invalid(format!("duplicate field '{}'", field.name)));
            }
            validate_type(&field.field_type, 0)?;
        }
        Ok(())
    }

    /// Returns the model name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns a slice of all fields.
    #[must_use]
    pub fn fields(&self) -> &[FieldSchema] {
        &self.fields
    }

    /// Returns the number of fields.
    #[must_use]
    pub fn fields_count(&self) -> usize {
        self.fields.len()
    }

    /// Finds a field by name.
    ///
    /// Returns `None` if the field does not exist.
    #[must_use]
    pub fn find_field(&self, name: &str) -> Option<&FieldSchema> {
        let idx = self.field_index.get(name)?;
        self.fields.get(*idx)
    }

    /// Returns the index of a field by name.
    ///
    /// Returns `None` if the field does not exist.
    #[must_use]
    pub fn field_index(&self, name: &str) -> Option<usize> {
        self.field_index.get(name).copied()
    }

    // The last occurrence wins until validation rejects a duplicate name.
    fn build_field_index(fields: &[FieldSchema]) -> HashMap<String, usize> {
        let mut index = HashMap::with_capacity(fields.len());
        for (i, field) in fields.iter().enumerate() {
            index.insert(field.name().to_string(), i);
        }
        index
    }
}

/// Schema definition for a single field.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FieldSchema {
    name: String,
    field_type: FieldType,
    nullable: bool,
}

impl FieldSchema {
    /// Creates a new field schema.
    #[must_use]
    pub fn new(name: impl Into<String>, field_type: FieldType, nullable: bool) -> Self {
        Self {
            name: name.into(),
            field_type,
            nullable,
        }
    }

    /// Returns `true` if the field is nullable.
    #[must_use]
    pub const fn is_nullable(&self) -> bool {
        self.nullable
    }

    /// Returns the field name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the field type.
    #[must_use]
    pub fn field_type(&self) -> &FieldType {
        &self.field_type
    }
}

impl PartialEq for ModelSchema {
    /// Determines equality between two model schemas.
    ///
    /// # Implementation Details
    ///
    /// Two schemas are considered equal if their names and ordered field sequences are identical.
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.fields == other.fields
    }
}
