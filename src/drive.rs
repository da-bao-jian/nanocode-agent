//! Runs one swarm turn: build the runtime, start or reopen the coordinator, stream the
//! whole agent tree, take steering from stdin, and write the report.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use nanocode::agent::events::{AgentEvent, AgentEventKind};
use nanocode::{
    AgentStatus, AgentUpdate, Claude, ClaudeClient, ClaudeModel, Codex, Model, Nanocode, OpenAi,
    PromptRequest, Thinking,
};
use serde_json::{Value, json};

use crate::store::{self, RunMeta};
use crate::{Result, coordinator, git};

/// How this drive should start its turn.
pub enum Start {
    /// A new run: send the goal.
    Goal,
    /// Reopen the session and send a follow-up prompt.
    FollowUp(String),
    /// Reopen the session and rejoin the latest turn (resumes it if it was cut off).
    Rejoin,
}

pub async fn drive(mut meta: RunMeta, start: Start) -> Result<()> {
    let run_dir = meta.dir()?;
    let log_path = run_dir.join("events.jsonl");

    // 1. One runtime with both harnesses. A plain Tools::builder() carries only the Codex
    //    workspace tools; the hand set adds Claude's Bash, Read, Edit and Write, with its
    //    file tools confined to the worktree.
    let tools = nanocode::hand::tools_with(&meta.worktree, nanocode::hand::HandFiles::Confined)?
        .into_builder()
        .web_search(meta.web)
        .image_generation(false)
        .build()?;
    let mut builder = Nanocode::builder().claude(claude_client()?);
    // Without a Codex login (for example an orb on a ChatGPT plan with no access token),
    // the run uses Claude only; start_run already moved the workers to Claude.
    if codex_login_available() {
        builder = builder.openai(codex_client()?);
    }
    let runtime = builder
        .tools(tools)
        .without_cua()
        .workspace(&meta.worktree)
        .max_subagents(meta.max_subagents)
        .thinking(parse_thinking(&meta.thinking)?)
        .build_async()
        .await?;
    let mut updates = runtime
        .take_subagent_updates()
        .ok_or("subagents are off in this runtime")?;

    // 2. Start the coordinator, or reopen it from the journal.
    let (agent, mut events) = match &meta.session_id {
        Some(id) => runtime.open_session(id).await?,
        None => spawn_coordinator(&runtime, &meta).await?,
    };
    meta.session_id = Some(agent.session_id().to_owned());

    let (request_id, prompt) = match start {
        Start::Goal => ("goal".to_owned(), meta.goal.clone()),
        Start::FollowUp(text) => (format!("turn-{}", meta.turns + 1), text),
        Start::Rejoin => meta
            .last_request
            .clone()
            .ok_or("this run has no turn to rejoin; pass a prompt instead")?,
    };
    if !matches!(&meta.last_request, Some((id, _)) if *id == request_id) {
        meta.turns += 1;
    }
    meta.last_request = Some((request_id.clone(), prompt.clone()));
    meta.status = "running".into();
    meta.save()?;

    eprintln!(
        "{}",
        dim(&format!(
            "run {}  ·  session {}\nworktree {}  ·  branch {}\ntype a message to steer · /status · /stop (run stays resumable)",
            meta.id,
            agent.session_id(),
            meta.worktree.display(),
            meta.branch
        ))
    );

    // 3. Run the turn and watch the whole tree.
    //
    // The coordinator may end a turn while workers still run. nanocode then starts a new
    // coordinator turn when their results arrive. So the run ends only when the coordinator
    // is idle and no worker is active, not when the first turn returns.
    let started = Instant::now();
    let session_id = agent.session_id().to_owned();
    let mut view = View::default();
    if let Some(control) = runtime.subagents() {
        // On resume, show the workers that the journal restored.
        for entry in control.agents(&session_id).await.unwrap_or_default() {
            view.restore(
                entry.agent_id,
                &entry.role,
                &entry.task,
                &entry.status,
                entry.model.as_ref().map(ToString::to_string),
            );
        }
    }
    let turn = agent
        .prompt(PromptRequest::new(prompt).request_id(request_id))
        .await?;
    let control = turn.control();
    let mut result: std::pin::Pin<Box<dyn Future<Output = TurnOutcome> + Send>> =
        Box::pin(turn.result());
    let mut first_turn_open = true;
    let mut ctrl_c = std::pin::pin!(nanocode_executor::signal::ctrl_c());
    // `kill` and `timeout` send SIGTERM: stop the same clean way as Ctrl-C.
    let mut terminate = nanocode_executor::signal::unix::signal(
        nanocode_executor::signal::unix::SignalKind::terminate(),
    )?;
    let mut input = stdin_lines();
    let mut steers = 0u32;
    let mut idle_checks = 0u32;
    let mut failure: Option<String> = None;
    let mut wrap_up_sent = false;

    let stopped = loop {
        let tick = nanocode_executor::sleep(std::time::Duration::from_secs(2));
        nanocode_sync::select! {
            Some(event) = events.recv() => {
                log(&log_path, json!({"src": "root", "kind": event.kind, "payload": event.payload}));
                view.root_event(&event);
                idle_checks = 0;
            }
            Some(scoped) = updates.recv() => {
                view.update(&log_path, scoped.update);
                idle_checks = 0;
            }
            Some(line) = input.recv() => match line.trim() {
                "" => {}
                "/status" => view.status(started),
                "/stop" => break true,
                text => {
                    log(&log_path, json!({"src": "user", "steer": text}));
                    steers += 1;
                    send(&agent, &control, first_turn_open, &meta, steers, text, &mut view).await;
                    idle_checks = 0;
                }
            },
            _ = &mut ctrl_c => break true,
            _ = terminate.recv() => break true,
            done = &mut result => {
                first_turn_open = false;
                result = Box::pin(std::future::pending());
                if let Err(error) = done {
                    failure = Some(error.to_string());
                    view.note(&format!("turn failed: {error}"));
                }
            }
            _ = tick => {
                // Limits: ask for a wrap-up at the limit, stop (resumable) at 1.25x.
                if let Some(reason) = over_limit(&meta, &view, started, 1.0) {
                    if over_limit(&meta, &view, started, 1.25).is_some() {
                        view.note(&format!("hard limit passed ({reason}); stopping"));
                        break true;
                    }
                    if !wrap_up_sent {
                        wrap_up_sent = true;
                        steers += 1;
                        let text = format!(
                            "Limit reached ({reason}). Stop spawning new workers. Wait for the \
running workers, commit the verified work, and end now with the final report."
                        );
                        log(&log_path, json!({"src": "swarm", "type": "limit", "reason": reason}));
                        send(&agent, &control, first_turn_open, &meta, steers, &text, &mut view).await;
                    }
                }
                if first_turn_open || view.root_busy {
                    idle_checks = 0;
                } else {
                    let active = match runtime.subagents() {
                        Some(control) => control
                            .agents(&session_id)
                            .await
                            .map(|agents| agents.iter().filter(|a| a.status.is_active()).count())
                            .unwrap_or(0),
                        None => 0,
                    };
                    idle_checks = if active == 0 { idle_checks + 1 } else { 0 };
                    // Two quiet checks in a row: no coordinator turn and no worker left.
                    if idle_checks >= 2 {
                        break false;
                    }
                }
            }
        }
    };
    while let Some(event) = events.try_recv() {
        view.root_event(&event);
    }

    // 4. Record the outcome. Stopping keeps pending turns and interrupted workers in the
    //    journal, so `swarm resume` continues them.
    meta.status = match (stopped, &failure) {
        (true, _) => "stopped",
        (false, Some(_)) => "failed",
        (false, None) => "done",
    }
    .into();
    if stopped {
        view.note(&format!("stopping. resume with: swarm resume {}", meta.id));
    } else if !view.streamed {
        println!("{}", view.answer);
    }
    agent.flush().await?;
    runtime.shutdown().await?;
    meta.save()?;

    if !stopped {
        let message = match &failure {
            Some(error) if view.answer.is_empty() => format!("Turn failed: {error}"),
            _ => view.answer.clone(),
        };
        let report = write_report(&meta, &run_dir, &message, &view, started)?;
        eprintln!("\n{}", dim(&format!("cost ${:.2} · report: {}", view.cost_usd, report.display())));
    }
    Ok(())
}

type TurnOutcome = std::result::Result<nanocode::TurnResult, nanocode::NanocodeError>;

/// Send a message to the coordinator: steer the first turn while it runs, otherwise
/// queue it as a new turn.
async fn send(
    agent: &nanocode::Agent,
    control: &nanocode::TurnControl,
    first_turn_open: bool,
    meta: &RunMeta,
    n: u32,
    text: &str,
    view: &mut View,
) {
    let sent = if first_turn_open {
        control.steer(text).await.map(|_| ())
    } else {
        let request = PromptRequest::new(text).request_id(format!(
            "{}-steer-{n}",
            meta.last_request.as_ref().map_or("turn", |(id, _)| id.as_str())
        ));
        agent.prompt(request).await.map(drop)
    };
    match sent {
        Ok(()) => view.note(&format!("» sent: {}", first_line(text, 100))),
        Err(error) => view.note(&format!("could not send: {error}")),
    }
}

/// Which limit, if any, this drive has passed at `factor` times its value.
fn over_limit(meta: &RunMeta, view: &View, started: Instant, factor: f64) -> Option<String> {
    if let Some(max) = meta.max_cost_usd
        && view.cost_usd >= max * factor
    {
        return Some(format!("cost ${:.2} of ${max:.2}", view.cost_usd));
    }
    if let Some(max) = meta.max_minutes {
        let minutes = started.elapsed().as_secs_f64() / 60.0;
        if minutes >= max as f64 * factor {
            return Some(format!("{minutes:.0} of {max} minutes"));
        }
    }
    None
}

async fn spawn_coordinator(
    runtime: &Nanocode,
    meta: &RunMeta,
) -> Result<(nanocode::Agent, nanocode::agent::AgentEvents)> {
    let instructions = coordinator::instructions(meta, &meta.dir()?);
    let thinking = parse_thinking(&meta.thinking)?;
    let (harness, model) = meta
        .coordinator
        .split_once(':')
        .ok_or("coordinator must look like claude:fable")?;
    Ok(match harness {
        "claude" => {
            runtime
                .spawn()
                .backend::<Claude>()
                .model(model.parse::<ClaudeModel>()?)
                .thinking(thinking)
                .instructions(instructions)
                .build()
                .await?
        }
        "codex" => {
            runtime
                .spawn()
                .backend::<Codex>()
                .model(model.parse::<Model>()?)
                .thinking(thinking)
                .instructions(instructions)
                .build()
                .await?
        }
        other => return Err(format!("unknown harness {other}").into()),
    })
}

/// A long-lived Claude subscription token from `claude setup-token`. It never refreshes, so
/// many machines (for example Amp orbs) can share it without logging each other out.
struct SetupToken(String);

impl nanocode::claude::ClaudeTokenSource for SetupToken {
    fn refresh(
        &self,
    ) -> nanocode::claude::ClaudeAuthFuture<
        '_,
        std::result::Result<nanocode::claude::ClaudeAccessToken, nanocode::claude::ClaudeAuthUnavailable>,
    > {
        // The token itself lasts a year; Anthropic rejects it once it expires.
        let expires = std::time::SystemTime::now() + std::time::Duration::from_secs(365 * 24 * 3600);
        let token = nanocode::claude::ClaudeAccessToken::new(&self.0, expires);
        Box::pin(async move { token })
    }
}

fn claude_client() -> Result<ClaudeClient> {
    if let Ok(token) = std::env::var("CLAUDE_CODE_OAUTH_TOKEN")
        && !token.trim().is_empty()
    {
        let auth = nanocode::claude::RefreshingClaudeAuth::new(
            std::sync::Arc::new(SetupToken(token.trim().to_owned())),
            std::time::Duration::from_secs(300),
        );
        return Ok(ClaudeClient::subscription(
            ClaudeClient::http_client(),
            std::sync::Arc::new(auth),
        ));
    }
    // The nanocode Claude login first, then the Claude Code login, then an API key.
    Ok(match std::env::var("ANTHROPIC_API_KEY") {
        Ok(key) if !key.is_empty() => ClaudeClient::subscription_or_key(&key)?,
        _ => ClaudeClient::default(),
    })
}

/// Whether any Codex login exists: an API key, an access token, or a login file.
pub fn codex_login_available() -> bool {
    let set = |name: &str| std::env::var(name).is_ok_and(|value| !value.trim().is_empty());
    if set("OPENAI_API_KEY") || set("CODEX_ACCESS_TOKEN") {
        return true;
    }
    let Ok(home) = store::home_dir() else {
        return false;
    };
    let nanocode_home = std::env::var_os("NANOCODE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".nanocode"));
    nanocode_home.join("auth.json").exists() || codex_home(&home).join("auth.json").exists()
}

fn codex_home(home: &Path) -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"))
}

/// A Codex CLI login passed in as `CODEX_AUTH_JSON`, the content of a `~/.codex/auth.json`.
/// This is how an Amp orb gets a ChatGPT-plan login: the variable is an Amp secret. Write it
/// to the Codex home when no login file is there, or when the variable holds a later refresh
/// than the file. A file this machine refreshed itself is newer and is kept.
pub fn seed_codex_login() -> Result<()> {
    let Ok(text) = std::env::var("CODEX_AUTH_JSON") else {
        return Ok(());
    };
    if text.trim().is_empty() {
        return Ok(());
    }
    // Never put the value in an error: it holds tokens.
    let incoming: Value =
        serde_json::from_str(&text).map_err(|_| "CODEX_AUTH_JSON is not valid JSON")?;
    if incoming.get("tokens").is_none() {
        return Err("CODEX_AUTH_JSON has no tokens; store the whole ~/.codex/auth.json".into());
    }
    let refreshed = |document: &Value| {
        document.get("last_refresh").and_then(Value::as_str).unwrap_or_default().to_owned()
    };
    let directory = codex_home(&store::home_dir()?);
    let path = directory.join("auth.json");
    if let Ok(current) = std::fs::read_to_string(&path)
        && let Ok(current) = serde_json::from_str::<Value>(&current)
        && refreshed(&current) >= refreshed(&incoming)
    {
        return Ok(());
    }
    use std::os::unix::fs::OpenOptionsExt as _;
    std::fs::create_dir_all(&directory)?;
    let temporary = directory.join("auth.json.swarm-seed");
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)?
        .write_all(text.trim().as_bytes())?;
    std::fs::rename(&temporary, &path)?;
    eprintln!("note: wrote the Codex login from CODEX_AUTH_JSON to {}", path.display());
    Ok(())
}

fn codex_client() -> Result<OpenAi> {
    if let Ok(key) = std::env::var("OPENAI_API_KEY")
        && !key.is_empty()
    {
        return Ok(OpenAi::new(key)?);
    }
    // A ChatGPT personal access token (`at-...`). It never refreshes, so it is safe to
    // share across machines such as Amp orbs.
    if let Ok(token) = std::env::var("CODEX_ACCESS_TOKEN")
        && !token.trim().is_empty()
    {
        return Ok(OpenAi::new(nanocode::codex::auth::chatgpt_access_token(
            token.trim().to_owned(),
        )?)?);
    }
    let home = store::home_dir()?;
    let nanocode_home = std::env::var_os("NANOCODE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".nanocode"));
    if nanocode_home.join("auth.json").exists() {
        return Ok(OpenAi::default());
    }
    // Share the Codex CLI login. nanocode locks this file and rereads it before a
    // refresh, the same way two Codex CLI processes share it.
    let shared = codex_home(&home).join("auth.json");
    if shared.exists() {
        return Ok(OpenAi::new(nanocode::codex::auth::load_chatgpt_auth(shared)?)?);
    }
    Err("no Codex login: run `codex login`, or set OPENAI_API_KEY".into())
}

pub fn parse_thinking(text: &str) -> Result<Thinking> {
    text.parse::<Thinking>()
        .map_err(|_| format!("unknown thinking level {text}").into())
}

/// Lines from stdin, read on a plain thread so they never block the executor.
fn stdin_lines() -> nanocode_sync::mpsc::UnboundedReceiver<String> {
    let (sender, receiver) = nanocode_sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match std::io::stdin().read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if sender.send(line.clone()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    receiver
}

fn log(path: &Path, mut value: Value) {
    if let Some(object) = value.as_object_mut() {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or_default();
        object.insert("t".into(), json!(ms));
    }
    store::append_line(path, &value.to_string());
}

fn dim(text: &str) -> String {
    format!("\x1b[2m{text}\x1b[0m")
}

struct Child {
    role: String,
    model: String,
    task: String,
    status: String,
    tool_calls: u32,
}

/// What the terminal shows: the coordinator's answer on stdout, the tree on stderr.
#[derive(Default)]
struct View {
    children: BTreeMap<nanocode::AgentId, Child>,
    streamed: bool,
    at_line_start: bool,
    /// A coordinator turn is running.
    root_busy: bool,
    /// The text of the latest coordinator turn.
    answer: String,
    /// Estimated cost of every finished turn in the tree, coordinator and workers.
    cost_usd: f64,
}

impl View {
    fn restore(
        &mut self,
        id: nanocode::AgentId,
        role: &str,
        task: &str,
        status: &AgentStatus,
        model: Option<String>,
    ) {
        let status = match status {
            AgentStatus::Completed { .. } => "completed".to_owned(),
            AgentStatus::Failed { .. } => "failed".to_owned(),
            other if other.is_active() => "running".to_owned(),
            other => format!("{other:?}").to_lowercase(),
        };
        self.note(&format!("= [{id}] {role}: {status} (restored)"));
        self.children.insert(
            id,
            Child {
                role: role.to_owned(),
                model: model.unwrap_or_else(|| "inherited".into()),
                task: task.to_owned(),
                status,
                tool_calls: 0,
            },
        );
    }

    fn root_event(&mut self, event: &AgentEvent) {
        let payload: Value = serde_json::from_str(event.payload.get()).unwrap_or_default();
        match event.kind {
            AgentEventKind::RunStarted => {
                self.root_busy = true;
                self.answer.clear();
            }
            AgentEventKind::RunCompleted | AgentEventKind::RunFailed => {
                self.root_busy = false;
                self.cost_usd += payload["cost_usd"].as_f64().unwrap_or_default();
            }
            AgentEventKind::AssistantDelta => {
                let text = payload["text"].as_str().unwrap_or_default();
                if !text.is_empty() {
                    print!("{text}");
                    let _ = std::io::stdout().flush();
                    self.streamed = true;
                    self.at_line_start = text.ends_with('\n');
                    self.answer.push_str(text);
                }
            }
            AgentEventKind::AssistantMessage if self.answer.is_empty() => {
                let text = payload["text"].as_str().unwrap_or_default();
                if !text.is_empty() {
                    println!("{text}");
                    self.streamed = true;
                    self.at_line_start = true;
                    self.answer.push_str(text);
                }
            }
            AgentEventKind::ToolCall => {
                let tool = payload["tool"].as_str().unwrap_or("tool");
                self.note(&format!("· {tool}"));
            }
            AgentEventKind::RunError if payload["observational"] == true => {
                self.note(&format!(
                    "warning: {}",
                    payload["error"].as_str().unwrap_or_default()
                ));
            }
            _ => {}
        }
    }

    fn update(&mut self, log_path: &Path, update: AgentUpdate) {
        match update {
            AgentUpdate::Added(agent) => {
                let model = agent
                    .model
                    .as_ref()
                    .map_or_else(|| "inherited".to_owned(), |model| model.to_string());
                log(
                    log_path,
                    json!({"src": "swarm", "type": "added", "id": agent.id.to_string(),
                        "parent": agent.parent.map(|p| p.to_string()), "role": agent.role,
                        "model": model, "task": agent.task}),
                );
                self.note(&format!(
                    "+ [{}] {} ({model}): {}",
                    agent.id,
                    agent.role,
                    first_line(&agent.task, 90)
                ));
                self.children.insert(
                    agent.id,
                    Child {
                        role: agent.role,
                        model,
                        task: agent.task,
                        status: "running".into(),
                        tool_calls: 0,
                    },
                );
            }
            AgentUpdate::Event { id, event, .. } => match event.kind {
                AgentEventKind::ToolCall => {
                    log(
                        log_path,
                        json!({"src": "swarm", "type": "event", "id": id.to_string(),
                            "kind": event.kind, "payload": event.payload}),
                    );
                    if let Some(child) = self.children.get_mut(&id) {
                        child.tool_calls += 1;
                    }
                }
                AgentEventKind::RunCompleted | AgentEventKind::RunFailed => {
                    let payload: Value =
                        serde_json::from_str(event.payload.get()).unwrap_or_default();
                    let cost = payload["cost_usd"].as_f64().unwrap_or_default();
                    self.cost_usd += cost;
                    log(
                        log_path,
                        json!({"src": "swarm", "type": "run_end", "id": id.to_string(),
                            "kind": event.kind, "cost_usd": cost}),
                    );
                }
                _ => {}
            },
            AgentUpdate::Completion { id, status, .. } => {
                let (mark, text) = match &status {
                    AgentStatus::Completed { output } => {
                        let summary = output["summary"]
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| output.to_string());
                        ("✓", first_line(&summary, 110))
                    }
                    AgentStatus::Failed { error } => ("✗", first_line(error, 110)),
                    other => ("•", format!("{other:?}")),
                };
                log(
                    log_path,
                    json!({"src": "swarm", "type": "completion", "id": id.to_string(),
                        "status": format!("{status:?}")}),
                );
                let role = self
                    .children
                    .get(&id)
                    .map_or("agent", |child| child.role.as_str())
                    .to_owned();
                self.note(&format!("{mark} [{id}] {role}: {text}"));
                if let Some(child) = self.children.get_mut(&id) {
                    child.status = match status {
                        AgentStatus::Completed { .. } => "completed".into(),
                        AgentStatus::Failed { .. } => "failed".into(),
                        other => format!("{other:?}").to_lowercase(),
                    };
                }
            }
            AgentUpdate::Status { .. } | AgentUpdate::Message(_) => {}
        }
    }

    fn status(&mut self, started: Instant) {
        let running = self.children.values().filter(|c| c.status == "running").count();
        self.note(&format!(
            "{} workers ({} running) · coordinator {} · {}s · ${:.2} so far",
            self.children.len(),
            running,
            if self.root_busy { "working" } else { "waiting" },
            started.elapsed().as_secs(),
            self.cost_usd
        ));
        let lines: Vec<String> = self
            .children
            .iter()
            .map(|(id, c)| {
                format!(
                    "  [{id}] {:<10} {:<22} {:>3} tools  {}",
                    c.status,
                    c.model,
                    c.tool_calls,
                    c.role
                )
            })
            .collect();
        for line in lines {
            eprintln!("{}", dim(&line));
        }
    }

    /// Print a status line on stderr, on its own line.
    fn note(&mut self, text: &str) {
        if self.streamed && !self.at_line_start {
            println!();
            self.at_line_start = true;
        }
        eprintln!("{}", dim(text));
    }
}

fn first_line(text: &str, max: usize) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
    if line.chars().count() > max {
        format!("{}…", line.chars().take(max).collect::<String>())
    } else {
        line.to_owned()
    }
}

fn write_report(
    meta: &RunMeta,
    run_dir: &Path,
    final_message: &str,
    view: &View,
    started: Instant,
) -> Result<PathBuf> {
    let mut report = format!(
        "# Swarm run {id}\n\n- Goal: {goal}\n- Status: {status}\n- Branch: `{branch}` (base `{base}`)\n\
- Worktree: `{worktree}`\n- Coordinator: {coord} · workers: {workers}\n- This drive: {secs}s, \
estimated cost ${cost:.2} (coordinator and workers)\n",
        id = meta.id,
        goal = meta.goal,
        status = meta.status,
        branch = meta.branch,
        base = meta.base,
        worktree = meta.worktree.display(),
        coord = meta.coordinator,
        workers = meta
            .workers
            .iter()
            .map(|w| format!("{}:{}", w.harness, w.model))
            .collect::<Vec<_>>()
            .join(", "),
        secs = started.elapsed().as_secs(),
        cost = view.cost_usd,
    );
    report.push_str("\n## Workers\n\n| ID | Role | Model | Status | Tool calls | Task |\n|---|---|---|---|---|---|\n");
    for (id, child) in &view.children {
        report.push_str(&format!(
            "| {id} | {} | {} | {} | {} | {} |\n",
            child.role,
            child.model,
            child.status,
            child.tool_calls,
            first_line(&child.task, 120).replace('|', "\\|")
        ));
    }
    report.push_str("\n## Git\n\n```\n");
    report.push_str(&git::summary(&meta.worktree, &meta.base));
    report.push_str("```\n\n## Coordinator report\n\n");
    report.push_str(final_message);
    report.push('\n');
    let path = run_dir.join(format!("report-{}.md", meta.turns));
    std::fs::write(&path, report)?;
    Ok(path)
}
