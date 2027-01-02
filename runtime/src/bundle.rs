//! Load a resolved manifest from an authenticated host. The host supplies
//! approved grants separately and verifies publisher and device identity.
use crate::{Grant, Runtime, Screen, model::Binding};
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
        Self::from_screen(entry_screen(id, bundle, &grants)?, grants)
    }

    // Poll writable properties the screen only displays, like the ones it binds.
    fn bind_reads(&mut self) {
        let screen = &mut self.screen;
        let reads = screen.reads.borrow();
        for (alias, service) in &screen.services {
            for (name, property) in service.properties.iter().filter(|(_, p)| p.writable) {
                let model = format!("{alias}.{name}");
                if (reads.contains(&model) || reads.contains(alias))
                    && let crate::Value::Integer(value) = property.placeholder()
                {
                    screen
                        .bindings
                        .entry(model)
                        .or_insert_with(|| Binding::new(value, property.min, property.max));
                }
            }
        }
    }
}

fn entry_screen(
    id: &str,
    bundle: Value,
    grants: &BTreeMap<String, Grant>,
) -> Result<Screen, String> {
    validate(&bundle, 0, &mut 10_000)?;
    let mut manifest: Manifest = serde_json::from_value(bundle).map_err(|e| e.to_string())?;
    if id.is_empty() || manifest.app.id != id {
        return Err("Unexpected manifest identity".into());
    }
    if manifest.uses.len() != grants.len()
        || manifest
            .uses
            .iter()
            .any(|(alias, version)| !grants.get(alias).is_some_and(|g| &g.service.id == version))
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
    Ok(screen)
}

/// A host-approved description received separately from the untrusted bundle.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Provider {
    capability: String,
    service: crate::Service,
    /// Writable properties each have their own revisioned route.
    #[serde(default)]
    routes: BTreeMap<String, String>,
    /// A read-only service returns all its properties from this route.
    snapshot: Option<String>,
    /// Each method has its own route.
    #[serde(default)]
    methods: BTreeMap<String, String>,
}

/// An app opened with its provider's services.
pub(crate) struct Loaded {
    pub runtime: Runtime,
    /// Routes to poll, by model or service alias.
    pub routes: Value,
    /// Routes the screen can call, by alias and method.
    pub methods: Value,
    /// What the user must approve, such as "read and change lights".
    pub permission: Option<String>,
}

fn permission(capability: &str, reads: bool, writes: bool, acts: bool) -> String {
    match (reads, writes, acts) {
        (_, true, true) => format!("read and change {capability} and run its actions"),
        (_, true, false) => format!("read and change {capability}"),
        (true, false, true) => format!("read {capability} and run its actions"),
        (true, false, false) => format!("read {capability}"),
        (false, false, _) => format!("run {capability} actions"),
    }
}

pub(crate) fn load_properties(
    app_id: &str,
    bundle: Value,
    providers: Vec<Value>,
    access: Option<&crate::access::Access>,
) -> Result<Loaded, String> {
    let uses: BTreeMap<String, String> = serde_json::from_value(
        bundle
            .get("uses")
            .cloned()
            .ok_or("Missing service requests")?,
    )
    .map_err(|_| "Invalid service requests")?;
    let Some(access) = access else {
        if !uses.is_empty() {
            return Err("Expected a required capability for the services".into());
        }
        let runtime = Runtime::load_bundle(app_id, bundle, BTreeMap::new())?;
        return Ok(Loaded {
            runtime,
            routes: serde_json::json!({}),
            methods: serde_json::json!({}),
            permission: None,
        });
    };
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
    let mut methods = serde_json::Map::new();
    for (alias, id) in uses {
        let Provider {
            capability,
            service,
            routes: endpoints,
            snapshot: source,
            methods: actions,
        } = catalog.remove(&id).ok_or("Missing approved provider")?;
        if alias.len() > 256
            || capability.len() > 256
            || (service.properties.is_empty() && service.methods.is_empty())
            || routes.len() + service.properties.len() > 256
            || methods.len() + service.methods.len() > 256
            || !service.events.is_empty()
        {
            return Err("Expected a provider of properties or methods".into());
        }
        if actions.len() != service.methods.len() {
            return Err("Expected a route for each method".into());
        }
        for name in service.methods.keys() {
            let route = actions
                .get(name)
                .filter(|route| access.permits(route, ".method") && !name.contains('.'))
                .ok_or("Missing method route in the provider's namespace")?;
            methods.insert(
                format!("{alias}.{name}"),
                serde_json::json!({"capability":capability,"route":route}),
            );
        }
        if let Some(route) = source {
            if !access.permits(&route, ".snapshot")
                || !endpoints.is_empty()
                || service.properties.is_empty()
                || service.properties.values().any(|p| p.writable)
            {
                return Err("Expected a read-only service in the provider's namespace".into());
            }
            let snapshot = service
                .properties
                .iter()
                .map(|(name, property)| (name.clone(), property.placeholder()))
                .collect();
            routes.insert(
                alias.clone(),
                serde_json::json!({"capability":capability,"route":route}),
            );
            grants.insert(alias, Grant { service, snapshot });
            continue;
        }
        if endpoints.len() != service.properties.len() {
            return Err("Expected a route for each property".into());
        }
        let mut snapshot = BTreeMap::new();
        for (name, property) in &service.properties {
            let route = endpoints
                .get(name)
                .filter(|route| access.permits(route, ".property"))
                .ok_or("Missing property route in the provider's namespace")?;
            if !matches!(property.kind, crate::service::Type::Integer)
                || !property.writable
                || name.is_empty()
                || name.contains('.')
            {
                return Err("Expected a writable integer property".into());
            }
            // Models remain stale until the first revisioned observation.
            snapshot.insert(name.clone(), property.placeholder());
            routes.insert(
                format!("{alias}.{name}"),
                serde_json::json!({"capability":capability,"route":route}),
            );
        }
        grants.insert(alias, Grant { service, snapshot });
    }
    let mut screen = entry_screen(app_id, bundle, &grants)?;
    // An object's fields are unknown until its first snapshot.
    screen.stale_snapshots = routes
        .keys()
        .filter(|m| !m.contains('.'))
        .cloned()
        .collect();
    let mut runtime = Runtime::from_screen(screen, grants)?;
    let writable = !runtime.screen.bindings.is_empty();
    runtime.bind_reads();
    // Aliases have no dot, unlike the models of writable properties.
    routes.retain(|model, _| {
        if model.contains('.') {
            return runtime.screen.bindings.contains_key(model);
        }
        let prefix = format!("{model}.");
        let reads = runtime.screen.reads.borrow();
        let read = reads
            .iter()
            .any(|path| path == model || path.starts_with(&prefix));
        drop(reads);
        if !read {
            runtime.screen.stale_snapshots.remove(model);
        }
        read
    });
    // Only offer what the screen can call.
    methods.retain(|path, _| runtime.screen.actions.borrow().contains(path));
    if routes.is_empty() && methods.is_empty() {
        return Err("Expected a service the screen uses".into());
    }
    let permission = permission(
        &access.capability,
        !routes.is_empty(),
        writable,
        !methods.is_empty(),
    );
    Ok(Loaded {
        runtime,
        routes: Value::Object(routes),
        methods: Value::Object(methods),
        permission: Some(permission),
    })
}
