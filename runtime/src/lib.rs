//! Synchronous runtime prototype for trusted local screens.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

type State = BTreeMap<String, Value>;

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Integer(i64),
    Boolean(bool),
    String(String),
    List(Vec<Value>),
    Object(BTreeMap<String, Value>),
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ButtonBindings {
    disabled: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressBindings {
    value: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Screen {
    #[serde(default)]
    state: State,
    body: Widget,
}

#[derive(Deserialize)]
struct Widget {
    #[serde(rename = "if")]
    condition: Option<String>,
    #[serde(rename = "for")]
    repeat: Option<String>,
    key: Option<String>,
    #[serde(flatten)]
    kind: Kind,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Kind {
    Column {
        children: Vec<Widget>,
    },
    Text {
        text: String,
    },
    Button {
        id: String,
        text: String,
        #[serde(default)]
        bind: ButtonBindings,
        on: Events,
    },
    Progress {
        bind: ProgressBindings,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Events {
    click: String,
}

#[derive(Debug, PartialEq)]
pub enum Node {
    Column(Vec<Node>),
    Keyed {
        key: String,
        child: Box<Node>,
    },
    Text(String),
    Button {
        id: String,
        text: String,
        disabled: bool,
    },
    Progress {
        value: i64,
    },
}

struct Increment {
    target: String,
    amount: i64,
    disabled: bool,
}

type Clicks = BTreeMap<String, Increment>;

pub struct Runtime {
    screen: Screen,
    clicks: Clicks,
}

#[derive(Clone)]
struct Scope<'a> {
    state: &'a State,
    locals: Vec<(&'a str, &'a Value)>,
    prefix: String,
}

impl Scope<'_> {
    fn lookup(&self, path: &str) -> Result<&Value, String> {
        let mut parts = path.trim().split('.');
        let name = parts.next().unwrap();
        let mut value = self
            .locals
            .iter()
            .rev()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| *v)
            .or_else(|| self.state.get(name));
        for field in parts {
            value = match value {
                Some(Value::Object(fields)) => fields.get(field),
                _ => None,
            };
        }
        value.ok_or_else(|| format!("Unknown expression '{path}'"))
    }
}

fn scalar(scope: &Scope, expr: &str) -> Result<Value, String> {
    let expr = expr.trim();
    if let Ok(n) = expr.parse() {
        return Ok(Value::Integer(n));
    }
    if let Ok(b) = expr.parse() {
        return Ok(Value::Boolean(b));
    }
    match scope.lookup(expr)? {
        Value::List(_) | Value::Object(_) => Err(format!("Expected a scalar for '{expr}'")),
        value => Ok(value.clone()),
    }
}

fn integer(state: &Scope, expr: &str) -> Result<i64, String> {
    match scalar(state, expr)? {
        Value::Integer(n) => Ok(n),
        _ => Err(format!("Expected an integer for '{expr}'")),
    }
}

fn evaluate(state: &Scope, expr: &str) -> Result<Value, String> {
    if let Some((left, right)) = expr.split_once(">=") {
        return Ok(Value::Boolean(
            integer(state, left)? >= integer(state, right)?,
        ));
    }
    scalar(state, expr)
}

fn boolean(state: &Scope, expr: &str) -> Result<bool, String> {
    match evaluate(state, expr)? {
        Value::Boolean(b) => Ok(b),
        _ => Err(format!("Expected a Boolean for '{expr}'")),
    }
}

fn interpolate(mut input: &str, state: &Scope) -> Result<String, String> {
    let mut output = String::new();
    while let Some((prefix, rest)) = input.split_once("{{") {
        output.push_str(prefix);
        let (expr, tail) = rest.split_once("}}").ok_or("Unclosed interpolation")?;
        match evaluate(state, expr)? {
            Value::String(s) => output.push_str(&s),
            Value::List(_) | Value::Object(_) => return Err("Expected scalar text".into()),
            Value::Integer(n) => output.push_str(&n.to_string()),
            Value::Boolean(b) => output.push_str(if b { "true" } else { "false" }),
        }
        input = tail;
    }
    output.push_str(input);
    Ok(output)
}

impl Widget {
    fn expand(
        &self,
        scope: &Scope,
        clicks: &mut Clicks,
        keys: &mut BTreeSet<String>,
        nodes: &mut Vec<Node>,
    ) -> Result<(), String> {
        match (&self.repeat, &self.key) {
            (None, None) => {
                if self.visible(scope)? {
                    nodes.push(self.kind.render(scope, clicks)?);
                }
            }
            (Some(repeat), Some(key)) => {
                let parts: Vec<_> = repeat.split_whitespace().collect();
                let [name, "in", source] = parts.as_slice() else {
                    return Err(format!("Expected 'item in list', got '{repeat}'"));
                };
                if name.contains('.')
                    || name.parse::<i64>().is_ok()
                    || name.parse::<bool>().is_ok()
                    || scope.lookup(name).is_ok()
                {
                    return Err(format!("Invalid or shadowed loop name '{name}'"));
                }
                if key.trim().split('.').next() != Some(*name) {
                    return Err(format!("Expected a key from '{name}', got '{key}'"));
                }
                let Value::List(items) = scope.lookup(source)? else {
                    return Err(format!("Expected a list for '{source}'"));
                };
                for item in items {
                    let mut row = scope.clone();
                    row.locals.push((name, item));
                    let key = match row.lookup(key)? {
                        Value::String(s) if !s.trim().is_empty() => s.clone(),
                        Value::Integer(n) => n.to_string(),
                        _ => return Err("Expected a nonempty string or integer key".into()),
                    };
                    if !keys.insert(key.clone()) {
                        return Err(format!("Duplicate sibling key '{key}'"));
                    }
                    if self.visible(&row)? {
                        // Length prefixes keep nested keys unambiguous even with punctuation.
                        row.prefix.push_str(&format!("@{}:{key}", key.len()));
                        nodes.push(Node::Keyed {
                            key,
                            child: Box::new(self.kind.render(&row, clicks)?),
                        });
                    }
                }
            }
            _ => return Err("Use 'for' and 'key' together".into()),
        }
        Ok(())
    }

    fn visible(&self, scope: &Scope) -> Result<bool, String> {
        self.condition
            .as_deref()
            .map_or(Ok(true), |expr| boolean(scope, expr))
    }
}

impl Kind {
    fn render(&self, scope: &Scope, clicks: &mut Clicks) -> Result<Node, String> {
        Ok(match self {
            Self::Column { children } => {
                let mut nodes = Vec::new();
                let mut keys = BTreeSet::new();
                for child in children {
                    child.expand(scope, clicks, &mut keys, &mut nodes)?;
                }
                Node::Column(nodes)
            }
            Self::Text { text } => Node::Text(interpolate(text, scope)?),
            Self::Progress { bind } => Node::Progress {
                value: integer(scope, &bind.value)?,
            },
            Self::Button { id, text, bind, on } => {
                if id.trim().is_empty() || id.starts_with('@') {
                    return Err(format!("Invalid button ID '{id}'"));
                }
                let id = format!("{}{id}", scope.prefix);
                let disabled = bind
                    .disabled
                    .as_deref()
                    .map_or(Ok(false), |expr| boolean(scope, expr))?;
                let (target, amount) = on
                    .click
                    .split_once("+=")
                    .ok_or_else(|| format!("Expected += for button '{id}'"))?;
                let target = target.trim();
                if !matches!(scope.state.get(target), Some(Value::Integer(_))) {
                    return Err(format!("Expected integer state '{target}'"));
                }
                let action = Increment {
                    target: target.into(),
                    amount: integer(scope, amount)?,
                    disabled,
                };
                if clicks.insert(id.clone(), action).is_some() {
                    return Err(format!("Duplicate button ID '{id}'"));
                }
                Node::Button {
                    id,
                    text: interpolate(text, scope)?,
                    disabled,
                }
            }
        })
    }
}

impl Screen {
    fn resolve(&self) -> Result<(Node, Clicks), String> {
        let scope = Scope {
            state: &self.state,
            locals: Vec::new(),
            prefix: String::new(),
        };
        let mut clicks = Clicks::new();
        let mut nodes = Vec::new();
        self.body
            .expand(&scope, &mut clicks, &mut BTreeSet::new(), &mut nodes)?;
        let tree = if self.body.repeat.is_some() || self.body.condition.is_some() {
            Node::Column(nodes)
        } else {
            nodes.pop().unwrap()
        };
        Ok((tree, clicks))
    }
}

impl Runtime {
    pub fn load(yaml: &str) -> Result<Self, String> {
        let screen: Screen = serde_yaml_ng::from_str(yaml).map_err(|e| e.to_string())?;
        let (_, clicks) = screen.resolve()?;
        Ok(Self { screen, clicks })
    }

    pub fn render(&self) -> Result<Node, String> {
        self.screen.resolve().map(|(node, _)| node)
    }

    /// Replace one state value and commit only if the screen still renders.
    pub fn update(&mut self, name: &str, value: Value) -> Result<Node, String> {
        let slot = self
            .screen
            .state
            .get_mut(name)
            .ok_or_else(|| format!("Unknown state '{name}'"))?;
        if std::mem::discriminant(slot) != std::mem::discriminant(&value) {
            return Err(format!("Type mismatch for '{name}'"));
        }
        let previous = std::mem::replace(slot, value);
        match self.screen.resolve() {
            Ok((node, clicks)) => {
                self.clicks = clicks;
                Ok(node)
            }
            Err(error) => {
                self.screen.state.insert(name.into(), previous);
                Err(error)
            }
        }
    }

    pub fn dispatch(&mut self, id: &str, event: &str) -> Result<Node, String> {
        if event != "click" {
            return Err(format!("Unsupported event '{event}'"));
        }
        let action = self
            .clicks
            .get(id)
            .ok_or_else(|| format!("Unknown button '{id}'"))?;
        if action.disabled {
            return Err(format!("Button '{id}' is disabled"));
        }
        let Some(Value::Integer(current)) = self.screen.state.get(&action.target) else {
            return Err(format!("Expected integer state '{}'", action.target));
        };
        let next = current
            .checked_add(action.amount)
            .ok_or("Integer overflow")?;
        self.update(&action.target.clone(), Value::Integer(next))
    }
}
