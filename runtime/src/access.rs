//! Resolve the capabilities a property app may use. The list comes from the
//! authenticated device, so only the names are the app's choice.
use serde::Serialize;
use serde_json::Value;

const KEY_EXCHANGE: &str = ".key.exchange";

#[derive(Clone, PartialEq, Serialize)]
pub(crate) struct Access {
    pub capability: String,
    pub key_exchange: String,
    /// The provider's catalog procedure, next to its key exchange.
    pub describe: String,
    /// The app also works without it.
    pub optional: bool,
}

impl Access {
    /// Every capability the app requires and the optional ones that are available.
    pub fn resolve(
        app_id: &str,
        capabilities: &Value,
        optional: &[String],
    ) -> Result<Vec<Self>, String> {
        let enabled = |id: &str, manifest: bool| {
            let mut matches = capabilities.as_array().into_iter().flatten().filter(|c| {
                c["id"] == id && c["enabled"] == true && (c["manifest"] == true) == manifest
            });
            matches.next().filter(|_| matches.next().is_none())
        };
        let app = enabled(app_id, true).ok_or("The app is unavailable")?;
        let required = match &app["requires"] {
            Value::Null => Vec::new(),
            requires => serde_json::from_value::<Vec<String>>(requires.clone())
                .map_err(|_| "Invalid required capabilities")?,
        };
        if required.len() + optional.len() > 16 {
            return Err("Capability limit exceeded".into());
        }
        let mut access: Vec<Self> = Vec::new();
        // Optional services are resolved when the app loads.
        let optional: Vec<_> = optional.iter().filter(|id| !id.contains('/')).collect();
        for (i, id) in required.iter().chain(optional).enumerate() {
            if access.iter().any(|a| &a.capability == id) {
                continue;
            }
            let optional = i >= required.len();
            let found = enabled(id, false)
                .ok_or_else(|| "The capability is unavailable".to_string())
                .and_then(|provider| Self::new(id, provider, optional));
            match found {
                Ok(found) => access.push(found),
                Err(_) if optional => {}
                Err(error) => return Err(error),
            }
        }
        Ok(access)
    }

    fn new(capability: &str, provider: &Value, optional: bool) -> Result<Self, String> {
        // Use the provider's key exchange because the manifest controls its own.
        let key_exchange = provider["key_exchange"].as_str().unwrap_or_default();
        let namespace = key_exchange
            .strip_suffix(KEY_EXCHANGE)
            .filter(|s| !s.is_empty())
            .ok_or("The provider has no key exchange")?;
        Ok(Self {
            capability: capability.into(),
            key_exchange: key_exchange.into(),
            describe: format!("{namespace}.runtime.describe"),
            optional,
        })
    }

    /// A provider can only route to procedures of this kind in its own namespace.
    pub fn permits(&self, route: &str, kind: &str) -> bool {
        self.key_exchange
            .strip_suffix(KEY_EXCHANGE)
            .and_then(|namespace| route.strip_prefix(namespace))
            .is_some_and(|rest| rest.starts_with('.') && rest.ends_with(kind))
    }
}
