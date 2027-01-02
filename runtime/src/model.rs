use crate::{Node, Runtime, Value};

/// The longest text a writable property can have, in bytes.
const MAX_TEXT: usize = 1024;

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub enum Status {
    Stale,
    Ready,
    Pending,
    Error(String),
}

impl Status {
    pub(crate) fn is_ready(&self) -> bool {
        *self == Self::Ready
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Write {
    pub id: u64,
    pub model: String,
    pub value: Value,
    pub base_revision: u64,
}

#[derive(Clone)]
pub(crate) struct Binding {
    min: Option<i64>,
    max: Option<i64>,
    confirmed: Value,
    revision: Option<u64>,
    pending: Option<Write>,
    queued: Option<Value>,
    error: Option<String>,
}

impl Binding {
    pub fn new(confirmed: Value, min: Option<i64>, max: Option<i64>) -> Self {
        Self {
            min,
            max,
            confirmed,
            revision: None,
            pending: None,
            queued: None,
            error: None,
        }
    }

    /// Whether the property can have this value.
    pub fn contains(&self, value: &Value) -> bool {
        match (&self.confirmed, value) {
            (Value::Integer(_), Value::Integer(n)) => {
                self.min.is_none_or(|min| *n >= min) && self.max.is_none_or(|max| *n <= max)
            }
            (Value::Boolean(_), Value::Boolean(_)) => true,
            (Value::String(_), Value::String(text)) => text.len() <= MAX_TEXT,
            _ => false,
        }
    }

    pub fn display(&self) -> &Value {
        self.queued
            .as_ref()
            .or(self.pending.as_ref().map(|w| &w.value))
            .unwrap_or(&self.confirmed)
    }

    pub(super) fn status(&self, screen: &crate::Screen) -> Result<Status, String> {
        Ok(if self.revision.is_none() {
            Status::Stale
        } else if self.pending.is_some() {
            Status::Pending
        } else if let Some(error) = &self.error {
            screen.spend(error.len())?;
            Status::Error(error.clone())
        } else {
            Status::Ready
        })
    }

    fn confirm(&mut self, value: Value, revision: u64) -> Result<(), String> {
        if !self.contains(&value) {
            return Err("Property outside service range".into());
        }
        self.confirmed = value;
        self.revision = Some(revision);
        self.error = None;
        Ok(())
    }
}

impl Node {
    pub(crate) fn is_empty_card(&self) -> bool {
        matches!(self, Node::Card(_)) && self.is_empty()
    }

    fn is_empty(&self) -> bool {
        match self {
            Node::Column(children)
            | Node::Row(children)
            | Node::Card(children)
            | Node::Grid { children, .. } => children.iter().all(Node::is_empty),
            Node::Keyed { child, .. } | Node::Component { child, .. } => child.is_empty(),
            _ => false,
        }
    }

    fn accepts(&self, path: &str, new: &Value) -> bool {
        match self {
            Node::Column(children)
            | Node::Row(children)
            | Node::Card(children)
            | Node::Grid { children, .. } => children.iter().any(|child| child.accepts(path, new)),
            Node::Keyed { child, .. } => child.accepts(path, new),
            Node::Slider {
                model,
                min,
                max,
                step,
                ..
            } => {
                model == path
                    && matches!(new, Value::Integer(n)
                        if (*min..=*max).contains(n) && (n - min) % step == 0)
            }
            Node::Switch { model, .. } => model == path && matches!(new, Value::Boolean(_)),
            Node::Select { model, options, .. } => {
                model == path && options.iter().any(|o| &o.value == new)
            }
            _ => false,
        }
    }
}

impl Runtime {
    pub(crate) fn properties_ready(&self) -> bool {
        self.screen
            .bindings
            .values()
            .all(|binding| binding.revision.is_some())
    }

    pub fn take_writes(&mut self) -> Vec<Write> {
        std::mem::take(&mut self.writes)
    }

    fn binding(&self, model: &str) -> Result<Binding, String> {
        self.screen
            .bindings
            .get(model)
            .cloned()
            .ok_or_else(|| format!("Unknown model '{model}'"))
    }

    /// Apply a fresh sample from the current subscription.
    pub fn observe(
        &mut self,
        model: &str,
        value: impl Into<Value>,
        revision: u64,
    ) -> Result<Node, String> {
        let mut b = self.binding(model)?;
        if b.revision.is_some_and(|r| revision <= r) {
            return self.render();
        }
        match b
            .confirm(value.into(), revision)
            .and_then(|()| self.commit_binding(model, b))
        {
            Ok(tree) => Ok(tree),
            Err(error) => {
                self.disconnect(model)?;
                Err(error)
            }
        }
    }

    /// Change a service property or local state through a visible widget.
    pub fn edit(&mut self, model: &str, value: impl Into<Value>) -> Result<Node, String> {
        let value = value.into();
        let binding = self.screen.bindings.get(model).cloned();
        if binding.as_ref().is_some_and(|b| b.revision.is_none()) {
            return Err(format!("Stale model '{model}'"));
        }
        if !self.render()?.accepts(model, &value) {
            return Err(format!("No active widget accepts this value for '{model}'"));
        }
        let Some(mut b) = binding else {
            return self.update(model, value);
        };
        if !b.contains(&value) {
            return Err(format!("Unexpected value for '{model}'"));
        }
        b.queued = Some(value);
        b.error = None;
        self.commit_binding(model, b)
    }

    fn pending_model(&self, id: u64) -> Option<String> {
        self.screen
            .bindings
            .iter()
            .find(|(_, b)| b.pending.as_ref().is_some_and(|w| w.id == id))
            .map(|(name, _)| name.clone())
    }

    pub(crate) fn invalidate_write(&mut self, id: u64) -> Result<Node, String> {
        match self.pending_model(id) {
            Some(model) => self.disconnect(&model),
            None => self.render(),
        }
    }

    /// A successful response carries the provider's actual value and revision.
    pub fn finish_write(
        &mut self,
        id: u64,
        result: Result<(Value, u64), String>,
    ) -> Result<Node, String> {
        let Some(model) = self.pending_model(id) else {
            return self.render();
        };
        let mut b = self.binding(&model)?;
        let write = b.pending.take().unwrap();
        match result {
            Ok((value, revision)) => {
                if revision <= write.base_revision
                    || !b.contains(&value)
                    || (b.revision == Some(revision) && b.confirmed != value)
                {
                    return self.disconnect(&model);
                }
                if b.revision.is_none_or(|r| revision > r) {
                    b.confirm(value, revision)?;
                }
            }
            Err(error) => {
                b.queued = None;
                b.error = Some(crate::display_error(error));
            }
        }
        // A completion is final even when its new value fails to render.
        self.commit_binding(&model, b)
            .or_else(|_| self.disconnect(&model))
    }

    /// Drop outstanding edits before the host replaces the subscription.
    pub fn disconnect(&mut self, model: &str) -> Result<Node, String> {
        let b = self.binding(model)?;
        self.commit_binding(model, Binding::new(b.confirmed.clone(), b.min, b.max))
            .or_else(|_| self.require_reload())
    }

    fn commit_binding(&mut self, model: &str, mut b: Binding) -> Result<Node, String> {
        let mut outgoing = None;
        if b.pending.is_none()
            && let Some(value) = b.queued.take()
            && value != b.confirmed
        {
            let write = Write {
                id: self.next_id,
                model: model.into(),
                value,
                base_revision: b.revision.ok_or("Missing revision")?,
            };
            b.pending = Some(write.clone());
            outgoing = Some(write);
        }
        let pending_id = b.pending.as_ref().map(|w| w.id);
        let (alias, name) = model.split_once('.').ok_or("Invalid model")?;
        let Some(Value::Object(values)) = self.screen.state.get(alias) else {
            return Err("Missing service".into());
        };
        let mut values = values.clone();
        values.insert(name.into(), b.display().clone());
        let previous = self.screen.bindings.insert(model.into(), b).unwrap();
        let tree = self
            .replace(alias, Value::Object(values))
            .inspect_err(|_| {
                self.screen.bindings.insert(model.into(), previous);
            })?;
        self.writes
            .retain(|w| w.model != model || Some(w.id) == pending_id);
        if let Some(write) = outgoing {
            self.next_id += 1;
            self.writes.push(write);
        }
        Ok(tree)
    }
}
