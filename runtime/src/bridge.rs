//! Shared wire format for language bindings. Each session owns one screen.
use crate::{Runtime, Value, service::Grant};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Load {
        yaml: String,
        #[serde(default)]
        grants: BTreeMap<String, Grant>,
    },
    Render,
    Click {
        id: String,
    },
    Update {
        name: String,
        value: Value,
    },
    Snapshot {
        alias: String,
        values: BTreeMap<String, Value>,
    },
    Observe {
        model: String,
        #[serde(default)]
        value: serde_json::Value,
        #[serde(default)]
        revision: serde_json::Value,
    },
    Edit {
        model: String,
        value: i64,
    },
    Disconnect {
        model: String,
    },
    FinishWrite {
        id: u64,
        #[serde(default)]
        result: serde_json::Value,
    },
    FinishCall {
        id: u64,
        #[serde(default)]
        result: serde_json::Value,
    },
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[derive(Default)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Session {
    runtime: Option<Runtime>,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Session {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn send(&mut self, input: &str) -> String {
        let cmd = match serde_json::from_str(input) {
            Ok(cmd) => cmd,
            Err(error) => {
                return json!({"error":error.to_string(),"invalid_command":true}).to_string();
            }
        };
        match self.execute(cmd) {
            Ok(response) => response,
            Err(error) => json!({"error":error}).to_string(),
        }
    }
}

impl Session {
    fn execute(&mut self, cmd: Command) -> Result<String, String> {
        if let Command::Load { yaml, grants } = cmd {
            if self.runtime.is_some() {
                return Err("Session already loaded".into());
            }
            self.runtime = Some(Runtime::load_with_services(&yaml, grants)?);
            return self.execute(Command::Render);
        }
        let app = self.runtime.as_mut().ok_or("Load a screen first")?;
        let tree = match cmd {
            Command::Load { .. } => unreachable!(),
            Command::Render => app.render(),
            Command::Click { id } => app.dispatch(&id, "click"),
            Command::Update { name, value } => app.update(&name, value),
            Command::Snapshot { alias, values } => app.snapshot(&alias, values),
            Command::Observe {
                model,
                value,
                revision,
            } => match (value.as_i64(), revision.as_u64()) {
                (Some(value), Some(revision)) => app.observe(&model, value, revision),
                _ => {
                    app.disconnect(&model)?;
                    Err("Invalid observation".into())
                }
            },
            Command::Edit { model, value } => app.edit(&model, value),
            Command::Disconnect { model } => app.disconnect(&model),
            // Decode provider payloads after reading the ID so a malformed result
            // still completes the matching request.
            Command::FinishWrite { id, result } => match serde_json::from_value(result) {
                Ok(result) => app.finish_write(id, result),
                Err(_) => app.invalidate_write(id),
            },
            Command::FinishCall { id, result } => {
                let outcome = serde_json::from_value(result)
                    .unwrap_or_else(|_| Err("Unsupported method result".into()));
                app.finish_call(id, outcome)
            }
        }?;
        Ok(json!({"tree":tree,"calls":app.take_calls(),"writes":app.take_writes()}).to_string())
    }
}
