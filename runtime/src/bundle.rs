//! Load a resolved manifest from an authenticated host. The host supplies
//! approved grants separately and verifies publisher and device identity.
use crate::{Grant, Runtime, Screen};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Manifest {
    app: App,
    entry_screen: String,
    screens: BTreeMap<String, Value>,
    #[serde(default)]
    uses: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct App {
    id: String,
}

fn validate(value: &Value, depth: usize, remaining: &mut usize) -> Result<(), String> {
    if depth > 32 || *remaining == 0 {
        return Err("Manifest depth or node limit exceeded".into());
    }
    *remaining -= 1;
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key.len() > 256 {
                    return Err("Manifest key limit exceeded".into());
                }
                validate(child, depth + 1, remaining)?;
            }
        }
        Value::Array(items) => {
            for child in items {
                validate(child, depth + 1, remaining)?;
            }
        }
        Value::String(text) if text.len() > 8192 => {
            return Err("Manifest string limit exceeded".into());
        }
        _ => {}
    }
    Ok(())
}

impl Runtime {
    pub fn load_bundle(
        id: &str,
        bundle: Value,
        grants: BTreeMap<String, Grant>,
    ) -> Result<Self, String> {
        validate(&bundle, 0, &mut 10_000)?;
        let mut manifest: Manifest = serde_json::from_value(bundle).map_err(|e| e.to_string())?;
        if id.is_empty() || manifest.app.id != id {
            return Err("Unexpected manifest identity".into());
        }
        if manifest.uses.len() != grants.len()
            || manifest.uses.iter().any(|(alias, version)| {
                !grants.get(alias).is_some_and(|g| &g.service.id == version)
            })
        {
            return Err("Requested services do not match approved grants".into());
        }
        let entry = manifest
            .screens
            .remove(&manifest.entry_screen)
            .ok_or("Missing entry screen")?;
        let screen: Screen = serde_json::from_value(entry).map_err(|e| e.to_string())?;
        if screen.id.as_ref() != Some(&manifest.entry_screen) {
            return Err("Unexpected entry screen identity".into());
        }
        Self::from_screen(screen, grants)
    }
}
