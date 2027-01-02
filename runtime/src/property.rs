//! Translate revisioned provider replies into the existing model operations.
use crate::{Node, Runtime, Write};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Properties {
    models: BTreeMap<String, Property>,
    snapshots: BTreeMap<String, Snapshot>,
}

/// A read-only service, polled by its alias.
#[derive(Default)]
struct Snapshot {
    pending: Option<u64>,
    ready: bool,
}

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
    value: crate::Value,
    #[serde(default)]
    conflict: bool,
}

impl Properties {
    pub fn add_snapshot(&mut self, alias: &str) {
        self.snapshots.insert(alias.into(), Snapshot::default());
    }

    pub fn snapshots_ready(&self) -> bool {
        self.snapshots.values().all(|s| s.ready)
    }

    pub fn poll(&mut self, app: &mut Runtime, model: String) -> Result<Option<Value>, String> {
        if let Some(snapshot) = self.snapshots.get_mut(&model) {
            if snapshot.pending.is_some() {
                return Ok(None);
            }
            let id = app.next_id;
            app.next_id += 1;
            snapshot.pending = Some(id);
            return Ok(Some(json!({"id":id,"model":model,"payload":null})));
        }
        if !app.screen.bindings.contains_key(&model) {
            return Err(format!("Unknown model '{model}'"));
        }
        let property = self.models.entry(model.clone()).or_default();
        if property.pending.is_some() {
            return Ok(None);
        }
        let id = app.next_id;
        app.next_id += 1;
        property.pending = Some(Request::Read(id));
        Ok(Some(json!({"id":id,"model":model,"payload":null})))
    }

    pub fn write(&mut self, write: &Write) -> Option<Value> {
        let property = self.models.get_mut(&write.model)?;
        let epoch = property.epoch.as_ref()?;
        // A write supersedes a poll that was still in flight.
        property.pending = Some(Request::Write(write.id));
        Some(json!({"id":write.id,"model":write.model,"payload":{
            "epoch":epoch,"base_revision":write.base_revision,"value":write.value
        }}))
    }

    /// Ignore reads that started before a change, so the next poll reads again.
    pub fn discard_reads(&mut self) {
        for snapshot in self.snapshots.values_mut() {
            snapshot.pending = None;
        }
        for property in self.models.values_mut() {
            if matches!(property.pending, Some(Request::Read(_))) {
                property.pending = None;
            }
        }
    }

    pub fn disconnect(&mut self, model: &str) {
        self.models.remove(model);
    }

    pub fn finish(&mut self, app: &mut Runtime, id: u64, result: Value) -> Result<Node, String> {
        if let Some((alias, snapshot)) = self
            .snapshots
            .iter_mut()
            .find(|(_, s)| s.pending == Some(id))
        {
            snapshot.pending = None;
            let values = serde_json::from_value(result).ok().filter(|values| {
                app.screen
                    .services
                    .get(alias)
                    .is_some_and(|service| service.check_snapshot(values).is_ok())
            });
            snapshot.ready = values.is_some();
            return match values {
                Some(values) => app.apply_snapshot(alias, Ok(values)),
                None => app.render(),
            };
        }
        let Some((model, property)) = self.models.iter_mut().find(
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
            || matches!(state.value, crate::Value::Integer(n) if n.unsigned_abs() > 9_007_199_254_740_991)
            || app
                .screen
                .bindings
                .get(model)
                .is_none_or(|b| !b.contains(&state.value))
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
