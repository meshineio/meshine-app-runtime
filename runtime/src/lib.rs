//! Synchronous counter prototype for trusted local screens.
use serde::Deserialize;
use std::collections::BTreeMap;

type State = BTreeMap<String, i64>;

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
        on: Events,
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
    Button { id: String, text: String },
}

struct Increment {
    target: String,
    amount: String,
}

pub struct Runtime {
    screen: Screen,
    clicks: BTreeMap<String, Increment>,
}

fn value(state: &State, expr: &str) -> Result<i64, String> {
    state
        .get(expr)
        .copied()
        .or_else(|| expr.parse().ok())
        .ok_or_else(|| format!("Unknown integer expression '{expr}'"))
}

fn interpolate(mut input: &str, state: &State) -> Result<String, String> {
    let mut output = String::new();
    while let Some((prefix, rest)) = input.split_once("{{") {
        output.push_str(prefix);
        let (expr, tail) = rest.split_once("}}").ok_or("Unclosed interpolation")?;
        output.push_str(&value(state, expr.trim())?.to_string());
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
            Self::Button { id, text, .. } => Node::Button {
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
            Self::Text { .. } => (),
            Self::Button { id, on, .. } => {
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
                value(state, amount)?;
                clicks.insert(
                    id.clone(),
                    Increment {
                        target: target.into(),
                        amount: amount.into(),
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
        let amount = value(state, &action.amount)?;
        let current = state.get_mut(&action.target).ok_or("Missing state")?;
        *current = current.checked_add(amount).ok_or("Integer overflow")?;
        self.render()
    }
}
