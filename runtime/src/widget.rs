//! Widgets that show or edit local state.
use crate::{Choice, Node, Scope, Status, Value, interpolate};

const IMAGE_TYPES: [&str; 4] = ["png", "jpeg", "gif", "webp"];

// Images are embedded. A URL could send what the screen reads to another server.
fn is_image(src: &str) -> bool {
    let Some((kind, data)) = src
        .strip_prefix("data:image/")
        .and_then(|rest| rest.split_once(";base64,"))
    else {
        return false;
    };
    let digits = data
        .strip_suffix("==")
        .or_else(|| data.strip_suffix('='))
        .unwrap_or(data);
    IMAGE_TYPES.contains(&kind)
        && !digits.is_empty()
        && data.len() % 4 == 0
        && digits
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

impl Scope<'_> {
    /// The current value of a writable property or local state, and its status.
    fn editable(&self, model: &str) -> Result<(&Value, Status), String> {
        match self.bindings.get(model) {
            Some(binding) => Ok((self.lookup(model)?, binding.status(self.screen)?)),
            None => Ok((self.local_model(model)?, Status::Ready)),
        }
    }

    /// Screen state a widget can edit. Components only edit their own state through actions.
    pub(crate) fn local_model(&self, model: &str) -> Result<&Value, String> {
        if self.instance.is_some() {
            return Err("Components cannot contain editable widgets".into());
        }
        self.local(model)
    }
}

pub(crate) fn image(scope: &Scope, src: &str, alt: &str) -> Result<Node, String> {
    let src = interpolate(src, scope)?;
    Ok(Node::Image {
        src: if is_image(&src) { src } else { String::new() },
        alt: interpolate(alt, scope)?,
    })
}

pub(crate) fn switch(scope: &Scope, id: usize, model: &str, label: &str) -> Result<Node, String> {
    let (Value::Boolean(value), status) = scope.editable(model)? else {
        return Err(format!("Expected a Boolean model '{model}'"));
    };
    Ok(Node::Switch {
        id,
        model: model.into(),
        label: interpolate(label, scope)?,
        value: *value,
        status,
    })
}

pub(crate) fn select(
    scope: &Scope,
    id: usize,
    model: &str,
    label: &str,
    options: &[Choice],
) -> Result<Node, String> {
    let (current, status) = scope.editable(model)?;
    if matches!(current, Value::List(_) | Value::Object(_)) {
        return Err(format!("Expected a scalar model '{model}'"));
    }
    for (index, option) in options.iter().enumerate() {
        scope.screen.spend(64 + option.label.len())?;
        if std::mem::discriminant(&option.value) != std::mem::discriminant(current) {
            return Err(format!(
                "Option '{}' does not match '{model}'",
                option.label
            ));
        }
        if scope
            .bindings
            .get(model)
            .is_some_and(|b| !b.contains(&option.value))
        {
            return Err(format!(
                "'{model}' can't have the value of option '{}'",
                option.label
            ));
        }
        if options[..index].iter().any(|o| o.value == option.value) {
            return Err(format!("Duplicate value for option '{}'", option.label));
        }
    }
    Ok(Node::Select {
        id,
        model: model.into(),
        label: interpolate(label, scope)?,
        options: options.to_vec(),
        selected: options.iter().position(|o| &o.value == current),
        status,
    })
}
