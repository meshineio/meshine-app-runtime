//! Load a resolved manifest from an authenticated host. The host supplies
//! approved grants separately and verifies publisher and device identity.
use crate::{Grant, Runtime, Screen, access::Access, model::Binding};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Manifest {
    app: App,
    entry_screen: String,
    screens: BTreeMap<String, Value>,
    #[serde(default)]
    uses: BTreeMap<String, String>,
    /// Capabilities and versioned services the app can do without.
    optional: Option<Vec<String>>,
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
        Self::from_screen(entry_screen(id, bundle, &grants, None)?, grants)
    }

    // Poll writable properties the screen only displays, like the ones it binds.
    fn bind_reads(&mut self) {
        let screen = &mut self.screen;
        let reads = screen.reads.borrow();
        for (alias, service) in &screen.services {
            for (name, property) in service.properties.iter().filter(|(_, p)| p.editable()) {
                let model = format!("{alias}.{name}");
                if reads.contains(&model) || reads.contains(alias) {
                    screen.bindings.entry(model).or_insert_with(|| {
                        Binding::new(property.placeholder(), property.min, property.max)
                    });
                }
            }
        }
    }
}

fn entry_screen(
    id: &str,
    bundle: Value,
    grants: &BTreeMap<String, Grant>,
    // Capabilities that offer a requested service.
    offered: Option<&BTreeSet<String>>,
) -> Result<Screen, String> {
    validate(&bundle, 0, &mut 10_000)?;
    let mut manifest: Manifest = serde_json::from_value(bundle).map_err(|e| e.to_string())?;
    if id.is_empty() || manifest.app.id != id {
        return Err("Unexpected manifest identity".into());
    }
    // The app can lack an optional service, or any if an optional capability offers none of them.
    let mut missing = BTreeSet::new();
    if let Some(offered) = offered {
        let optional = manifest.optional.unwrap_or_default();
        let (services, capabilities): (Vec<_>, Vec<_>) =
            optional.iter().partition(|id| id.contains('/'));
        let any = capabilities.iter().any(|id| !offered.contains(*id));
        manifest.uses.retain(|alias, id| {
            grants.contains_key(alias) || !(any || services.contains(&&*id)) || {
                missing.insert(alias.clone());
                false
            }
        });
    }
    if manifest.uses.len() != grants.len()
        || manifest
            .uses
            .iter()
            .any(|(alias, version)| !grants.get(alias).is_some_and(|g| &g.service.id == version))
    {
        return Err("Requested services do not match approved grants".into());
    }
    let mut entry = manifest
        .screens
        .remove(&manifest.entry_screen)
        .ok_or("Missing entry screen")?;
    if !missing.is_empty() {
        leave_out(&mut entry, missing)?;
    }
    let screen: Screen = serde_json::from_value(entry).map_err(|e| e.to_string())?;
    if screen.id.as_ref() != Some(&manifest.entry_screen) {
        return Err("Unexpected entry screen identity".into());
    }
    Ok(screen)
}

/// Remove the computed values and widgets that use a missing service.
fn leave_out(screen: &mut Value, mut missing: BTreeSet<String>) -> Result<(), String> {
    if let Some(computed) = screen.get_mut("computed").and_then(Value::as_object_mut) {
        while let Some(name) = computed
            .iter()
            .find(|(_, expr)| refers(expr, &missing))
            .map(|(name, _)| name.clone())
        {
            computed.remove(&name);
            missing.insert(name);
        }
    }
    let Some(body) = screen.get_mut("body") else {
        return Ok(());
    };
    if depends(body, &missing) {
        return Err("The screen needs an unavailable service".into());
    }
    prune(body, &missing);
    Ok(())
}

fn prune(widget: &mut Value, missing: &BTreeSet<String>) {
    if let Some(children) = widget.get_mut("children").and_then(Value::as_array_mut) {
        children.retain(|child| !depends(child, missing));
        for child in children {
            prune(child, missing);
        }
    }
}

/// Whether a widget itself, apart from its children, uses a missing name.
fn depends(widget: &Value, missing: &BTreeSet<String>) -> bool {
    widget
        .as_object()
        .into_iter()
        .flatten()
        .any(|(key, value)| match key.as_str() {
            "children" => false,
            "if" | "for" | "key" | "model" => refers(value, missing),
            "bind" | "on" => value
                .as_object()
                .is_some_and(|exprs| exprs.values().any(|expr| refers(expr, missing))),
            _ => interpolates(value, missing),
        })
}

fn interpolates(value: &Value, missing: &BTreeSet<String>) -> bool {
    match value {
        Value::String(text) => text
            .split("{{")
            .skip(1)
            .any(|rest| names(rest.split("}}").next().unwrap(), missing)),
        Value::Array(items) => items.iter().any(|item| interpolates(item, missing)),
        Value::Object(fields) => fields.values().any(|field| interpolates(field, missing)),
        _ => false,
    }
}

fn refers(expr: &Value, missing: &BTreeSet<String>) -> bool {
    expr.as_str().is_some_and(|expr| names(expr, missing))
}

fn names(expr: &str, missing: &BTreeSet<String>) -> bool {
    expr.split(|c: char| !(c.is_alphanumeric() || "_-.".contains(c)))
        .any(|path| missing.contains(path.split('.').next().unwrap()))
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

/// An app opened with its providers' services.
pub(crate) struct Loaded {
    pub runtime: Runtime,
    /// Routes to poll, by model or service alias.
    pub routes: Value,
    /// Routes the screen can call, by alias and method.
    pub methods: Value,
    /// What the user must approve, such as "read and change lights".
    pub permission: Option<String>,
}

fn permission(capability: &str, reads: bool, writes: bool, acts: bool) -> Option<String> {
    Some(match (reads, writes, acts) {
        (_, true, true) => format!("read and change {capability} and run its actions"),
        (_, true, false) => format!("read and change {capability}"),
        (true, false, true) => format!("read {capability} and run its actions"),
        (true, false, false) => format!("read {capability}"),
        (false, false, true) => format!("run {capability} actions"),
        (false, false, false) => return None,
    })
}

pub(crate) fn load_properties(
    app_id: &str,
    bundle: Value,
    mut providers: BTreeMap<String, Vec<Value>>,
    access: &[Access],
) -> Result<Loaded, String> {
    let uses: BTreeMap<String, String> = serde_json::from_value(
        bundle
            .get("uses")
            .cloned()
            .ok_or("Missing service requests")?,
    )
    .map_err(|_| "Invalid service requests")?;
    // Leaving out a missing service looks for its alias in expressions.
    if uses.keys().any(|alias| {
        !alias
            .chars()
            .all(|c| c.is_alphanumeric() || "_-".contains(c))
    }) {
        return Err("Invalid service alias".into());
    }
    let requested = uses.len();
    let optional = bundle.get("optional").and_then(Value::as_array);
    let mut offered = BTreeSet::new();
    let mut catalog = BTreeMap::new();
    for (procedure, entries) in &mut providers {
        for entry in entries.drain(..) {
            // A provider describes only its own capabilities. Other entries may use
            // shapes this version can't read.
            let Some(access) = access
                .iter()
                .find(|a| &a.describe == procedure && entry["capability"] == a.capability.as_str())
            else {
                continue;
            };
            if !uses
                .values()
                .any(|id| entry["service"]["id"] == id.as_str())
            {
                continue;
            }
            let optional = access.optional
                || optional.is_some_and(|ids| ids.contains(&entry["service"]["id"]));
            let provider: Provider = match serde_json::from_value(entry) {
                Ok(provider) => provider,
                Err(_) if optional => continue,
                Err(_) => return Err("Invalid service provider".into()),
            };
            if catalog
                .insert(provider.service.id.clone(), (access, provider))
                .is_some()
            {
                return Err("Ambiguous service provider".into());
            }
        }
    }
    let mut grants = BTreeMap::new();
    let mut routes = serde_json::Map::new();
    let mut methods = serde_json::Map::new();
    for (alias, id) in uses {
        // Loading the screen decides whether the app can do without it.
        let Some((access, provider)) = catalog.remove(&id) else {
            continue;
        };
        let Provider {
            capability,
            service,
            routes: endpoints,
            snapshot: source,
            methods: actions,
        } = provider;
        offered.insert(capability.clone());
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
            if !property.editable() || name.is_empty() || name.contains('.') {
                return Err("Expected a writable property".into());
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
    let mut screen = entry_screen(app_id, bundle, &grants, Some(&offered))?;
    // An object's fields are unknown until its first snapshot.
    screen.stale_snapshots = routes
        .keys()
        .filter(|m| !m.contains('.'))
        .cloned()
        .collect();
    let complete = grants.len() == requested;
    let mut runtime = Runtime::from_screen(screen, grants)?;
    let edits: BTreeSet<_> = runtime.screen.bindings.keys().cloned().collect();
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
    if complete && !access.is_empty() && routes.is_empty() && methods.is_empty() {
        return Err("Expected a service the screen uses".into());
    }
    let parts: Vec<_> = access
        .iter()
        .filter_map(|Access { capability, .. }| {
            let owns = |target: &Value| target["capability"] == capability.as_str();
            permission(
                capability,
                routes.values().any(owns),
                routes.iter().any(|(m, t)| owns(t) && edits.contains(m)),
                methods.values().any(owns),
            )
        })
        .collect();
    let permission = match parts.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        [rest @ .., last] => Some(format!("{}, and {last}", rest.join(", "))),
    };
    Ok(Loaded {
        runtime,
        routes: Value::Object(routes),
        methods: Value::Object(methods),
        permission,
    })
}
