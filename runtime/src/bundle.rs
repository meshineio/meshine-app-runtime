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

/// A host-approved description received separately from the untrusted bundle.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Provider {
    capability: String,
    service: crate::Service,
    routes: BTreeMap<String, String>,
}

pub(crate) fn load_properties(
    app_id: &str,
    bundle: Value,
    providers: Vec<Value>,
    access: &crate::access::Access,
) -> Result<(Runtime, Value), String> {
    let uses: BTreeMap<String, String> = serde_json::from_value(
        bundle
            .get("uses")
            .cloned()
            .ok_or("Missing service requests")?,
    )
    .map_err(|_| "Invalid service requests")?;
    let mut catalog = BTreeMap::new();
    // Other entries may use shapes this version can't read.
    for provider in providers {
        if provider["capability"] != access.capability.as_str() {
            continue;
        }
        let provider: Provider =
            serde_json::from_value(provider).map_err(|_| "Invalid service provider")?;
        if catalog
            .insert(provider.service.id.clone(), provider)
            .is_some()
        {
            return Err("Ambiguous service provider".into());
        }
    }
    let mut grants = BTreeMap::new();
    let mut routes = serde_json::Map::new();
    for (alias, id) in uses {
        let Provider {
            capability,
            service,
            routes: endpoints,
        } = catalog.remove(&id).ok_or("Missing approved provider")?;
        if alias.len() > 256
            || capability.len() > 256
            || service.properties.is_empty()
            || routes.len() + service.properties.len() > 256
            || !service.methods.is_empty()
            || !service.events.is_empty()
            || endpoints.len() != service.properties.len()
        {
            return Err("Expected a property provider".into());
        }
        let mut snapshot = BTreeMap::new();
        for (name, property) in &service.properties {
            let route = endpoints
                .get(name)
                .filter(|route| access.permits(route))
                .ok_or("Missing property route in the provider's namespace")?;
            if !matches!(property.kind, crate::service::Type::Integer)
                || !property.writable
                || name.is_empty()
                || name.contains('.')
            {
                return Err("Expected a writable integer property".into());
            }
            // Models remain stale until the first revisioned observation.
            snapshot.insert(
                name.clone(),
                crate::Value::Integer(
                    property
                        .min
                        .unwrap_or_else(|| property.max.unwrap_or(0).min(0)),
                ),
            );
            routes.insert(
                format!("{alias}.{name}"),
                serde_json::json!({"capability":capability,"route":route}),
            );
        }
        grants.insert(alias, Grant { service, snapshot });
    }
    let runtime = Runtime::load_bundle(app_id, bundle, grants)?;
    routes.retain(|model, _| runtime.screen.bindings.contains_key(model));
    if routes.len() != runtime.screen.bindings.len() || routes.is_empty() {
        return Err("Expected bound property controls".into());
    }
    Ok((runtime, Value::Object(routes)))
}
