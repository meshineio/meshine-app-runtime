use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Component {
    #[serde(default)]
    props: BTreeMap<String, service::Type>,
    #[serde(default)]
    state: State,
    body: Widget,
}

#[derive(Default)]
pub(super) struct Instances {
    states: BTreeMap<String, State>,
}

pub(super) struct Instance<'a> {
    pub id: &'a str,
    pub handlers: BTreeMap<String, Arc<Action>>,
}

impl Instances {
    pub fn initialize(
        &mut self,
        widget: &Widget,
        components: &BTreeMap<String, Component>,
        repeated: bool,
    ) -> Result<(), String> {
        let repeated = repeated || widget.repeat.is_some();
        match &widget.kind {
            Kind::Column { children }
            | Kind::Row { children }
            | Kind::Card { children }
            | Kind::Grid { children, .. } => {
                for child in children {
                    self.initialize(child, components, repeated)?;
                }
            }
            Kind::Component { id, name, .. } => {
                if self.states.len() >= 64 {
                    return Err("Component instance limit exceeded".into());
                }
                if repeated {
                    return Err("Repeated components are unsupported".into());
                }
                let definition = components
                    .get(name)
                    .ok_or_else(|| format!("Unknown component '{name}'"))?;
                if id.trim().is_empty()
                    || self
                        .states
                        .insert(id.clone(), definition.state.clone())
                        .is_some()
                {
                    return Err(format!("Empty or duplicate component ID '{id}'"));
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Scope<'_> {
    pub fn component(
        &self,
        id: &str,
        name: &str,
        bind: &BTreeMap<String, String>,
        on: &BTreeMap<String, String>,
        clicks: &mut Clicks,
    ) -> Result<Node, String> {
        if self.instance.is_some() {
            return Err("Nested components are unsupported".into());
        }
        let definition = &self.screen.components[name];
        let state = &self.screen.instances.states[id];
        if bind.len() != definition.props.len() {
            return Err(format!("Wrong number of inputs for '{name}'"));
        }
        let mut props = State::new();
        for (key, kind) in &definition.props {
            if state.contains_key(key) {
                return Err(format!("Input '{key}' conflicts with local state"));
            }
            let expr = bind
                .get(key)
                .ok_or_else(|| format!("Missing input '{key}'"))?;
            // A hidden component can depend on fields that arrive in a later snapshot.
            // Validate its body with typed inputs until the component becomes visible.
            let value = if self.deferred_path(expr) {
                match kind {
                    service::Type::Integer => Value::Integer(0),
                    service::Type::Boolean => Value::Boolean(false),
                    service::Type::String => Value::String(String::new()),
                    _ => return Err(format!("{name}.{key}: expected a scalar input")),
                }
            } else {
                evaluate(self, expr)?
            };
            kind.check(&value)
                .map_err(|e| format!("{name}.{key}: {e}"))?;
            props.insert(key.clone(), value);
        }
        let handlers = on
            .iter()
            .map(|(event, action)| Ok((event.clone(), self.action(action.trim())?)))
            .collect::<Result<_, String>>()?;
        let instance = Instance { id, handlers };
        let empty = BTreeMap::new();
        let child = Scope {
            screen: self.screen,
            state,
            computed: &props,
            instance: Some(&instance),
            requests: &empty,
            bindings: &BTreeMap::new(),
            services: &BTreeMap::new(),
            template_names: self.template_names.clone(),
            locals: Vec::new(),
            prefix: format!("@component{}:{id}", id.len()),
        };
        let mut nodes = Vec::new();
        definition
            .body
            .expand(&child, clicks, &mut BTreeSet::new(), &mut nodes)?;
        Ok(Node::Component {
            id: id.into(),
            child: Box::new(Node::Column(nodes)),
        })
    }
}

impl Runtime {
    pub(super) fn increment_instance(
        &mut self,
        id: &str,
        target: &str,
        amount: i64,
    ) -> Result<Node, String> {
        let state = self
            .screen
            .instances
            .states
            .get_mut(id)
            .ok_or("Unknown instance")?;
        let Some(Value::Integer(n)) = state.get_mut(target) else {
            return Err("Expected integer state".into());
        };
        let old = *n;
        *n = n.checked_add(amount).ok_or("Integer overflow")?;
        match self.screen.resolve() {
            Ok((node, clicks)) => {
                self.commit(clicks);
                Ok(node)
            }
            Err(error) => {
                self.screen
                    .instances
                    .states
                    .get_mut(id)
                    .unwrap()
                    .insert(target.into(), Value::Integer(old));
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_emitters_share_the_parent_action() {
        let app = Runtime::load(
            "
state: { count: 0 }
components:
  Picker:
    state: { rows: [1, 2] }
    body:
      type: button
      for: row in rows
      key: row
      id: pick
      text: Pick
      on: { click: emit(pick) }
body:
  type: component
  name: Picker
  id: picker
  on: { pick: count += 1 }
",
        )
        .unwrap();
        let actions: Vec<_> = app.clicks.values().map(|(_, action)| action).collect();
        assert_eq!(actions.len(), 2);
        assert!(Arc::ptr_eq(actions[0], actions[1]));
    }
}
