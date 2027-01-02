//! Resolve the one provider a property app may use. The capability list comes
//! from the authenticated device, so only the requested capability is the app's choice.
use serde::Serialize;
use serde_json::Value;

const KEY_EXCHANGE: &str = ".key.exchange";

#[derive(Clone, PartialEq, Serialize)]
pub(crate) struct Access {
    pub capability: String,
    pub key_exchange: String,
    /// The provider's catalog procedure, next to its key exchange.
    pub describe: String,
}

impl Access {
    /// An app that requires nothing gets no access.
    pub fn resolve(app_id: &str, capabilities: &Value) -> Result<Option<Self>, String> {
        let enabled = |id: &str, manifest: bool| {
            let mut matches = capabilities.as_array().into_iter().flatten().filter(|c| {
                c["id"] == id && c["enabled"] == true && (c["manifest"] == true) == manifest
            });
            matches.next().filter(|_| matches.next().is_none())
        };
        let app = enabled(app_id, true).ok_or("The app is unavailable")?;
        let capability = match app["requires"].as_array().map(Vec::as_slice) {
            None | Some([]) => return Ok(None),
            Some([Value::String(id)]) => id,
            _ => return Err("Expected at most one required capability".into()),
        };
        let provider = enabled(capability, false).ok_or("The capability is unavailable")?;
        // Use the provider's key exchange because the manifest controls its own.
        let key_exchange = provider["key_exchange"].as_str().unwrap_or_default();
        let namespace = key_exchange
            .strip_suffix(KEY_EXCHANGE)
            .filter(|s| !s.is_empty())
            .ok_or("The provider has no key exchange")?;
        Ok(Some(Self {
            capability: capability.clone(),
            key_exchange: key_exchange.into(),
            describe: format!("{namespace}.runtime.describe"),
        }))
    }

    /// A provider can only route to procedures of this kind in its own namespace.
    pub fn permits(&self, route: &str, kind: &str) -> bool {
        self.key_exchange
            .strip_suffix(KEY_EXCHANGE)
            .and_then(|namespace| route.strip_prefix(namespace))
            .is_some_and(|rest| rest.starts_with('.') && rest.ends_with(kind))
    }
}
