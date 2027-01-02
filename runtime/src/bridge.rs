//! Shared wire format for language bindings. Each session owns one screen.
use crate::{Runtime, Value, service::Grant};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    /// Resolve the app's capabilities, or confirm that the approved ones are unchanged.
    RequestAccess {
        id: String,
        capabilities: serde_json::Value,
        /// The manifest's `optional` capabilities.
        optional: Option<Vec<String>>,
    },
    LoadBundle {
        id: String,
        bundle: serde_json::Value,
        /// Each provider's catalog, by the procedure it came from.
        providers: Option<BTreeMap<String, Vec<serde_json::Value>>>,
        #[serde(default)]
        grants: BTreeMap<String, Grant>,
    },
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
        values: serde_json::Value,
    },
    PollProperty {
        model: String,
    },
    FinishProperty {
        id: u64,
        #[serde(default)]
        result: serde_json::Value,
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
        value: Value,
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
    properties: crate::property::Properties,
    /// None until requested. Empty for an app that requires nothing.
    access: Option<Vec<crate::access::Access>>,
    provider_mode: bool,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Session {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn send(&mut self, input: &str) -> String {
        if input.len() > 1_048_576 {
            return json!({"error":"Command size limit exceeded","invalid_command":true})
                .to_string();
        }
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
        if let Command::RequestAccess {
            id,
            capabilities,
            optional,
        } = &cmd
        {
            let access = crate::access::Access::resolve(
                id,
                capabilities,
                optional.as_deref().unwrap_or_default(),
            )?;
            // A capability that becomes available later waits until the app is opened again.
            let approved = self.access.get_or_insert_with(|| access.clone());
            if approved.iter().any(|a| !access.contains(a)) {
                return Err("The provider changed".into());
            }
            return Ok(json!({"access":approved}).to_string());
        }
        let mut routes = None;
        let cmd = if matches!(cmd, Command::Load { .. } | Command::LoadBundle { .. }) {
            if self.runtime.is_some() {
                return Err("Session already loaded".into());
            }
            self.runtime = Some(match cmd {
                Command::Load { yaml, grants } => Runtime::load_with_services(&yaml, grants)?,
                Command::LoadBundle {
                    id,
                    bundle,
                    grants,
                    providers: None,
                } => Runtime::load_bundle(&id, bundle, grants)?,
                Command::LoadBundle {
                    id,
                    bundle,
                    grants,
                    providers: Some(providers),
                } => {
                    if !grants.is_empty() {
                        return Err("Choose providers or explicit grants".into());
                    }
                    let access = self.access.as_ref().ok_or("Request access first")?;
                    let crate::bundle::Loaded {
                        runtime,
                        routes: models,
                        methods,
                        permission,
                    } = crate::bundle::load_properties(&id, bundle, providers, access)?;
                    self.provider_mode = true;
                    for alias in models.as_object().into_iter().flatten().map(|(key, _)| key) {
                        if !alias.contains('.') {
                            self.properties.add_snapshot(alias);
                        }
                    }
                    routes = Some((models, methods, permission));
                    runtime
                }
                _ => unreachable!(),
            });
            Command::Render
        } else {
            cmd
        };
        let app = self.runtime.as_mut().ok_or("Load a screen first")?;
        let mut requests = Vec::new();
        let tree = match cmd {
            Command::PollProperty { model } => {
                let tree = app.render()?;
                requests.extend(self.properties.poll(app, model)?);
                Ok(tree)
            }
            Command::FinishProperty { id, result } => self.properties.finish(app, id, result),
            Command::RequestAccess { .. } | Command::Load { .. } | Command::LoadBundle { .. } => {
                unreachable!()
            }
            Command::Render => app.render(),
            Command::Click { id } => app.dispatch(&id, "click"),
            Command::Update { name, value } => app.update(&name, value),
            Command::Snapshot { alias, values } => {
                let values = serde_json::from_value(values)
                    .map_err(|_| "Invalid service snapshot".to_string());
                app.apply_snapshot(&alias, values)
            }
            Command::Observe {
                model,
                value,
                revision,
            } => match (serde_json::from_value::<Value>(value), revision.as_u64()) {
                (Ok(value), Some(revision)) => app.observe(&model, value, revision),
                _ => {
                    app.disconnect(&model)?;
                    Err("Invalid observation".into())
                }
            },
            Command::Edit { model, value } => app.edit(&model, value),
            Command::Disconnect { model } => {
                self.properties.disconnect(&model);
                app.disconnect(&model)
            }
            // Decode provider payloads after reading the ID so a malformed result
            // still completes the matching request.
            Command::FinishWrite { id, result } => match serde_json::from_value(result) {
                Ok(result) => app.finish_write(id, result),
                Err(_) => app.invalidate_write(id),
            },
            Command::FinishCall { id, result } => {
                self.properties.discard_reads();
                // Without an assignment, only success or failure matters.
                let error = match result.get("Ok") {
                    Some(_) => None,
                    None => Some(result["Err"].as_str().unwrap_or("Action failed").into()),
                };
                match app.finish_press(id, error) {
                    Some(done) => done,
                    None => app.finish_call(
                        id,
                        serde_json::from_value(result)
                            .unwrap_or_else(|_| Err("Unsupported method result".into())),
                    ),
                }
            }
        }?;
        let mut writes = app.take_writes();
        writes.retain(|write| {
            if let Some(request) = self.properties.write(write) {
                requests.push(request);
                false
            } else {
                true
            }
        });
        let mut response = json!({"tree":tree,"calls":app.take_calls(),"writes":writes});
        if !requests.is_empty() {
            response["properties"] = json!(requests);
        }
        if let Some(title) = app.title() {
            response["title"] = json!(title);
        }
        if let Some(id) = app.screen_id() {
            response["screen_id"] = json!(id);
        }
        if self.provider_mode {
            response["properties_ready"] =
                json!(app.properties_ready() && self.properties.snapshots_ready());
        }
        if let Some((routes, methods, permission)) = routes {
            response["permission"] = json!(permission);
            response["routes"] = routes;
            response["methods"] = methods;
        }
        Ok(response.to_string())
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::Session;
    use std::ffi::{CStr, CString, c_char};

    #[unsafe(no_mangle)]
    pub extern "C" fn meshine_new() -> *mut Session {
        Box::into_raw(Box::new(Session::new()))
    }

    /// Safety: the caller owns the live session exclusively and supplies a
    /// NUL-terminated UTF-8 string. Free the result with meshine_free_string.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn meshine_send(
        session: *mut Session,
        input: *const c_char,
    ) -> *mut c_char {
        if session.is_null() || input.is_null() {
            return std::ptr::null_mut();
        }
        let Ok(input) = unsafe { CStr::from_ptr(input) }.to_str() else {
            return std::ptr::null_mut();
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            unsafe { &mut *session }.send(input)
        }));
        result
            .ok()
            .and_then(|s| CString::new(s).ok())
            .map_or(std::ptr::null_mut(), CString::into_raw)
    }

    /// Safety: pass a live pointer returned by meshine_send exactly once.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn meshine_free_string(ptr: *mut c_char) {
        if !ptr.is_null() {
            drop(unsafe { CString::from_raw(ptr) });
        }
    }

    /// Safety: pass a live pointer returned by meshine_new exactly once.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn meshine_free(session: *mut Session) {
        if !session.is_null() {
            drop(unsafe { Box::from_raw(session) });
        }
    }
}
