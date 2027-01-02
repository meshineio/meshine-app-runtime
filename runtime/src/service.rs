//! Host-approved service descriptions and snapshots.
use crate::{State, Value};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Type {
    Integer,
    Boolean,
    String,
    List,
    Object,
}

impl Type {
    pub(crate) fn check(&self, value: &Value) -> Result<(), String> {
        match (self, value) {
            (Self::Integer, Value::Integer(_))
            | (Self::Boolean, Value::Boolean(_))
            | (Self::String, Value::String(_))
            | (Self::List, Value::List(_))
            | (Self::Object, Value::Object(_)) => Ok(()),
            _ => Err(format!("Expected {self:?}")),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Property {
    #[serde(rename = "type")]
    pub kind: Type,
    #[serde(default)]
    pub writable: bool,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub unit: Option<String>,
}

impl Property {
    /// Whether a widget can edit it.
    pub(crate) fn editable(&self) -> bool {
        self.writable && !matches!(self.kind, Type::List | Type::Object)
    }

    /// A valid value to render with until the first reading. Hosts keep it hidden.
    pub(crate) fn placeholder(&self) -> Value {
        match self.kind {
            Type::Integer => {
                Value::Integer(self.min.unwrap_or_else(|| self.max.unwrap_or(0).min(0)))
            }
            Type::Boolean => Value::Boolean(false),
            Type::String => Value::String(String::new()),
            Type::List => Value::List(Vec::new()),
            Type::Object => Value::Object(BTreeMap::new()),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Method {
    #[serde(default)]
    pub args: Vec<Type>,
    pub result: Option<Type>,
}

impl Method {
    pub fn check_args(&self, args: &[Value]) -> Result<(), String> {
        if self.args.len() != args.len() {
            return Err(format!("Expected {} arguments", self.args.len()));
        }
        for (kind, value) in self.args.iter().zip(args) {
            kind.check(value)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub id: String,
    #[serde(default)]
    pub properties: BTreeMap<String, Property>,
    #[serde(default)]
    pub methods: BTreeMap<String, Method>,
    #[serde(default)]
    pub events: BTreeMap<String, Type>,
}

impl Service {
    pub fn check_event(&self, name: &str, payload: &Value) -> Result<(), String> {
        self.events
            .get(name)
            .ok_or_else(|| format!("Unknown event '{name}'"))?
            .check(payload)
    }

    pub(crate) fn check_snapshot(&self, values: &State) -> Result<(), String> {
        if values.len() != self.properties.len() {
            return Err(format!("Expected a complete snapshot for '{}'", self.id));
        }
        for (name, property) in &self.properties {
            let value = values
                .get(name)
                .ok_or_else(|| format!("Missing property '{name}'"))?;
            property
                .kind
                .check(value)
                .map_err(|e| format!("{name}: {e}"))?;
            if property.min.is_some() || property.max.is_some() {
                let Value::Integer(n) = value else {
                    return Err(format!("Range requires an integer property '{name}'"));
                };
                if property.min.is_some_and(|min| *n < min)
                    || property.max.is_some_and(|max| *n > max)
                {
                    return Err(format!("Property '{name}' is out of range"));
                }
            }
        }
        Ok(())
    }
}

/// One approved service and its initial property values.
#[derive(Deserialize)]
pub struct Grant {
    pub service: Service,
    pub snapshot: BTreeMap<String, Value>,
}

/// A request addressed by the alias in the host's grant table.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Call {
    pub id: u64,
    pub alias: String,
    pub method: String,
    pub args: Vec<Value>,
}
