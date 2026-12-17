//! Typed projections of Redcode's public HTTP responses. Only display values and
//! the identifiers needed by the available actions survive a refresh.
use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
pub(super) struct Scope {
    pub id: String,
    pub title: String,
    pub dir: String,
    pub project: String,
}
#[derive(Clone)]
pub(super) enum Action {
    Open(String),
    Limit(LimitKey),
    History(String, String),
    Scope(Scope),
    Memory(Option<String>),
    Plan(String),
    Choose,
    Inspect(String),
    Write(Write),
    View(View),
    Automations,
    Draft(String),
    Servers,
    Queue,
    Command,
    Activity,
    Browser,
}
#[derive(Clone)]
pub(super) struct Write {
    pub label: &'static str,
    pub method: &'static str,
    pub path: String,
    pub payload: Option<Value>,
    form: Form,
    pub question: Option<Arc<forms::Question>>,
    pub editor: Option<Arc<tools::Recipe>>,
    original_id: Option<String>,
}
#[derive(Clone, Copy)]
enum Form {
    None,
    Message,
    Schedule(Trigger),
    Worktree,
    Checkpoint,
    Prepare,
    Register,
    Batch,
    Plan,
    Recipe,
    AgentConfig,
    AgentRun,
    AgentPrompt,
}
fn nonce() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
impl Write {
    fn post(label: &'static str, path: impl Into<String>, payload: Value) -> Self {
        Self {
            label,
            path: path.into(),
            method: "POST",
            payload: (!payload.is_null()).then_some(payload),
            form: Form::None,
            question: None,
            editor: None,
            original_id: None,
        }
    }
    fn recipe(label: &'static str, draft: tools::Recipe) -> Self {
        Self {
            method: "PUT",
            editor: Some(Arc::new(draft)),
            ..Self::post(label, "/api/project-environments/recipes", Value::Null)
        }
    }
    fn capture(c: tools::Capture, kind: &str) -> Self {
        Self {
            method: c.method,
            ..Self::post(
                c.label,
                c.path,
                if c.method == "GET" {
                    json!(kind)
                } else {
                    c.payload.unwrap_or_default()
                },
            )
        }
    }
    pub(super) fn cancel_login(path: &str) -> Self {
        Self::remove("Cancel sign-in", path, Value::Null)
    }
    fn remove(label: &'static str, path: impl Into<String>, payload: Value) -> Self {
        Self {
            method: "DELETE",
            ..Self::post(label, path, payload)
        }
    }
    fn form(mut self, form: Form) -> Self {
        self.form = form;
        self
    }
    pub(super) fn fields(&self) -> &'static [&'static str] {
        if self.editor.is_some() {
            return &tools::FIELDS;
        }
        match self.form {
            Form::AgentConfig => &protocol::CLI_FIELDS,
            Form::AgentRun => &["Workspace directory on server", "Model override (optional)"],
            Form::AgentPrompt => &["Prompt"],
            Form::Message => &["Instruction"],
            Form::Schedule(trigger) => trigger.fields(),
            Form::Worktree => &["Worktree name"],
            Form::Checkpoint => &["Checkpoint message"],
            Form::Register => &["Worker ID", "Absolute checkout directory"],
            Form::Plan => &plans::FIELDS,
            Form::Batch => &[
                "Worker IDs, separated by commas",
                "Instruction for each worker",
            ],
            Form::Prepare => &["Target worktree directory"],
            _ => &[],
        }
    }
    pub(super) fn trigger(&self) -> Option<Trigger> {
        if let Form::Schedule(t) = self.form {
            Some(t)
        } else {
            None
        }
    }
    pub(super) fn set_trigger(&mut self, t: Trigger) {
        self.form = Form::Schedule(t);
    }
    pub(super) fn is_plan(&self) -> bool {
        matches!(self.form, Form::Plan)
    }
    pub(super) fn inputs(&self) -> Vec<TextEdit> {
        if let Some(body) = &self.payload {
            match self.form {
                Form::AgentConfig => {
                    let args = body
                        .get("arguments")
                        .map(Value::to_string)
                        .unwrap_or_else(|| "[]".into());
                    return [
                        value(body, "id"),
                        value(body, "label"),
                        value(body, "executable"),
                        value(body, "home"),
                        &args,
                    ]
                    .into_iter()
                    .map(TextEdit::new)
                    .collect();
                }
                Form::AgentRun => return [value(body,"directory"),""].into_iter().map(TextEdit::new).collect(),
                _=>{}
            }
        }
        if self.is_plan()
            && let Some(body) = &self.payload
        {
            let ids = list(body, "workers")
                .iter()
                .filter_map(Value::as_str)
                .take(2)
                .collect::<Vec<_>>()
                .join(", ");
            return ["", &ids, value(body, "directory"), "git", "default"]
                .into_iter()
                .map(TextEdit::new)
                .collect();
        }
        if let Some(r) = &self.editor {
            return r.fields.iter().map(|v| TextEdit::new(v)).collect();
        }
        if let Some(t) = self.trigger() {
            let mut fields = t
                .defaults()
                .into_iter()
                .map(TextEdit::new)
                .collect::<Vec<_>>();
            fields.push(TextEdit::new(""));
            return fields;
        }
        self.fields().iter().map(|_| TextEdit::new("")).collect()
    }
    pub(super) fn request(&self, args: &[&str], draft: &forms::Draft) -> Result<Self, String> {
        if let Some(r) = &self.editor {
            let mut op = self.clone();
            op.payload = Some(r.save(args)?);
            return Ok(op);
        }
        if let Some(trigger) = self.trigger() {
            let process = if trigger == Trigger::Event {
                ""
            } else {
                args.get(5).copied().unwrap_or("")
            };
            let mut op = self.clone();
            op.payload = Some(trigger.create(args, process)?);
            if !process.is_empty() {
                op.path.push_str("/conditional");
            }
            return Ok(op);
        }
        if let Some(question) = &self.question {
            let state = question.project(draft, |i| {
                args.get(i).copied().unwrap_or_default().to_owned()
            });
            if let Some(message) = state.error {
                return Err(message);
            }
            let mut op = self.clone();
            let body = op.payload.as_mut().ok_or("Missing question target.")?;
            body["answer"] = json!(state.answers);
            return Ok(op);
        }
        self.standard(args).map_err(str::to_owned)
    }
    fn standard(&self, args: &[&str]) -> Result<Self, &'static str> {
        if args.len() != self.fields().len()
            || (!matches!(self.form, Form::AgentConfig | Form::AgentRun)
                && args.iter().any(|a| a.is_empty()))
        {
            return Err("Fill in every field before confirming.");
        }
        let mut out = self.clone();
        if let Some(body) = out.payload.as_mut() {
            match self.form {
                Form::AgentConfig => {
                    *body = protocol::cli_config(value(body, "driver"), args)?;
                }
                Form::AgentRun => {
                    if args[0].is_empty() {
                        return Err("Choose a workspace on the server.");
                    }
                    *body = protocol::cli_run(
                        value(body, "driver"),
                        value(body, "providerInstanceID"),
                        args[0],
                        args[1],
                    );
                }
                Form::AgentPrompt => *body=json!({"id":nonce(),"text":args[0],"delivery":"queue"}),
                Form::Register => {
                    if !valid_id(args[0]) || args[0].contains('.') {
                        return Err(
                            "Use letters, numbers, hyphens or underscores for the worker ID.",
                        );
                    }
                    *body = json!({"id":args[0],"kind":"local","tags":[],"directories":[args[1]]});
                }
                Form::Plan => {
                    let ids = list(body, "workers")
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>();
                    *body = plans::draft(args, &ids)?;
                }
                Form::Batch => {
                    let mut seen = std::collections::HashSet::new();
                    let mut tasks = vec![];
                    for worker in args[0].split(',').map(str::trim) {
                        if !list(body, "workers").iter().any(|id| id == worker)
                            || !seen.insert(worker)
                        {
                            return Err("Enter each registered worker ID once.");
                        }
                        tasks.push(json!({"id":format!("task_{}",tasks.len()+1),"worker":worker,"prompt":args[1]}));
                    }
                    *body = json!({"tasks":tasks});
                }
                Form::Message => {
                    body["text"] = json!(args[0]);
                }
                Form::Schedule(_) => return Err("Choose a schedule."),
                Form::Worktree => body["name"] = json!(args[0]),
                Form::Checkpoint => body["message"] = json!(args[0]),
                Form::Prepare => body["target"] = json!(args[0]),
                Form::Recipe => body["requestID"] = json!(nonce()),
                Form::None => {}
            }
        }
        Ok(out)
    }
    pub(super) fn send(&self, server: &Server) -> Option<Value> {
        if matches!(self.form, Form::AgentConfig) {
            let id = value(self.payload.as_ref()?, "id");
            let original = self.original_id.as_deref().unwrap_or_default();
            if original != id {
                let snapshot = server
                    .get_within("/api/harness", Duration::from_secs(6))
                    .ok()?;
                if list(&snapshot, "providers")
                    .iter()
                    .any(|p| value(p, "id") == id)
                {
                    return None;
                }
            }
        }
        if self.method == "GET" {
            let bytes = server.get_bytes(&self.path).ok()?;
            let file =
                tools::save_capture(&self.path, self.payload.as_ref()?.as_str()?, &bytes).ok()?;
            return Some(json!({"download":file}));
        }
        if self.path.starts_with("/api/worker-environments/") {
            let snapshot = server
                .get_within("/api/worker-environments", Duration::from_secs(6))
                .ok()?;
            let fresh = snapshot.get("data").unwrap_or(&snapshot);
            if fresh["available"] != true
                || !list(fresh, "environments").iter().any(|env| {
                    operations::EnvironmentAction::targets(env)
                        .any(|op| op.path(value(env, "id")) == self.path)
                })
            {
                return None;
            }
        }
        let mut payload = self.payload.clone();
        if matches!(self.form, Form::Prepare) {
            let p = payload.as_ref()?;
            let inspection = server
                .write(
                    "POST",
                    "/api/worktree/inspect",
                    Some(json!({
                        "projectID":p["projectID"],"directory":p["target"],"target":p["target"]
                    })),
                )
                .ok()?;
            let v = inspection.get("data").unwrap_or(&inspection);
            if v["directory"] != p["target"] {
                return None;
            }
            payload = Some(protocol::prepare(p["revision"].as_u64()?, v)?);
        }
        server.write(self.method, &self.path, payload).ok()
    }
}
pub(super) fn outcome(response: &Value) -> String {
    if let Some(path) = response["download"].as_str() {
        return format!("Saved to {path}");
    }
    let v = response.get("data").unwrap_or(response);
    if v.get("installed").is_some() {
        let status = protocol::cli_status(v);
        let detail = clean(value(v, "detail"));
        return if detail.is_empty() {
            status.into()
        } else {
            format!("{status} · {detail}")
        };
    }
    let fields = [
        "id",
        "state",
        "status",
        "branch",
        "directory",
        "head",
        "targetHead",
        "ahead",
        "behind",
        "conflicts",
    ];
    let summary = fields
        .iter()
        .filter_map(|key| {
            let x = &v[*key];
            if x.is_string() || x.is_number() {
                Some(format!("{key} {}", display(x)))
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join(" · ");
    if summary.is_empty() {
        "Request accepted. Refreshing…".into()
    } else {
        summary
    }
}

pub(super) struct Entry {
    pub title: String,
    pub detail: String,
    pub status: String,
    pub attention: bool,
    pub percent: Option<f64>,
    pub limit: Option<LimitKey>,
    pub actions: Vec<(&'static str, Action)>,
    pub index: String,
}
impl Entry {
    fn new(title: impl Into<String>, detail: impl Into<String>, status: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            detail: detail.into(),
            status: status.into(),
            attention: false,
            percent: None,
            limit: None,
            actions: vec![],
            index: String::new(),
        }
    }
    fn action(&mut self, title: &'static str, action: Action) {
        self.actions.push((title, action));
    }
    fn write(&mut self, op: Write) {
        self.action(op.label, Action::Write(op));
    }
    fn session(&mut self, id: &str) {
        if valid_id(id) {
            self.action("Open session", Action::Open(id.into()));
        }
    }
}
#[derive(Default)]
pub(super) struct Report {
    pub patch: Option<(String, plans::Pages)>,
    pub plan_idle: bool,
    pub daily: Vec<history::Day>,
    pub token_mix: Option<[f64; 5]>,
    pub sample: Option<history::Sample>,
    pub cards: Vec<(&'static str, String)>,
    pub entries: Vec<Entry>,
    pub tools: Vec<(&'static str, Action)>,
    pub errors: Vec<&'static str>,
    pub empty: &'static str,
}
impl Report {
    fn card(&mut self, k: &'static str, n: impl ToString) {
        self.cards.push((k, n.to_string()));
    }
    fn tool(&mut self, k: &'static str, a: Action) {
        self.tools.push((k, a));
    }
    fn write(&mut self, w: Write) {
        self.tool(w.label, Action::Write(w));
    }
    fn get(&mut self, server: &Server, name: &'static str, path: &str) -> Value {
        match server.get_within(path, Duration::from_secs(6)) {
            Ok(mut v) if !v.is_null() => {
                if !list(&v, "unavailable").is_empty() {
                    self.errors.push("Some locations");
                }
                if let Some(body) = v.get_mut("data") {
                    body.take()
                } else {
                    v
                }
            }
            _ => {
                self.errors.push(name);
                Value::Null
            }
        }
    }
}
fn array(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn display(v: &Value) -> String {
    match v {
        Value::String(t) => clean(t).chars().take(220).collect(),
        Value::Number(n) => n.to_string(),
        _ => "—".into(),
    }
}
fn first(v: &Value, fields: &[&str]) -> String {
    fields
        .iter()
        .find_map(|k| {
            v[*k]
                .as_str()
                .filter(|x| !x.is_empty())
                .map(|x| clean(x).chars().take(220).collect())
        })
        .unwrap_or_else(|| "—".into())
}
fn mib(v: &Value) -> String {
    v.as_f64()
        .map_or_else(|| "—".into(), |n| format!("{:.1} MiB", n / 1048576.))
}
fn money(v: &Value) -> String {
    v.as_f64()
        .map_or_else(|| "—".into(), |n| format!("${n:.2}"))
}
fn percent(v: &Value) -> String {
    v.as_f64()
        .map_or_else(|| "—".into(), |n| format!("{:.1}%", n * 100.))
}
fn query(key: &str, val: &str) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .append_pair(key, val)
        .finish()
}
fn message(label: &'static str, path: String, delivery: &'static str) -> Write {
    Write::post(label, path, json!({"delivery":delivery})).form(Form::Message)
}
pub(super) fn read(
    server: &Server,
    section: View,
    scope: Option<&Scope>,
    days: u32,
    limits: bool,
    worker: Option<&str>,
    plan: Option<&str>,
) -> Report {
    let mut out = Report::default();
    match section {
        View::Sessions => sessions(server, &mut out),
        View::Tasks => tasks(server, &mut out, scope),
        View::Automations => automations(server, &mut out, scope),
        View::Inbox => inbox(server, &mut out),
        View::Harness => harness(server, &mut out, scope),
        View::Usage if limits => provider_limits(server, &mut out),
        View::Usage => usage(server, &mut out, days),
        View::ProjectEnvironments => recipes(server, &mut out, scope),
        View::Environments => environments(server, &mut out),
        View::Worktrees => trees(server, &mut out, scope),
        View::Servers => {
            if let Some(id) = plan {
                plan_review(server, &mut out, id)
            } else {
                workers(server, &mut out, scope)
            }
        }
        View::Hosts => hosts(server, &mut out),
        View::Memory => memory(server, &mut out, worker),
    }
    if !out.errors.is_empty() && out.entries.is_empty() {
        for (_, value) in &mut out.cards {
            if value == "0" || value == "$0.00" {
                *value = "—".into();
            }
        }
    }
    for entry in &mut out.entries {
        entry.index = format!("{} {} {}", entry.title, entry.detail, entry.status).to_lowercase();
    }
    out
}

fn sessions(server: &Server, out: &mut Report) {
    out.tool("Inbox", Action::View(View::Inbox));
    out.tool("Queue for agents", Action::Queue);
    let sessions = out.get(
        server,
        "Sessions",
        "/api/session?archived=exclude&limit=500",
    );
    let active = out.get(server, "Running sessions", "/api/session/active");
    let attention = out.get(server, "Session requests", "/api/attention");
    let waiting: std::collections::HashSet<_> = array(&attention)
        .iter()
        .filter(|x| !list(x, "forms").is_empty() || !list(x, "permissions").is_empty())
        .map(|x| value(&x["session"], "id"))
        .collect();
    let mut running = 0;
    let mut cost = 0.;
    for v in array(&sessions) {
        let id = value(v, "id");
        if !valid_id(id) {
            continue;
        }
        let busy = active.get(id).is_some();
        let pending = waiting.contains(id);
        running += usize::from(busy);
        cost += v["cost"].as_f64().unwrap_or_default();
        let title = first(v, &["title", "id"]);
        let dir = value(&v["location"], "directory");
        let status = if pending {
            "Needs input"
        } else if busy {
            "Running"
        } else if active.is_null() || attention.is_null() {
            "Unknown"
        } else {
            "Idle"
        };
        let mut item = Entry::new(
            title.clone(),
            format!("{} · {}", clean(dir), money(&v["cost"])),
            status,
        );
        item.attention = pending;
        item.session(id);
        if !dir.is_empty() {
            item.action(
                "Tasks",
                Action::Scope(Scope {
                    id: id.into(),
                    title,
                    dir: dir.into(),
                    project: value(v, "projectID").into(),
                }),
            );
        }
        if pending {
            item.action("Inbox", Action::View(View::Inbox));
        }
        item.write(message(
            "Queue",
            format!("/api/session/{id}/prompt"),
            "queue",
        ));
        if busy {
            item.write(message(
                "Steer",
                format!("/api/session/{id}/prompt"),
                "steer",
            ));
            item.write(Write::post(
                "Interrupt",
                format!("/api/session/{id}/interrupt"),
                Value::Null,
            ));
        } else if !pending && !active.is_null() && !attention.is_null() && out.errors.is_empty() {
            item.write(Write::post(
                "Archive",
                format!("/api/session/{id}/archive"),
                json!({"archived":true}),
            ));
        }
        out.entries.push(item);
    }
    out.entries
        .sort_by_key(|e| (!e.attention, e.status != "Running"));
    out.card("Sessions listed", out.entries.len());
    if !active.is_null() {
        out.card("Running", running);
    }
    if !attention.is_null() {
        out.card(
            "Needs input",
            out.entries.iter().filter(|e| e.attention).count(),
        );
    }
    out.card("Listed spend", format!("${cost:.2}"));
    out.empty = "No sessions on this server.";
}
fn tasks(server: &Server, out: &mut Report, scope: Option<&Scope>) {
    out.tool("Select session", Action::Choose);
    let Some(scope) = scope else {
        out.empty = "Select a session to view its tasks.";
        return;
    };
    let sid = &scope.id;
    let v = out.get(
        server,
        "Task graph",
        &format!("/api/session/{sid}/todo/graph"),
    );
    let tasks = list(&v, "tasks");
    let nodes = list(&v, "nodes");
    out.card("Tasks", tasks.len());
    out.card(
        "Completed",
        tasks.iter().filter(|t| t["status"] == "completed").count(),
    );
    out.card(
        "Blocked",
        tasks.iter().filter(|t| t["status"] == "blocked").count(),
    );
    out.card(
        "Waiting",
        nodes
            .iter()
            .filter(|t| !list(t, "waitingFor").is_empty())
            .count(),
    );
    out.tool("Open session", Action::Open(sid.clone()));
    for t in tasks {
        let id = value(t, "id");
        let node = nodes
            .iter()
            .find(|n| value(n, "taskID") == id || value(n, "id") == id)
            .unwrap_or(t);
        let waits = list(node, "waitingFor")
            .iter()
            .map(display)
            .collect::<Vec<_>>()
            .join(", ");
        let mut detail = first(t, &["phase", "description", "priority", "id"]);
        if !waits.is_empty() {
            detail.push_str(&format!(" · Waiting for {waits}"));
        }
        let mut e = Entry::new(
            first(t, &["title", "content", "name", "id"]),
            detail,
            display(&t["status"]),
        );
        e.attention = t["status"] == "blocked" || !waits.is_empty();
        if let Some(owner) = list(&v, "assignments")
            .iter()
            .find(|a| a["taskID"] == id && a["current"] == true)
        {
            e.session(value(owner, "sessionID"));
        }
        if valid_id(id) && t["revision"].as_u64().is_some_and(|r| r > 0) {
            let path = format!("/api/session/{sid}/todo/{id}/integration");
            if !scope.project.is_empty()
                && scope.project != "global"
                && t["integrationApplication"]["state"] != "pending"
            {
                e.write(
                    Write::post(
                        "Prepare integration",
                        path.clone(),
                        json!({"revision":t["revision"],"projectID":scope.project}),
                    )
                    .form(Form::Prepare),
                );
            }
            if let Some(body) = protocol::apply(t, &nonce()) {
                e.detail.push_str(&format!(
                    " · {} → {} · Revision {}",
                    display(&body["candidateHead"]),
                    display(&t["integration"]["target"]),
                    display(&body["revision"])
                ));
                e.write(Write::post(
                    "Apply integration",
                    format!("{path}/apply"),
                    body,
                ));
            }
        }
        out.entries.push(e);
    }
    out.empty = "This session has no tasks yet.";
}
pub(super) fn run_history(server: &Server, sid: &str, id: &str) -> Report {
    let mut out = Report::default();
    out.tool("Back to automations", Action::View(View::Automations));
    let result = out.get(
        server,
        "Run history",
        &format!("/api/session/{sid}/automation/{id}/history"),
    );
    for run in array(&result) {
        if run["automationID"] != id {
            continue;
        }
        let mut entry = Entry::new(
            format!(
                "{} · {}",
                first(run, &["trigger"]),
                operations::timestamp(&run["created"])
            ),
            format!(
                "{} · Delivery {}",
                first(run, &["error", "id"]),
                first(run, &["delivery"])
            ),
            first(run, &["status"]),
        );
        entry.attention = matches!(value(run, "status"), "failed" | "missed")
            || matches!(value(run, "delivery"), "partial" | "uncertain");
        entry.session(sid);
        out.entries.push(entry);
    }
    out.empty = "No runs recorded for this automation.";
    out
}
fn automations(server: &Server, out: &mut Report, scope: Option<&Scope>) {
    out.tool("Open scheduler", Action::Automations);
    if let Some(scope) = scope {
        out.write(
            Write::post(
                "New automation",
                format!("/api/session/{}/automation", scope.id),
                json!({}),
            )
            .form(Form::Schedule(Trigger::Interval)),
        );
    } else {
        out.tool("Select session", Action::Choose);
    }
    let v = out.get(server, "Automations", "/api/automations");
    let items = array(&v);
    out.card("Automations", items.len());
    out.card(
        "Enabled",
        items.iter().filter(|x| x["enabled"] == true).count(),
    );
    for a in items {
        let sid = value(a, "sessionID");
        let id = value(a, "id");
        let on = a["enabled"] == true;
        let mut e = Entry::new(
            first(a, &["title", "id"]),
            format!(
                "{} · {}",
                first(a, &["sessionTitle", "directory", "sessionID"]),
                format!(
                    "{} · Next {}",
                    operations::schedule_label(a),
                    operations::timestamp(&a["nextAt"])
                )
            ),
            if on { "Enabled" } else { "Paused" },
        );
        e.session(sid);
        if valid_id(id) && valid_id(sid) {
            let path = format!("/api/session/{sid}/automation/{id}");
            e.write(Write::post(
                if on { "Pause" } else { "Enable" },
                format!("{path}/control"),
                json!({"enabled":!on}),
            ));
            e.write(Write::post(
                "Run once",
                format!("{path}/run"),
                operations::run(),
            ));
            e.action("Run history", Action::History(sid.into(), id.into()));
            e.write(Write::remove("Delete", path, Value::Null));
        }
        out.entries.push(e);
    }
    out.empty = "No automations configured.";
}

fn inbox_entry(out: &mut Report, entry: &Value, batch: Option<(&str, &str)>) {
    let session = &entry["session"];
    let sid = value(session, "id");
    if !valid_id(sid) {
        return;
    }
    let mut source = format!("{} · {sid}", first(session, &["title", "id"]));
    if let Some((batch, task)) = batch {
        if !valid_id(batch) || !valid_id(task) {
            return;
        }
        source = format!("Batch {batch} · Task {task} · {source}");
    }
    for request in list(entry, "permissions") {
        let id = value(request, "id");
        let resources = list(request, "resources")
            .iter()
            .filter_map(Value::as_str)
            .map(clean)
            .collect::<Vec<_>>()
            .join(", ");
        let action = clean(value(request, "action"));
        let mut e = Entry::new(
            if action.is_empty() {
                "Permission".into()
            } else {
                action.clone()
            },
            format!("{source} · {resources}"),
            "Permission",
        );
        e.attention = true;
        if batch.is_none() {
            e.session(sid);
        }
        if valid_id(id)
            && request["sessionID"] == sid
            && !resources.is_empty()
            && !action.is_empty()
        {
            for (label, decision) in [("Allow once", "once"), ("Deny", "reject")] {
                if let Some((batch, task)) = batch {
                    if let Some(answer) = protocol::worker_answer(batch, task, id, decision) {
                        e.write(Write::post(
                            label,
                            format!("/api/workers/batches/{batch}/answer"),
                            answer,
                        ));
                    }
                } else {
                    e.write(Write::post(
                        label,
                        format!("/api/session/{sid}/permission/{id}/reply"),
                        json!({"decision":decision}),
                    ));
                }
            }
        }
        out.entries.push(e);
    }
    for q in list(entry, "forms") {
        let id = value(q, "id");
        let mut e = Entry::new(first(q, &["title", "id"]), &source, "Question");
        e.attention = true;
        if batch.is_none() {
            e.session(sid);
        }
        if valid_id(id) && q["sessionID"] == sid {
            if let Some(question) = forms::Question::parse(q) {
                let mut reply = match batch {
                    Some((batch, task)) => Write::post(
                        "Answer",
                        format!("/api/workers/batches/{batch}/answer"),
                        json!({"kind":"question","task":task,"formID":id}),
                    ),
                    None => Write::post(
                        "Answer",
                        format!("/api/session/{sid}/form/{id}/reply"),
                        json!({}),
                    ),
                };
                reply.question = Some(Arc::new(question));
                e.write(reply);
            } else {
                e.detail
                    .push_str(" · Complete this form in the owning session.");
            }
            e.write(match batch {
                Some((b, t)) => Write::post(
                    "Dismiss",
                    format!("/api/workers/batches/{b}/answer"),
                    json!({"kind":"cancel","task":t,"formID":id}),
                ),
                None => Write::remove(
                    "Dismiss",
                    format!("/api/session/{sid}/form/{id}"),
                    Value::Null,
                ),
            });
        }
        out.entries.push(e);
    }
}

fn inbox(server: &Server, out: &mut Report) {
    let attention = out.get(server, "Session requests", "/api/attention");
    for entry in array(&attention) {
        inbox_entry(out, entry, None);
    }
    let workers = out.get(server, "Workers", "/api/workers");
    let started = Instant::now();
    for id in protocol::pending_batches(&workers) {
        if started.elapsed() > Duration::from_secs(6) {
            out.errors.push("Remaining worker batches");
            break;
        }
        let pending = out.get(
            server,
            "Worker requests",
            &format!("/api/workers/batches/{id}/attention"),
        );
        for item in array(&pending) {
            inbox_entry(
                out,
                &item["attention"],
                Some((id, value(&item["task"], "id"))),
            );
        }
    }
    let local = out.entries.len();
    let permissions = out
        .entries
        .iter()
        .filter(|e| e.status == "Permission")
        .count();
    out.card("Permissions", permissions);
    out.card("Questions", local - permissions);
    let runs = out.get(server, "Agent requests", "/api/harness");
    for a in list(&runs, "activity") {
        let id = value(a, "runID");
        if a["requests"].as_u64().unwrap_or(0) == 0 || !valid_id(id) {
            continue;
        }
        let mut e = Entry::new(
            first(a, &["title", "driver", "runID"]),
            format!("{} pending · {id}", display(&a["requests"])),
            "Agent request",
        );
        e.attention = true;
        e.action("Review", Action::Inspect(id.into()));
        e.session(value(a, "parentSessionID"));
        out.entries.push(e);
    }
    out.card("Runs waiting", out.entries.len() - local);
    out.tool("Worker batches", Action::View(View::Servers));
    out.empty = "No pending requests.";
}

fn harness(server: &Server, out: &mut Report, scope: Option<&Scope>) {
    out.tool("Command center", Action::Command);
    out.tool("Live activity", Action::Activity);
    out.tool("Queue for agents", Action::Queue);
    out.tool("Browser tab", Action::Browser);
    let v = out.get(server, "Harness", "/api/harness");
    out.card("Runs", list(&v, "runs").len());
    out.card("Providers", list(&v, "providers").len());
    out.write(
        Write::post(
            "Add ACP agent",
            "/api/harness/config",
            json!({"driver":"acp","id":format!("acp-{}",nonce()),"label":"Custom ACP"}),
        )
        .form(Form::AgentConfig),
    );
    let statuses: HashMap<_, _> = list(&v, "activity")
        .iter()
        .map(|a| (value(a, "runID"), a))
        .collect();
    for r in list(&v, "runs") {
        let id = value(r, "id");
        if !valid_id(id) {
            continue;
        }
        let a = statuses.get(id).copied().unwrap_or(&Value::Null);
        let pending = a["requests"].as_u64().unwrap_or_default();
        let status = value(r, "state");
        let mut e = Entry::new(
            format!(
                "{} · {}",
                first(r, &["driver", "name", "id"]),
                first(r, &["effectiveModel", "model", "directory"])
            ),
            format!(
                "{id} · {pending} pending · {} queued",
                r["queued"].as_u64().unwrap_or(0)
            ),
            status,
        );
        e.attention = pending > 0 || matches!(status, "failed" | "waiting");
        e.action("Inspect", Action::Inspect(id.into()));
        e.session(value(a, "parentSessionID"));
        let path = format!("/api/harness/runs/{id}");
        if !matches!(status, "closed" | "completed") {
            e.write(
                Write::post("Send prompt", format!("{path}/prompt"), json!({}))
                    .form(Form::AgentPrompt),
            );
            if matches!(status, "running" | "working") || a["working"] == true {
                e.write(Write::post(
                    "Interrupt",
                    format!("{path}/interrupt"),
                    Value::Null,
                ));
            }
            if matches!(status, "failed" | "interrupted" | "disconnected") {
                e.write(Write::post(
                    "Reconcile",
                    format!("{path}/reconcile"),
                    Value::Null,
                ));
            }
            e.write(Write::remove("Close run", path, Value::Null));
        }
        out.entries.push(e);
    }
    for p in list(&v, "providers") {
        let id = value(p, "id");
        let driver = first(p, &["driver", "id"]);
        let hint = protocol::official_provider_hint(&driver).unwrap_or(&driver);
        let detail = match p["detail"].as_str().filter(|s| !s.is_empty()) {
            Some(note) => format!("{hint} · {}", clean(note).chars().take(160).collect::<String>()),
            None => hint.to_owned(),
        };
        let mut e = Entry::new(
            first(p, &["label", "id"]),
            detail,
            if p["installed"] == true {
                match p["authenticated"].as_bool() {
                    Some(true) => "Authenticated",
                    Some(false) => "Auth required",
                    None => "Installed",
                }
            } else {
                "Not installed"
            },
        );
        if valid_id(id) {
            e.write(Write::post("Start agent","/api/harness/runs",json!({
                "driver":driver, "providerInstanceID":id,"directory":scope.map(|s|s.dir.as_str()).unwrap_or_default()
            })).form(Form::AgentRun));
            if !id.starts_with("codex-chatgpt-") {
                let mut config = Write::post("Configure", "/api/harness/config", json!({
                    "id":id,"driver":driver,"label":first(p,&["label","id"]),
                    "executable":value(p,"executable"),"home":value(p,"home"),"arguments":list(p,"arguments")
                })).form(Form::AgentConfig);
                config.original_id = Some(id.into());
                e.write(config);
                if matches!(driver.as_str(), "codex" | "antigravity") && p["installed"] == true {
                    e.write(Write::post(
                        "Sign in",
                        format!("/api/harness/{id}/login"),
                        Value::Null,
                    ));
                }
                if p["installed"] != true && driver != "acp" && id == format!("{driver}-default") {
                    e.write(Write::post(
                        "Install",
                        format!("/api/harness/{driver}/install"),
                        Value::Null,
                    ));
                }
            }
            e.write(Write::post(
                "Check provider",
                format!("/api/harness/{id}/probe"),
                Value::Null,
            ));
        }
        out.entries.push(e);
        for limit in list(p, "limits") {
            let mut entry = limit_entry(p, limit);
            entry.action("View limit", Action::Limit(LimitKey::new(p, limit)));
            out.entries.push(entry);
        }
    }
    out.empty = "No agent runs or providers available.";
}
#[derive(Clone, PartialEq, Eq)]
pub(super) struct LimitKey([String; 4]);
impl LimitKey {
    fn new(provider: &Value, limit: &Value) -> Self {
        Self([
            value(provider, "driver").into(),
            value(provider, "id").into(),
            value(limit, "window").into(),
            value(limit, "model").into(),
        ])
    }
}

fn limit_entry(provider: &Value, limit: &Value) -> Entry {
    let name = first(provider, &["label", "id", "driver"]);
    let label = match value(limit, "window") {
        "five_hour" => "5-hour limit".to_owned(),
        "seven_day" => "Weekly limit".to_owned(),
        "seven_day_opus" => "Weekly Opus limit".to_owned(),
        "seven_day_sonnet" => "Weekly Sonnet limit".to_owned(),
        _ if !value(limit, "model").is_empty() => {
            format!("{} limit", display(&limit["model"]))
        }
        _ => "Model limit".to_owned(),
    };
    let reset = if value(limit, "resetsAt").is_empty() {
        "Reset time unavailable".to_owned()
    } else {
        format!("Resets {}", display(&limit["resetsAt"]))
    };
    let percent = limit["used"].as_f64().filter(|n| n.is_finite() && *n >= 0.);
    let status = percent.map_or_else(|| "Usage unavailable".into(), |n| format!("{n:.0}% used"));
    let mut entry = Entry::new(format!("{name} · {label}"), reset, status);
    entry.percent = percent;
    entry.attention = percent.is_some_and(|n| n >= 90.);
    entry.limit = Some(LimitKey::new(provider, limit));
    entry
}
fn provider_limits(server: &Server, out: &mut Report) {
    let snapshot = out.get(server, "Provider limits", "/api/harness");
    for provider in list(&snapshot, "providers") {
        for limit in list(provider, "limits") {
            out.entries.push(limit_entry(provider, limit));
        }
    }
    out.empty = "No usage limits reported by this server.";
}

fn usage(server: &Server, out: &mut Report, days: u32) {
    let path = history::stats_path(days);
    let stats = out.get(server, "Usage", &path);
    out.daily = history::daily(&stats);
    let t = &stats["tokens"];
    if history::tokens(t).is_some_and(|total| total > 0.) {
        out.token_mix = Some(
            [
                &t["input"],
                &t["output"],
                &t["reasoning"],
                &t["cache"]["read"],
                &t["cache"]["write"],
            ]
            .map(|n| n.as_f64().unwrap_or_default().max(0.)),
        );
    }
    for (label, key) in [
        ("Sessions", "sessions"),
        ("Prompts", "prompts"),
        ("Steps", "steps"),
    ] {
        out.card(label, display(&stats[key]));
    }
    out.card("Spend", money(&stats["cost"]));
    for m in list(&stats, "models") {
        let tokens = &m["tokens"];
        out.entries.push(Entry::new(
            first(&m["model"], &["id"]),
            format!(
                "{} · {} steps · {} in / {} out",
                display(&m["model"]["providerID"]),
                display(&m["steps"]),
                display(&tokens["input"]),
                display(&tokens["output"])
            ),
            money(&m["cost"]),
        ));
    }
    for day in out.daily.iter().rev() {
        out.entries.push(Entry::new(
            day.date.clone(),
            format!(
                "{} session{} · {} step{} · {} token{}",
                history::number(day.sessions),
                if day.sessions == Some(1.) { "" } else { "s" },
                history::number(day.steps),
                if day.steps == Some(1.) { "" } else { "s" },
                history::number(day.tokens),
                if day.tokens == Some(1.) { "" } else { "s" },
            ),
            history::dollars(day.cost),
        ));
    }
    out.empty = "No recorded activity in this period.";
}

fn recipes(server: &Server, out: &mut Report, scope: Option<&Scope>) {
    out.tool("Select session", Action::Choose);
    let Some(scope) = scope else {
        out.empty = "Select a session to view its project environments.";
        return;
    };
    let v = out.get(
        server,
        "Project environments",
        &format!(
            "/api/project-environments?{}",
            query("directory", &scope.dir)
        ),
    );
    out.card("Recipes", list(&v, "recipes").len());
    if v["recipes"].is_array() {
        out.write(Write::recipe("New recipe", tools::Recipe::new(&scope.dir)));
    }
    out.card("Environments", list(&v, "environments").len());
    for recipe in list(&v, "recipes") {
        let id = value(recipe, "id");
        let current = list(&v, "environments")
            .iter()
            .find(|env| value(env, "recipeID") == id);
        let mut e = Entry::new(
            first(recipe, &["name", "id"]),
            format!(
                "{} · Revision {} · {}",
                display(&recipe["backend"]),
                display(&recipe["revision"]),
                scope.dir
            ),
            current.map_or_else(|| "Not started".into(), |v| display(&v["state"])),
        );
        if valid_id(id) && recipe["revision"].is_i64() {
            for (name, action) in tools::RECIPE_ACTIONS {
                e.write(Write::post(name,"/api/project-environments/run",json!({"directory":scope.dir,"recipeID":id,"revision":recipe["revision"],"action":action})).form(Form::Recipe));
            }
            if let Some(r) = tools::Recipe::edit(&scope.dir, recipe) {
                e.write(Write::recipe("Edit recipe", r));
            }
        }
        out.entries.push(e);
    }
    out.empty = "No environment recipes in this project.";
}
fn environments(server: &Server, out: &mut Report) {
    let v = out.get(server, "Worker environments", "/api/worker-environments");
    out.card("Engine", display(&v["engine"]));
    out.card("Environments", list(&v, "environments").len());
    out.card(
        "Ready",
        list(&v, "environments")
            .iter()
            .filter(|e| e["state"] == "ready")
            .count(),
    );
    out.tool("Workers", Action::View(View::Servers));
    out.tool("Host resources", Action::View(View::Hosts));
    for env in list(&v, "environments") {
        let mut e = Entry::new(
            format!("{} · {}", display(&env["id"]), display(&env["image"])),
            format!(
                "{} · {} · {} CPU · {} MiB",
                display(&env["ref"]),
                display(&env["phase"]),
                display(&env["cpu"]),
                display(&env["memoryMiB"])
            ),
            display(&env["state"]),
        );
        e.attention = matches!(e.status.as_str(), "failed" | "reconcile");
        if v["available"] == true {
            for op in operations::EnvironmentAction::targets(env) {
                let payload = if op == operations::EnvironmentAction::Register {
                    json!({})
                } else {
                    Value::Null
                };
                e.write(Write::post(op.label(), op.path(value(env, "id")), payload));
            }
        }
        out.entries.push(e);
    }
    out.empty = if v["available"] == false {
        "The environment engine is unavailable."
    } else {
        "No worker environments."
    };
}
fn trees(server: &Server, out: &mut Report, scope: Option<&Scope>) {
    out.tool("Select session", Action::Choose);
    let Some(scope) = scope.filter(|s| !s.project.is_empty() && s.project != "global") else {
        out.empty = "Select a session in a Git project to view worktrees.";
        return;
    };
    let v = out.get(
        server,
        "Worktrees",
        &format!("/api/worktree?{}", query("projectID", &scope.project)),
    );
    if v.is_null() {
        return;
    }
    out.write(
        Write::post(
            "New worktree",
            "/api/worktree",
            json!({"projectID":scope.project}),
        )
        .form(Form::Worktree),
    );
    out.write(Write::post(
        "Rescan",
        "/api/worktree/refresh",
        json!({"projectID":scope.project}),
    ));
    let dirs = array(&v);
    let projects = out.get(server, "Project directory", "/api/project");
    let root = array(&projects)
        .iter()
        .find(|p| p["id"] == scope.project)
        .map(|p| value(p, "canonical"))
        .filter(|v| !v.is_empty())
        .or_else(|| {
            dirs.iter()
                .find(|x| x["type"] == "root" || (x["strategy"].is_null() && x["type"].is_null()))
                .map(|x| value(x, "directory"))
        })
        .unwrap_or("");
    out.card("Checkouts", dirs.len());
    for entry in dirs {
        let path = entry.as_str().unwrap_or_else(|| value(entry, "directory"));
        if path.is_empty() {
            continue;
        }
        let managed = entry["strategy"].is_string() || entry["type"] == "worktree";
        let mut e = Entry::new(
            clean(path),
            &scope.title,
            if path == root {
                "Root"
            } else if managed {
                "Managed"
            } else {
                "Checkout"
            },
        );
        e.action("New session", Action::Draft(path.into()));
        if !root.is_empty() && root != path {
            e.write(Write::post(
                "Inspect",
                "/api/worktree/inspect",
                json!({"projectID":scope.project,"directory":path,"target":root}),
            ));
        }
        out.entries.push(e);
    }
    let archives = out.get(
        server,
        "Worktree archives",
        &format!(
            "/api/worktree/archives?{}",
            query("projectID", &scope.project)
        ),
    );
    out.card("Archives", array(&archives).len());
    for row in array(&archives) {
        let mut e = Entry::new(
            format!("Archive · {}", display(&row["head"])),
            format!(
                "{} · {}",
                display(&row["createdAt"]),
                display(&row["reference"])
            ),
            "Archived",
        );
        if let Some(body) = tools::restore(&scope.project, root, row) {
            e.write(Write::post("Restore", "/api/worktree", body));
        }
        out.entries.push(e);
    }
    out.empty = "No checkouts or archives found.";
}

pub(super) fn review(result: &Value, request: &Write, scope: Option<&Scope>) -> Report {
    let mut report = Report::default();
    report.tool("All worktrees", Action::View(View::Worktrees));
    let v = result.get("data").unwrap_or(result);
    let path = value(v, "directory");
    let target = value(v, "target");
    let Some(scope) = scope.filter(|s| {
        request.payload.as_ref().is_some_and(|p| {
            p["projectID"] == s.project
                && p["directory"] == path
                && p["target"] == target
                && !target.is_empty()
                && !path.is_empty()
                && target != path
        })
    }) else {
        report.errors.push("Worktree inspection");
        return report;
    };
    let head = value(v, "head");
    let target_head = value(v, "targetHead");
    let mut item = Entry::new(
        clean(path),
        format!(
            "{} → {} · {}",
            clean(head),
            clean(target),
            clean(target_head)
        ),
        if v["dirty"] == true {
            "Uncommitted changes"
        } else if v["targetDirty"] == true {
            "Target has changes"
        } else {
            "Review"
        },
    );
    if v["managed"] == true {
        if v["dirty"] == true {
            item.write(
                Write::post(
                    "Checkpoint",
                    "/api/worktree/checkpoint",
                    json!({"projectID":scope.project,"directory":path}),
                )
                .form(Form::Checkpoint),
            );
        } else if v["dirty"] == false && !head.is_empty() {
            if v["targetDirty"] == false && !target_head.is_empty() {
                item.write(Write::post("Integrate","/api/worktree/integrate",json!({"projectID":scope.project,"directory":path,"target":target,"head":head,"targetHead":target_head})));
            }
            if scope.dir != path {
                item.write(Write::post(
                    "Archive",
                    "/api/worktree/archive",
                    json!({"projectID":scope.project,"directory":path,"head":head}),
                ));
                item.write(Write::remove(
                    "Remove",
                    "/api/worktree",
                    json!({"projectID":scope.project,"directory":path,"force":false}),
                ));
            }
        }
    }
    report.entries.push(item);
    for key in ["status", "diff"] {
        let lines = value(v, key).lines();
        for (i, line) in lines.take(400).enumerate() {
            report
                .entries
                .push(Entry::new(clean(line), format!("{key} · {}", i + 1), ""));
        }
    }
    if v["truncated"] == true || value(v, "diff").lines().count() > 400 {
        report.errors.push("Full diff (preview truncated)");
    }
    for e in &mut report.entries {
        e.index = format!("{} {} {}", e.title, e.detail, e.status).to_lowercase();
    }
    report
}
fn plan_review(server: &Server, out: &mut Report, id: &str) {
    out.tool("All workers", Action::View(View::Servers));
    if !operations::id_ok(id) {
        return;
    }
    let path = format!("/api/workers/plans/{id}");
    let mut p = out.get(server, "Task Planner", &path);
    if p["id"] != id {
        return;
    }
    out.card("Tasks", list(&p, "tasks").len());
    out.card("Workers", list(&p, "workers").len());
    out.card("Revision", display(&p["revision"]));
    out.card("Conflicts", list(&p, "conflicts").len());
    let mut review = Entry::new(
        "Task Planner",
        plans::confirmation(&p),
        display(&p["state"]),
    );
    for (label, body) in plans::actions(&p) {
        review.write(Write::post(label, path.clone(), body));
    }
    out.entries.push(review);
    out.entries
        .push(Entry::new(value(&p, "prompt"), value(&p, "summary"), ""));
    for decision in plans::strategy(&p) {
        out.entries.push(Entry::new(decision, "", ""));
    }
    for (title, detail, state) in plans::steps(&p) {
        out.entries.push(Entry::new(title, detail, state));
    }
    for file in list(&p, "conflicts") {
        out.entries
            .push(Entry::new("Conflict", display(file), "Review"));
    }
    out.plan_idle = !matches!(value(&p, "state"), "planning" | "running" | "verifying");
    if let Some(check) = p["verification"].as_str() {
        out.entries.push(Entry::new("Checks", check, ""));
    }
    if let Value::String(diff) = p["changes"].take() {
        out.patch = Some((diff, plans::Pages::default()));
    }
}
fn workers(server: &Server, out: &mut Report, scope: Option<&Scope>) {
    let v = out.get(server, "Workers", "/api/workers");
    out.tool("Connections", Action::Servers);
    out.tool("Host resources", Action::View(View::Hosts));
    out.tool("Inbox", Action::View(View::Inbox));
    if v["available"] == true {
        out.write(
            Write::post("Add local worker", "/api/workers/local", json!({})).form(Form::Register),
        );
        let ids = list(&v, "workers")
            .iter()
            .filter_map(|s| s["worker"]["id"].as_str())
            .filter(|id| valid_id(id))
            .collect::<Vec<_>>();
        if !ids.is_empty() {
            out.write(
                Write::post(
                    "Submit batch",
                    "/api/workers/batches",
                    json!({"workers":ids}),
                )
                .form(Form::Batch),
            );
            if ids.len() >= 2 {
                out.write(Write::post("Task Planner","/api/workers/plans",json!({"workers":ids,"directory":scope.map(|s|s.dir.as_str()).unwrap_or_default()})).form(Form::Plan));
            }
        }
    }
    out.card("Workers", list(&v, "workers").len());
    out.card(
        "Online",
        list(&v, "workers")
            .iter()
            .filter(|w| w["connection"] == "online")
            .count(),
    );
    out.card("Batches", list(&v, "batches").len());
    for status in list(&v, "workers") {
        let worker = &status["worker"];
        let id = value(worker, "id");
        let mut e = Entry::new(
            first(worker, &["name", "id"]),
            format!(
                "{} · {} · {} ms",
                id,
                display(&status["platform"]),
                display(&status["latencyMs"])
            ),
            display(&status["connection"]),
        );
        e.attention = status["connection"] != "online";
        if valid_id(id) {
            e.write(Write::post(
                "Probe",
                format!("/api/workers/{id}/probe"),
                Value::Null,
            ));
            e.write(Write::remove(
                "Remove",
                format!("/api/workers/{id}"),
                Value::Null,
            ));
            if operations::id_ok(id) {
                e.action("Memory", Action::Memory(Some(id.into())));
            }
        }
        out.entries.push(e);
    }
    if v["available"] == true {
        let plans = out.get(server, "Task Planner", "/api/workers/plans");
        for p in plans.as_array().into_iter().flatten() {
            let id = value(p, "id");
            if !operations::id_ok(id) {
                continue;
            }
            let mut e = Entry::new(
                format!("Plan · {}", value(p, "prompt")),
                plans::caption(p),
                value(p, "state"),
            );
            e.attention = matches!(value(p, "state"), "failed" | "review" | "conflict");
            e.action("Open plan", Action::Plan(id.to_owned()));
            out.entries.push(e);
        }
    }
    for batch in list(&v, "batches") {
        let failed = batch["error"].is_string();
        let mut e = Entry::new(
            format!("Batch · {}", display(&batch["id"])),
            display(&batch["createdAt"]),
            if failed {
                "Error"
            } else if batch["observing"] == true {
                "Observing"
            } else {
                "Recorded"
            },
        );
        e.attention = failed;
        out.entries.push(e);
        let batch_id = value(batch, "id");
        for task in list(&batch["report"], "tasks") {
            let id = value(task, "id");
            let state = value(task, "state");
            let assigned = !value(task, "sessionID").is_empty();
            let mut item = Entry::new(
                format!("{} · {}", clean(batch_id), clean(id)),
                format!(
                    "{} · {}",
                    first(task, &["worker", "directory"]),
                    first(
                        task,
                        &["queueReason", "recoveryReason", "detail", "sessionID"]
                    )
                ),
                clean(state),
            );
            item.attention = matches!(state, "waiting" | "unknown" | "failed");
            if v["available"] == true && valid_id(batch_id) && valid_id(id) {
                let path = format!("/api/workers/batches/{batch_id}");
                match state {
                    "queued" if !assigned => item.write(Write::post(
                        "Cancel queued",
                        format!("{path}/control"),
                        json!({"kind":"cancel","task":id}),
                    )),
                    "running" | "waiting" if assigned => {
                        for (label, delivery) in [("Steer", "steer"), ("Queue", "queue")] {
                            item.write(Write::post(label,format!("{path}/control"),json!({"kind":"prompt","task":id,"id":format!("msg_{}",nonce()),"delivery":delivery})).form(Form::Message));
                        }
                        item.write(Write::post(
                            "Interrupt",
                            format!("{path}/control"),
                            json!({"kind":"interrupt","task":id}),
                        ));
                        item.action("Inbox", Action::View(View::Inbox));
                    }
                    "unknown" | "dispatching" if batch["observing"] == false => item.write(
                        Write::post("Recover", format!("{path}/recover"), json!({"task":id})),
                    ),
                    "succeeded" | "failed" | "interrupted" if assigned => item.write(Write::post(
                        "Review patch",
                        format!("{path}/collect"),
                        json!({"task":id}),
                    )),
                    _ => {}
                }
            }
            out.entries.push(item);
        }
    }
    out.empty = if v["available"] == false {
        "Worker service unavailable."
    } else {
        "No registered workers or batches."
    };
}
pub(super) fn artifact(result: &Value, request: &Write) -> Report {
    let mut out = Report::default();
    out.tool("All batches", Action::View(View::Servers));
    let v = result.get("data").unwrap_or(result);
    if !request
        .payload
        .as_ref()
        .is_some_and(|p| p["task"] == v["task"]["id"])
        || !v["patch"].is_string()
    {
        out.errors.push("Task patch");
        return out;
    }
    out.card("Files", list(v, "files").len());
    out.empty = "No changes in the collected patch.";
    let patch = value(v, "patch");
    for (i, line) in patch.lines().take(400).enumerate() {
        let mut item = Entry::new(
            clean(line),
            format!("{} · Line {}", display(&v["task"]["id"]), i + 1),
            "",
        );
        item.index = item.title.to_lowercase();
        out.entries.push(item);
    }
    if patch.lines().nth(400).is_some() {
        out.errors.push("Full patch (preview truncated)");
    }
    out
}
fn hosts(server: &Server, out: &mut Report) {
    let v = out.get(server, "Host resources", "/api/resources");
    let sys = out.get(server, "Service", "/api/system");
    let perf = out.get(server, "Performance", "/api/performance");
    out.sample = Some(history::Sample::from_service(&v, &sys));
    out.card("Host CPU", percent(&v["cpu"]["utilization"]));
    out.card("Free memory", mib(&v["memory"]["freeBytes"]));
    out.card("Total memory", mib(&v["memory"]["totalBytes"]));
    out.card("Server RSS", mib(&sys["memory"]));
    if !sys.is_null() {
        out.entries.push(Entry::new(
            format!(
                "Redcode {} · {}",
                display(&sys["version"]),
                display(&sys["platform"])
            ),
            format!(
                "{} cores · {} clients · {} active executions",
                display(&v["cpu"]["count"]),
                display(&sys["clients"]["total"]),
                display(&sys["activity"]["activeExecutions"])
            ),
            format!("PID {}", display(&sys["pid"])),
        ));
    }
    for p in list(&perf, "providers") {
        out.entries.push(Entry::new(
            display(&p["providerID"]),
            format!(
                "{} requests · {} errors",
                display(&p["requests"]),
                display(&p["errors"])
            ),
            "Provider",
        ));
    }
    out.tool("Memory", Action::View(View::Memory));
    out.tool("Workers", Action::View(View::Servers));
}
fn memory(server: &Server, out: &mut Report, worker: Option<&str>) {
    let Some(base) = tools::memory_path(worker) else {
        out.errors.push("Invalid memory target");
        return;
    };
    let v = out.get(server, "Process memory", &base);
    let captures = out.get(server, "Captures", &format!("{base}/captures"));
    out.card("Target", worker.unwrap_or("Server"));
    out.card("Processes", list(&v, "entries").len());
    out.card("Captures", array(&captures).len());
    if captures.is_array() {
        for op in tools::starts(worker, None) {
            out.write(Write::capture(op, ""));
        }
    }
    if worker.is_some() {
        out.tool("Server memory", Action::Memory(None));
    }
    out.tool("Workers", Action::View(View::Servers));
    for c in array(&captures) {
        let id = value(c, "id");
        let kind = value(c, "kind");
        let target = c["target"]["pid"]
            .as_u64()
            .map(|pid| format!("PID {pid}"))
            .unwrap_or_else(|| worker.unwrap_or("Server").to_owned());
        let mut e = Entry::new(
            format!("{kind} · {id}"),
            format!("{target} · {}", mib(&c["size"])),
            display(&c["state"]),
        );
        for op in tools::controls(worker, c) {
            e.write(Write::capture(op, kind));
        }
        out.entries.push(e);
    }
    for process in list(&v, "entries") {
        let mut e = Entry::new(
            first(process, &["title", "id"]),
            format!(
                "{} · PID {}",
                display(&process["kind"]),
                display(&process["pid"])
            ),
            if process["residentBytes"].is_null() {
                display(&process["reason"])
            } else {
                mib(&process["residentBytes"])
            },
        );
        if captures.is_array() {
            for op in tools::starts(worker, Some(process)) {
                e.write(Write::capture(op, ""));
            }
        }
        out.entries.push(e);
    }
    out.empty = "No captures or tracked processes.";
}
