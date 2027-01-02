//! Synchronous screen runtime for local YAML and host-approved manifests.
mod access;
pub mod bridge;
mod bundle;
mod component;
mod model;
mod property;
pub mod service;
mod widget;
use model::Binding;
pub use model::{Status, Write};
use serde::Deserialize;
use service::{Call, Grant, Service};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

type State = BTreeMap<String, Value>;

#[derive(Clone, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(untagged)]
pub enum Value {
    Integer(i64),
    Boolean(bool),
    String(String),
    List(Vec<Value>),
    Object(BTreeMap<String, Value>),
}

impl From<i64> for Value {
    fn from(n: i64) -> Self {
        Self::Integer(n)
    }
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
    id: Option<String>,
    title: Option<String>,
    #[serde(default)]
    state: State,
    #[serde(default)]
    computed: BTreeMap<String, String>,
    #[serde(skip)]
    computed_order: Vec<String>,
    #[serde(skip)]
    services: BTreeMap<String, Service>,
    #[serde(skip)]
    bindings: BTreeMap<String, Binding>,
    #[serde(skip)]
    requests: BTreeMap<String, Request>,
    #[serde(default)]
    components: BTreeMap<String, component::Component>,
    #[serde(skip)]
    instances: component::Instances,
    #[serde(skip)]
    budget: std::cell::Cell<usize>,
    #[serde(skip)]
    stale_snapshots: BTreeSet<String>,
    /// Calls without an assigned result, by the button that started them.
    #[serde(skip)]
    presses: BTreeMap<String, Request>,
    /// Service methods the screen can call, recorded like `reads`.
    #[serde(skip)]
    actions: std::cell::RefCell<BTreeSet<String>>,
    /// Service paths the screen has looked up. Loading walks every template once.
    #[serde(skip)]
    reads: std::cell::RefCell<BTreeSet<String>>,
    #[serde(skip)]
    reload_required: bool,
    body: Widget,
}

#[derive(Deserialize)]
struct Widget {
    #[serde(rename = "if")]
    condition: Option<String>,
    #[serde(rename = "for")]
    repeat: Option<String>,
    key: Option<String>,
    /// How many columns of its grid it takes.
    span: Option<usize>,
    #[serde(flatten)]
    kind: Kind,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Kind {
    Component {
        id: String,
        name: String,
        #[serde(default)]
        bind: BTreeMap<String, String>,
        #[serde(default)]
        on: BTreeMap<String, String>,
    },
    Column {
        children: Vec<Widget>,
    },
    Row {
        children: Vec<Widget>,
    },
    /// A framed column. It is left out while it has nothing to show.
    Card {
        children: Vec<Widget>,
    },
    /// Equally wide columns, filled row by row.
    Grid {
        columns: usize,
        /// Whether widgets in one column are at least as tall as they are wide.
        #[serde(default)]
        square: bool,
        children: Vec<Widget>,
    },
    Text {
        text: String,
    },
    Icon {
        name: String,
    },
    Image {
        src: String,
        alt: String,
    },
    Button {
        id: String,
        text: String,
        icon: Option<String>,
        /// A question to answer before the click is sent.
        confirm: Option<String>,
        #[serde(default)]
        bind: ButtonBindings,
        on: Events,
    },
    Slider {
        #[serde(skip)]
        id: usize,
        model: String,
        label: Option<String>,
        min: i64,
        max: i64,
        step: Option<i64>,
    },
    Switch {
        #[serde(skip)]
        id: usize,
        model: String,
        label: String,
    },
    Select {
        #[serde(skip)]
        id: usize,
        model: String,
        label: String,
        options: Vec<Choice>,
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

#[derive(Clone, Debug, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub label: String,
    pub value: Value,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub enum Node {
    Column(Vec<Node>),
    Row(Vec<Node>),
    Card(Vec<Node>),
    Grid {
        columns: usize,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        square: bool,
        children: Vec<Node>,
        /// The columns each child takes. Empty if all take one.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        spans: Vec<usize>,
    },
    Keyed {
        key: String,
        child: Box<Node>,
    },
    Component {
        id: String,
        child: Box<Node>,
    },
    Text(String),
    Icon(String),
    Image {
        /// A data URL, or empty when there is no valid image to show.
        src: String,
        alt: String,
    },
    Button {
        id: String,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        confirm: Option<String>,
        disabled: bool,
        /// Left out of the JSON when ready, for widgets other than sliders.
        #[serde(skip_serializing_if = "Status::is_ready")]
        status: Status,
    },
    Slider {
        id: usize,
        model: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        min: i64,
        max: i64,
        step: i64,
        value: i64,
        status: Status,
    },
    Switch {
        id: usize,
        model: String,
        label: String,
        value: bool,
        #[serde(skip_serializing_if = "Status::is_ready")]
        status: Status,
    },
    Select {
        id: usize,
        model: String,
        label: String,
        options: Vec<Choice>,
        selected: Option<usize>,
        #[serde(skip_serializing_if = "Status::is_ready")]
        status: Status,
    },
    Progress {
        value: i64,
    },
}

fn display_error(mut message: String) -> String {
    message.truncate(message.floor_char_boundary(1024));
    message
}

enum Request {
    Loading(u64),
    Failed(String),
}

enum Action {
    LocalIncrement(String, String, i64),
    Increment { target: String, amount: i64 },
    Call { target: Option<String>, call: Call },
}

type Clicks = BTreeMap<String, (bool, Arc<Action>)>;

pub struct Runtime {
    screen: Screen,
    clicks: Clicks,
    calls: Vec<Call>,
    writes: Vec<Write>,
    next_id: u64,
}

#[derive(Clone)]
struct Scope<'a> {
    screen: &'a Screen,
    instance: Option<&'a component::Instance<'a>>,
    state: &'a State,
    computed: &'a State,
    requests: &'a BTreeMap<String, Request>,
    bindings: &'a BTreeMap<String, Binding>,
    services: &'a BTreeMap<String, Service>,
    // During load, walk each template once even if no rows are present.
    template_names: Option<Vec<&'a str>>,
    locals: Vec<(&'a str, &'a Value)>,
    prefix: String,
}

impl Scope<'_> {
    fn deferred_path(&self, expr: &str) -> bool {
        let Some(names) = &self.template_names else {
            return false;
        };
        let mut fields = expr.trim().split('.');
        let root = fields.next().unwrap();
        // The service schema describes the property, not an object's nested fields.
        let dynamic = if names.contains(&root) {
            true
        } else if let Some(service) = self.services.get(root) {
            fields
                .next()
                .and_then(|name| service.properties.get(name))
                .is_some_and(|p| matches!(p.kind, service::Type::Object))
                && fields.clone().next().is_some()
        } else {
            matches!(self.state.get(root), Some(Value::Object(_)))
                && fields.clone().next().is_some()
        };
        let deferred = dynamic
            && fields.all(|field| {
                !field.is_empty()
                    && field
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
            });
        // Loading skips the lookup, which would record the read.
        if deferred && self.services.contains_key(root) {
            self.screen.reads.borrow_mut().insert(expr.trim().into());
        }
        deferred
    }

    fn action(&self, text: &str) -> Result<Arc<Action>, String> {
        if let Some(event) = text.strip_prefix("emit(").and_then(|v| v.strip_suffix(')')) {
            return self
                .instance
                .and_then(|i| i.handlers.get(event.trim()))
                .cloned()
                .ok_or_else(|| format!("Unhandled component event '{event}'"));
        }
        self.parse_action(text).map(Arc::new)
    }

    fn parse_action(&self, text: &str) -> Result<Action, String> {
        if let Some((target, amount)) = text.split_once("+=") {
            let target = target.trim();
            if !matches!(self.state.get(target), Some(Value::Integer(_))) {
                return Err(format!("Expected integer state '{target}'"));
            }
            if let Some(instance) = self.instance {
                return Ok(Action::LocalIncrement(
                    instance.id.into(),
                    target.into(),
                    integer(self, amount)?,
                ));
            }
            return Ok(Action::Increment {
                target: target.into(),
                amount: integer(self, amount)?,
            });
        }
        let (path, args) = text
            .strip_suffix(')')
            .and_then(|s| s.split_once('('))
            .ok_or_else(|| format!("Invalid action '{text}'"))?;
        let (target, path) = match path.split_once('=') {
            Some((name, path)) => (Some(name.trim()), path.trim()),
            None => (None, path),
        };
        let (alias, method) = path
            .split_once('.')
            .ok_or_else(|| format!("Expected service method '{path}'"))?;
        let spec = self
            .services
            .get(alias)
            .and_then(|s| s.methods.get(method))
            .ok_or_else(|| format!("Unknown method '{path}'"))?;
        if !self.screen.actions.borrow().contains(path) {
            self.screen.actions.borrow_mut().insert(path.into());
        }
        let inputs: Vec<_> = if args.trim().is_empty() {
            vec![]
        } else {
            args.split(',').collect()
        };
        if inputs.len() != spec.args.len() {
            return Err(format!("{path}: expected {} arguments", spec.args.len()));
        }
        let mut args = Vec::new();
        for (expr, kind) in inputs.into_iter().zip(&spec.args) {
            if !self.deferred_path(expr) {
                let value = evaluate(self, expr)?;
                kind.check(&value).map_err(|e| format!("{path}: {e}"))?;
                args.push(value);
            }
        }
        if let Some(name) = target {
            let initial = self.local(name)?;
            spec.result
                .as_ref()
                .ok_or_else(|| format!("No result declared for '{path}'"))?
                .check(initial)
                .map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(Action::Call {
            target: target.map(String::from),
            call: Call {
                id: 0,
                alias: alias.into(),
                method: method.into(),
                args,
            },
        })
    }

    fn local(&self, name: &str) -> Result<&Value, String> {
        self.state
            .get(name)
            .filter(|_| !self.services.contains_key(name) && !name.contains('.'))
            .ok_or_else(|| format!("Expected local state '{name}'"))
    }

    fn lookup(&self, path: &str) -> Result<&Value, String> {
        self.screen.spend(16 + path.len())?;
        let mut parts = path.trim().split('.');
        let name = parts.next().unwrap();
        if self.services.contains_key(name) && !self.screen.reads.borrow().contains(path.trim()) {
            self.screen.reads.borrow_mut().insert(path.trim().into());
        }
        let mut value = self
            .locals
            .iter()
            .rev()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| *v)
            .or_else(|| self.computed.get(name))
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
        Value::String(text) => {
            scope.screen.spend(text.len())?;
            Ok(Value::String(text.clone()))
        }
        value => Ok(value.clone()),
    }
}

fn integer(state: &Scope, expr: &str) -> Result<i64, String> {
    if state.deferred_path(expr) {
        return Ok(0);
    }
    match scalar(state, expr)? {
        Value::Integer(n) => Ok(n),
        _ => Err(format!("Expected an integer for '{expr}'")),
    }
}

fn evaluate(state: &Scope, expr: &str) -> Result<Value, String> {
    if let Some(condition) = expr.trim().strip_prefix("not ") {
        return Ok(Value::Boolean(!boolean(state, condition)?));
    }
    if let Some((left, right)) = expr.split_once(">=") {
        return Ok(Value::Boolean(
            integer(state, left)? >= integer(state, right)?,
        ));
    }
    if let Some((helper, name)) = expr
        .trim()
        .strip_suffix(')')
        .and_then(|s| s.split_once('('))
    {
        let name = name.trim();
        state.local(name)?;
        let request = state.requests.get(name);
        return match helper {
            "loading" => Ok(Value::Boolean(matches!(request, Some(Request::Loading(_))))),
            "failed" => Ok(Value::Boolean(matches!(request, Some(Request::Failed(_))))),
            "error" => Ok(Value::String(match request {
                Some(Request::Failed(message)) => {
                    state.screen.spend(message.len())?;
                    message.clone()
                }
                _ => String::new(),
            })),
            _ => Err(format!("Unknown helper '{helper}'")),
        };
    }
    scalar(state, expr)
}

fn boolean(state: &Scope, expr: &str) -> Result<bool, String> {
    if state.deferred_path(expr) {
        return Ok(false);
    }
    match evaluate(state, expr)? {
        Value::Boolean(b) => Ok(b),
        _ => Err(format!("Expected a Boolean for '{expr}'")),
    }
}

fn interpolate(mut input: &str, state: &Scope) -> Result<String, String> {
    state.screen.spend(input.len())?;
    let mut output = String::new();
    while let Some((prefix, rest)) = input.split_once("{{") {
        state.screen.spend(32)?;
        output.push_str(prefix);
        let (expr, tail) = rest.split_once("}}").ok_or("Unclosed interpolation")?;
        if state.deferred_path(expr) {
            input = tail;
            continue;
        }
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
    fn collect_models<'a>(&'a mut self, models: &mut BTreeSet<&'a str>, next_id: &mut usize) {
        match &mut self.kind {
            Kind::Slider { id, model, .. }
            | Kind::Switch { id, model, .. }
            | Kind::Select { id, model, .. } => {
                // Assign by template order once, independent of runtime visibility.
                *id = *next_id;
                *next_id += 1;
                models.insert(model);
            }
            Kind::Column { children }
            | Kind::Row { children }
            | Kind::Card { children }
            | Kind::Grid { children, .. } => {
                for child in children {
                    child.collect_models(models, next_id);
                }
            }
            _ => {}
        }
    }

    fn expand(
        &self,
        scope: &Scope,
        clicks: &mut Clicks,
        keys: &mut BTreeSet<String>,
        nodes: &mut Vec<Node>,
    ) -> Result<(), String> {
        scope.screen.spend(256)?;
        match (&self.repeat, &self.key) {
            (None, None) => {
                if self.visible(scope)? || scope.template_names.is_some() {
                    let node = self.kind.render(scope, clicks)?;
                    if !node.is_empty_card() {
                        nodes.push(node);
                    }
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
                    || scope.deferred_path(name)
                    || scope.lookup(name).is_ok()
                {
                    return Err(format!("Invalid or shadowed loop name '{name}'"));
                }
                if key.trim().split('.').next() != Some(*name) {
                    return Err(format!("Expected a key from '{name}', got '{key}'"));
                }
                if scope.template_names.is_some() {
                    if !scope.deferred_path(source)
                        && !matches!(scope.lookup(source)?, Value::List(_))
                    {
                        return Err(format!("Expected a list for '{source}'"));
                    }
                    let mut row = scope.clone();
                    row.template_names.as_mut().unwrap().push(name);
                    if !row.deferred_path(key) {
                        return Err(format!("Invalid key '{key}'"));
                    }
                    self.visible(&row)?;
                    self.kind.render(&row, clicks)?;
                    return Ok(());
                }
                let Value::List(items) = scope.lookup(source)? else {
                    return Err(format!("Expected a list for '{source}'"));
                };
                for item in items {
                    scope.screen.spend(256 + scope.prefix.len())?;
                    let mut row = scope.clone();
                    row.locals.push((name, item));
                    let key = match row.lookup(key)? {
                        Value::String(s) if !s.trim().is_empty() => s.clone(),
                        Value::Integer(n) => n.to_string(),
                        _ => return Err("Expected a nonempty string or integer key".into()),
                    };
                    scope.screen.spend(key.len())?;
                    if !keys.insert(key.clone()) {
                        return Err(format!("Duplicate sibling key '{key}'"));
                    }
                    if self.visible(&row)? {
                        // Length prefixes keep nested keys unambiguous even with punctuation.
                        row.prefix.push_str(&format!("@{}:{key}", key.len()));
                        let node = self.kind.render(&row, clicks)?;
                        if !node.is_empty_card() {
                            nodes.push(Node::Keyed {
                                key,
                                child: Box::new(node),
                            });
                        }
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

fn optional(text: &Option<String>, scope: &Scope) -> Result<Option<String>, String> {
    text.as_deref().map(|t| interpolate(t, scope)).transpose()
}

fn expand_all(
    children: &[Widget],
    scope: &Scope,
    clicks: &mut Clicks,
) -> Result<Vec<Node>, String> {
    let mut nodes = Vec::new();
    let mut keys = BTreeSet::new();
    for child in children {
        if child.span.is_some() {
            return Err("Only widgets directly in a grid can have a span".into());
        }
        child.expand(scope, clicks, &mut keys, &mut nodes)?;
    }
    Ok(nodes)
}

impl Kind {
    fn render(&self, scope: &Scope, clicks: &mut Clicks) -> Result<Node, String> {
        Ok(match self {
            Self::Component { id, name, bind, on } => {
                scope.component(id, name, bind, on, clicks)?
            }
            Self::Column { children } => Node::Column(expand_all(children, scope, clicks)?),
            Self::Row { children } => Node::Row(expand_all(children, scope, clicks)?),
            Self::Card { children } => Node::Card(expand_all(children, scope, clicks)?),
            Self::Grid {
                columns,
                square,
                children,
            } => {
                if !(1..=6).contains(columns) {
                    return Err("Expected 1 to 6 grid columns".into());
                }
                let mut nodes = Vec::new();
                let mut spans = Vec::new();
                let mut keys = BTreeSet::new();
                for child in children {
                    let span = child.span.unwrap_or(1);
                    if !(1..=*columns).contains(&span) {
                        return Err(format!("Expected a span of 1 to {columns} columns"));
                    }
                    child.expand(scope, clicks, &mut keys, &mut nodes)?;
                    spans.resize(nodes.len(), span);
                }
                if spans.iter().all(|span| *span == 1) {
                    spans.clear();
                }
                Node::Grid {
                    columns: *columns,
                    square: *square,
                    children: nodes,
                    spans,
                }
            }
            Self::Text { text } => Node::Text(interpolate(text, scope)?),
            Self::Icon { name } => Node::Icon(interpolate(name, scope)?),
            Self::Image { src, alt } => widget::image(scope, src, alt)?,
            Self::Switch { id, model, label } => widget::switch(scope, *id, model, label)?,
            Self::Select {
                id,
                model,
                label,
                options,
            } => widget::select(scope, *id, model, label, options)?,
            Self::Slider {
                id,
                model,
                label,
                min,
                max,
                step,
            } => {
                let binding = scope.bindings.get(model);
                if binding.is_none() && !matches!(scope.local_model(model), Ok(Value::Integer(_))) {
                    return Err(format!("Expected writable integer model '{model}'"));
                }
                let value = integer(scope, model)?;
                let step = step.unwrap_or(1);
                if min >= max
                    || step < 1
                    || max.checked_sub(*min).is_none_or(|range| range % step != 0)
                    || binding.is_some_and(|b| {
                        !b.contains(&Value::Integer(*min)) || !b.contains(&Value::Integer(*max))
                    })
                {
                    return Err(format!("Invalid slider range for '{model}'"));
                }
                Node::Slider {
                    id: *id,
                    model: model.clone(),
                    label: optional(label, scope)?,
                    min: *min,
                    max: *max,
                    step,
                    value,
                    status: binding.map_or(Ok(Status::Ready), |b| b.status(scope.screen))?,
                }
            }
            Self::Progress { bind } => Node::Progress {
                value: integer(scope, &bind.value)?,
            },
            Self::Button {
                id,
                text,
                icon,
                confirm,
                bind,
                on,
            } => {
                if id.trim().is_empty() || id.starts_with('@') {
                    return Err(format!("Invalid button ID '{id}'"));
                }
                scope
                    .screen
                    .spend(scope.prefix.len() + id.len() + on.click.len())?;
                let id = format!("{}{id}", scope.prefix);
                let disabled = bind
                    .disabled
                    .as_deref()
                    .map_or(Ok(false), |expr| boolean(scope, expr))?;
                let action = scope.action(on.click.trim())?;
                let status = match scope.screen.presses.get(&id) {
                    Some(Request::Loading(_)) => Status::Pending,
                    Some(Request::Failed(message)) => {
                        scope.screen.spend(message.len())?;
                        Status::Error(message.clone())
                    }
                    None => Status::Ready,
                };
                let blocked = disabled || status == Status::Pending;
                if clicks.insert(id.clone(), (blocked, action)).is_some() {
                    return Err(format!("Duplicate button ID '{id}'"));
                }
                Node::Button {
                    id,
                    text: interpolate(text, scope)?,
                    icon: optional(icon, scope)?,
                    confirm: optional(confirm, scope)?,
                    disabled,
                    status,
                }
            }
        })
    }
}

impl Screen {
    fn resolve(&self) -> Result<(Node, Clicks), String> {
        if self.reload_required {
            return Ok((
                Node::Text("Cannot display current data. Reload the screen.".into()),
                Clicks::new(),
            ));
        }
        self.resolve_widgets()
    }

    // Charge repeated work before expanding rows or copying expression output.
    fn spend(&self, cost: usize) -> Result<(), String> {
        self.budget.set(
            self.budget
                .get()
                .checked_sub(cost)
                .ok_or("Screen render limit exceeded")?,
        );
        Ok(())
    }

    fn order_computed(&self) -> Result<Vec<String>, String> {
        let mut dependencies = BTreeMap::new();
        for (name, expr) in &self.computed {
            if self.state.contains_key(name)
                || !name.starts_with(|c: char| c.is_alphabetic() || c == '_')
                || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
                || name.parse::<bool>().is_ok()
            {
                return Err(format!("Invalid or conflicting computed name '{name}'"));
            }
            // Only scalar operands can refer to computed values. Request helpers
            // take a local state name and cannot depend on computed properties.
            let inputs: BTreeSet<_> = expr
                .split(">=")
                .map(|input| {
                    let input = input.trim();
                    input.strip_prefix("not ").unwrap_or(input).trim()
                })
                .filter(|input| self.computed.contains_key(*input))
                .collect();
            dependencies.insert(name, inputs);
        }
        let mut order = Vec::new();
        while !dependencies.is_empty() {
            let Some((&name, _)) = dependencies.iter().find(|(_, inputs)| inputs.is_empty()) else {
                return Err("Cycle in computed properties".into());
            };
            dependencies.remove(name);
            for inputs in dependencies.values_mut() {
                inputs.remove(name.as_str());
            }
            order.push(name.clone());
        }
        Ok(order)
    }

    fn scope<'a>(&'a self, computed: &'a State) -> Scope<'a> {
        Scope {
            screen: self,
            instance: None,
            computed,
            state: &self.state,
            requests: &self.requests,
            services: &self.services,
            bindings: &self.bindings,
            template_names: None,
            locals: Vec::new(),
            prefix: String::new(),
        }
    }

    fn resolve_widgets(&self) -> Result<(Node, Clicks), String> {
        if let Some(alias) = self.stale_snapshots.first() {
            return Ok((
                Node::Text(format!("Waiting for a valid snapshot from {alias}")),
                Clicks::new(),
            ));
        }
        self.walk(false)
    }

    fn walk(&self, validate: bool) -> Result<(Node, Clicks), String> {
        self.budget.set(1_048_576);
        let mut computed = State::new();
        for name in &self.computed_order {
            let value = evaluate(&self.scope(&computed), &self.computed[name])
                .map_err(|error| format!("Computed '{name}': {error}"))?;
            computed.insert(name.clone(), value);
        }
        let mut scope = self.scope(&computed);
        if validate {
            scope.template_names = Some(Vec::new());
        }
        let mut clicks = Clicks::new();
        let mut nodes = Vec::new();
        self.body
            .expand(&scope, &mut clicks, &mut BTreeSet::new(), &mut nodes)?;
        let tree = if self.body.repeat.is_some() || self.body.condition.is_some() {
            Node::Column(nodes)
        } else {
            // An empty card is left out.
            nodes.pop().unwrap_or(Node::Column(nodes))
        };
        Ok((tree, clicks))
    }
}

impl Runtime {
    pub fn load(yaml: &str) -> Result<Self, String> {
        Self::load_with_services(yaml, BTreeMap::new())
    }

    pub fn load_with_services(yaml: &str, grants: BTreeMap<String, Grant>) -> Result<Self, String> {
        let screen: Screen = serde_yaml_ng::from_str(yaml).map_err(|e| e.to_string())?;
        Self::from_screen(screen, grants)
    }

    fn from_screen(mut screen: Screen, grants: BTreeMap<String, Grant>) -> Result<Self, String> {
        if screen.computed.len() > 256 {
            return Err("Computed property limit exceeded".into());
        }
        let mut models = BTreeSet::new();
        screen.body.collect_models(&mut models, &mut 0);
        for (alias, Grant { service, snapshot }) in grants {
            if alias.trim().is_empty() || alias.contains('.') || screen.state.contains_key(&alias) {
                return Err(format!("Invalid or conflicting service alias '{alias}'"));
            }
            if !service.id.rsplit_once('/').is_some_and(|(name, version)| {
                !name.is_empty() && version.parse::<u32>().is_ok_and(|v| v > 0)
            }) {
                return Err(format!(
                    "Expected a versioned service ID, got '{}'",
                    service.id
                ));
            }
            service.check_snapshot(&snapshot)?;
            for (name, property) in &service.properties {
                if models.contains(format!("{alias}.{name}").as_str()) && property.editable() {
                    if name.contains('.') || name.is_empty() {
                        return Err(format!("Invalid property '{name}'"));
                    }
                    screen.bindings.insert(
                        format!("{alias}.{name}"),
                        Binding::new(snapshot[name].clone(), property.min, property.max),
                    );
                }
            }
            screen.state.insert(alias.clone(), Value::Object(snapshot));
            screen.services.insert(alias, service);
        }
        screen
            .instances
            .initialize(&screen.body, &screen.components, false)?;
        screen.computed_order = screen.order_computed()?;
        screen.walk(true)?;
        let (_, clicks) = screen.resolve()?;
        Ok(Self {
            screen,
            clicks,
            calls: Vec::new(),
            writes: Vec::new(),
            next_id: 1,
        })
    }

    pub fn screen_id(&self) -> Option<&str> {
        self.screen.id.as_deref()
    }
    pub fn title(&self) -> Option<&str> {
        self.screen.title.as_deref()
    }

    // A terminal host event must never roll back to an interactive pending view.
    fn require_reload(&mut self) -> Result<Node, String> {
        self.screen.reload_required = true;
        self.screen.requests.clear();
        self.screen.presses.clear();
        self.screen.bindings.clear();
        self.calls.clear();
        self.writes.clear();
        self.clicks.clear();
        self.render()
    }

    pub fn take_calls(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }

    pub fn snapshot(
        &mut self,
        alias: &str,
        values: BTreeMap<String, Value>,
    ) -> Result<Node, String> {
        self.apply_snapshot(alias, Ok(values))
    }

    fn apply_snapshot(
        &mut self,
        alias: &str,
        values: Result<State, String>,
    ) -> Result<Node, String> {
        let service = self
            .screen
            .services
            .get(alias)
            .ok_or_else(|| format!("Unknown service '{alias}'"))?;
        self.screen.stale_snapshots.remove(alias);
        let checked = values.and_then(|values| service.check_snapshot(&values).map(|_| values));
        let result = checked.and_then(|mut values| {
            for (name, value) in &mut values {
                if let Some(binding) = self.screen.bindings.get(&format!("{alias}.{name}")) {
                    *value = binding.display().clone();
                }
            }
            self.replace(alias, Value::Object(values))
        });
        result.inspect_err(|_| {
            self.screen.stale_snapshots.insert(alias.into());
            self.clicks.clear();
        })
    }

    pub fn render(&self) -> Result<Node, String> {
        self.screen.resolve().map(|(node, _)| node)
    }

    /// Replace one state value and commit only if the screen still renders.
    pub fn update(&mut self, name: &str, value: Value) -> Result<Node, String> {
        if self.screen.services.contains_key(name) {
            return Err(format!("Use a service snapshot for '{name}'"));
        }
        self.transition(name, None, Some(value))
    }

    // Resolve the result and its status together so handlers match the returned tree.
    fn transition(
        &mut self,
        name: &str,
        request: Option<Request>,
        value: Option<Value>,
    ) -> Result<Node, String> {
        let previous = self.screen.requests.remove(name);
        if let Some(request) = request {
            self.screen.requests.insert(name.into(), request);
        }
        let result = if let Some(value) = value {
            self.replace(name, value)
        } else {
            self.screen.resolve().map(|(node, clicks)| {
                self.commit(clicks);
                node
            })
        };
        if result.is_err() {
            self.screen.requests.remove(name);
            if let Some(previous) = previous {
                self.screen.requests.insert(name.into(), previous);
            }
        }
        result
    }

    // A failure is forgotten once its button is gone.
    fn commit(&mut self, clicks: Clicks) {
        self.screen.presses.retain(|button, request| {
            matches!(request, Request::Loading(_)) || clicks.contains_key(button)
        });
        self.clicks = clicks;
    }

    // Show an unassigned call on its button.
    fn press(&mut self, button: &str, request: Option<Request>) -> Result<Node, String> {
        let previous = self.screen.presses.remove(button);
        if let Some(request) = request {
            self.screen.presses.insert(button.into(), request);
        }
        match self.screen.resolve() {
            Ok((node, clicks)) => {
                self.commit(clicks);
                Ok(node)
            }
            Err(error) => {
                self.screen.presses.remove(button);
                if let Some(previous) = previous {
                    self.screen.presses.insert(button.into(), previous);
                }
                Err(error)
            }
        }
    }

    /// Complete a call without an assigned result. Returns None for any other call.
    pub(crate) fn finish_press(
        &mut self,
        id: u64,
        error: Option<String>,
    ) -> Option<Result<Node, String>> {
        let (button, _) =
            self.screen.presses.iter().find(
                |(_, request)| matches!(request, Request::Loading(current) if *current == id),
            )?;
        let button = button.clone();
        let request = error.map(|error| Request::Failed(display_error(error)));
        Some(
            self.press(&button, request)
                .or_else(|_| self.require_reload()),
        )
    }

    /// Only the latest request for a local state variable may replace its value.
    pub fn finish_call(&mut self, id: u64, result: Result<Value, String>) -> Result<Node, String> {
        if let Some(done) = self.finish_press(id, result.as_ref().err().cloned()) {
            return done;
        }
        let Some((name, _)) =
            self.screen.requests.iter().find(
                |(_, request)| matches!(request, Request::Loading(current) if *current == id),
            )
        else {
            return self.render();
        };
        let name = name.clone();
        let error = match result {
            Ok(value) => match self.update(&name, value) {
                Ok(tree) => return Ok(tree),
                Err(error) => error,
            },
            Err(error) => error,
        };
        self.transition(&name, Some(Request::Failed(display_error(error))), None)
            .or_else(|_| self.require_reload())
    }

    fn replace(&mut self, name: &str, value: Value) -> Result<Node, String> {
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
                self.commit(clicks);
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
        let (disabled, action) = self
            .clicks
            .get(id)
            .ok_or_else(|| format!("Unknown button '{id}'"))?;
        if *disabled {
            return Err(format!("Button '{id}' is disabled"));
        }
        match action.as_ref() {
            Action::LocalIncrement(id, target, amount) => {
                self.increment_instance(&id.clone(), &target.clone(), *amount)
            }
            Action::Call { target, call } => {
                let mut call = call.clone();
                call.id = self.next_id;
                let tree = match target.clone() {
                    Some(name) => self.transition(&name, Some(Request::Loading(call.id)), None)?,
                    None => self.press(id, Some(Request::Loading(call.id)))?,
                };
                self.next_id += 1;
                self.calls.push(call);
                Ok(tree)
            }
            Action::Increment { target, amount } => {
                let Some(Value::Integer(current)) = self.screen.state.get(target) else {
                    return Err(format!("Expected integer state '{target}'"));
                };
                let next = current.checked_add(*amount).ok_or("Integer overflow")?;
                self.update(&target.clone(), Value::Integer(next))
            }
        }
    }
}
