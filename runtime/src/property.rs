//! Translate revisioned provider replies into the existing model operations.
use crate::{Node, Runtime, Write};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Properties(BTreeMap<String, Property>);

#[derive(Default)]
struct Property {
    epoch: Option<String>,
    pending: Option<Request>,
}

enum Request {
    Read(u64),
    Write(u64),
}

#[derive(Deserialize)]
struct State {
    epoch: String,
    revision: u64,
    value: i64,
    #[serde(default)]
    conflict: bool,
}

impl Properties {
    pub fn poll(&mut self, app: &mut Runtime, model: String) -> Result<Option<Value>, String> {
        if !app.screen.bindings.contains_key(&model) {
            return Err(format!("Unknown model '{model}'"));
        }
        let property = self.0.entry(model.clone()).or_default();
        if property.pending.is_some() {
            return Ok(None);
        }
        let id = app.next_id;
        app.next_id += 1;
        property.pending = Some(Request::Read(id));
        Ok(Some(json!({"id":id,"model":model,"payload":null})))
    }

    pub fn write(&mut self, write: &Write) -> Option<Value> {
        let property = self.0.get_mut(&write.model)?;
        let epoch = property.epoch.as_ref()?;
        // A write supersedes a poll that was still in flight.
        property.pending = Some(Request::Write(write.id));
        Some(json!({"id":write.id,"model":write.model,"payload":{
            "epoch":epoch,"base_revision":write.base_revision,"value":write.value
        }}))
    }

    pub fn disconnect(&mut self, model: &str) {
        self.0.remove(model);
    }

    pub fn finish(&mut self, app: &mut Runtime, id: u64, result: Value) -> Result<Node, String> {
        let Some((model, property)) = self.0.iter_mut().find(
            |(_, p)| matches!(p.pending, Some(Request::Read(n) | Request::Write(n)) if n == id),
        ) else {
            return app.render();
        };
        let writing = matches!(property.pending.take(), Some(Request::Write(_)));
        if writing && result == json!({"rejected":true}) {
            return app.finish_write(id, Err("The provider rejected this change.".into()));
        }
        let Ok(state) = serde_json::from_value::<State>(result) else {
            return app.disconnect(model);
        };
        if state.epoch.is_empty()
            || state.epoch.len() > 128
            || state.revision == 0
            || state.revision > 9_007_199_254_740_991
            || state.value.unsigned_abs() > 9_007_199_254_740_991
            || (!writing && state.conflict)
        {
            return app.disconnect(model);
        }
        let restarted = property.epoch.as_ref().is_some_and(|e| e != &state.epoch);
        if restarted {
            app.disconnect(model)?;
        }
        property.epoch = Some(state.epoch);
        if !writing || restarted {
            return app.observe(model, state.value, state.revision);
        }
        if state.conflict {
            app.observe(model, state.value, state.revision)?;
            return app.finish_write(id, Err("Value changed elsewhere. Try again.".into()));
        }
        app.finish_write(id, Ok((state.value, state.revision)))
    }
}
