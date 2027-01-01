//! Synchronous runtime prototype for trusted local screens.
use serde::Deserialize;
use std::collections::BTreeMap;

type State = BTreeMap<String, Value>;

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum Value {
    Integer(i64),
    Boolean(bool),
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
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Widget {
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
    amount: String,
    disabled: Option<String>,
}

pub struct Runtime {
    screen: Screen,
    clicks: BTreeMap<String, Increment>,
}

fn scalar(state: &State, expr: &str) -> Result<Value, String> {
    let expr = expr.trim();
    state
        .get(expr)
        .copied()
        .or_else(|| expr.parse().ok().map(Value::Integer))
        .or_else(|| expr.parse().ok().map(Value::Boolean))
        .ok_or_else(|| format!("Unknown expression '{expr}'"))
}

fn integer(state: &State, expr: &str) -> Result<i64, String> {
    match scalar(state, expr)? {
        Value::Integer(n) => Ok(n),
        _ => Err(format!("Expected an integer for '{expr}'")),
    }
}

fn evaluate(state: &State, expr: &str) -> Result<Value, String> {
    if let Some((left, right)) = expr.split_once(">=") {
        return Ok(Value::Boolean(
            integer(state, left)? >= integer(state, right)?,
        ));
    }
    scalar(state, expr)
}

fn disabled(state: &State, binding: Option<&str>) -> Result<bool, String> {
    let Some(expr) = binding else {
        return Ok(false);
    };
    match evaluate(state, expr)? {
        Value::Boolean(b) => Ok(b),
        _ => Err(format!("Expected a Boolean for disabled, got '{expr}'")),
    }
}

fn interpolate(mut input: &str, state: &State) -> Result<String, String> {
    let mut output = String::new();
    while let Some((prefix, rest)) = input.split_once("{{") {
        output.push_str(prefix);
        let (expr, tail) = rest.split_once("}}").ok_or("Unclosed interpolation")?;
        match evaluate(state, expr)? {
            Value::Integer(n) => output.push_str(&n.to_string()),
            Value::Boolean(b) => output.push_str(if b { "true" } else { "false" }),
        }
        input = tail;
    }
    output.push_str(input);
    Ok(output)
}

impl Widget {
    fn render(&self, state: &State) -> Result<Node, String> {
        Ok(match self {
            Self::Column { children } => Node::Column(
                children
                    .iter()
                    .map(|c| c.render(state))
                    .collect::<Result<_, _>>()?,
            ),
            Self::Text { text } => Node::Text(interpolate(text, state)?),
            Self::Progress { bind } => Node::Progress {
                value: integer(state, &bind.value)?,
            },
            Self::Button { id, text, bind, .. } => Node::Button {
                disabled: disabled(state, bind.disabled.as_deref())?,
                id: id.clone(),
                text: interpolate(text, state)?,
            },
        })
    }

    fn register(
        &self,
        state: &State,
        clicks: &mut BTreeMap<String, Increment>,
    ) -> Result<(), String> {
        match self {
            Self::Column { children } => {
                for child in children {
                    child.register(state, clicks)?;
                }
            }
            Self::Text { .. } | Self::Progress { .. } => (),
            Self::Button { id, on, bind, .. } => {
                if id.trim().is_empty() || clicks.contains_key(id) {
                    return Err(format!("Empty or duplicate button ID '{id}'"));
                }
                let (target, amount) = on
                    .click
                    .split_once("+=")
                    .ok_or_else(|| format!("Expected += for button '{id}'"))?;
                let (target, amount) = (target.trim(), amount.trim());
                if !state.contains_key(target) {
                    return Err(format!("Unknown state '{target}'"));
                }
                integer(state, target)?;
                integer(state, amount)?;
                clicks.insert(
                    id.clone(),
                    Increment {
                        target: target.into(),
                        amount: amount.into(),
                        disabled: bind.disabled.clone(),
                    },
                );
            }
        }
        Ok(())
    }
}

impl Runtime {
    pub fn load(yaml: &str) -> Result<Self, String> {
        let screen: Screen = serde_yaml_ng::from_str(yaml).map_err(|e| e.to_string())?;
        let mut clicks = BTreeMap::new();
        screen.body.register(&screen.state, &mut clicks)?;
        screen.body.render(&screen.state)?;
        Ok(Self { screen, clicks })
    }

    pub fn render(&self) -> Result<Node, String> {
        self.screen.body.render(&self.screen.state)
    }

    pub fn dispatch(&mut self, id: &str, event: &str) -> Result<Node, String> {
        if event != "click" {
            return Err(format!("Unsupported event '{event}'"));
        }
        let action = self
            .clicks
            .get(id)
            .ok_or_else(|| format!("Unknown button '{id}'"))?;
        let state = &mut self.screen.state;
        if disabled(state, action.disabled.as_deref())? {
            return Err(format!("Button '{id}' is disabled"));
        }
        let amount = integer(state, &action.amount)?;
        let Some(Value::Integer(current)) = state.get_mut(&action.target) else {
            return Err(format!("Expected integer state '{}'", action.target));
        };
        *current = current.checked_add(amount).ok_or("Integer overflow")?;
        self.render()
    }
}
