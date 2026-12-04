//! `swarm`: ride a nanocode swarm on a git repo.
//!
//! Claude coordinates (plans, splits, reviews, measures, commits). Codex workers write the
//! code in parallel. Each run gets its own worktree and branch, a macOS sandbox, a durable
//! session you can resume, live steering from the terminal, and a report.

mod coordinator;
mod drive;
mod git;
mod recipes;
mod sandbox;
mod store;

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use nanocode::{ClaudeModel, Model};

use crate::drive::Start;
use crate::store::{Kind, RunMeta, Worker};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Parser)]
#[command(
    name = "swarm",
    about = "Ride a nanocode swarm: Claude coordinates, Codex workers build.",
    after_help = "Examples:\n  \
swarm run --repo ~/dev/app \"Make the order matcher 10x faster\"\n  \
swarm run --repo ~/dev/app --recipe dst \"the settlement engine in src/settle\"\n  \
swarm run --repo ~/dev/site --recipe fact-check \"content/essay.md\"\n  \
swarm resume 20261130-0142-make-the-order-matcher \"Also cover the cancel path\"\n  \
swarm runs"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Start a swarm on a repo
    Run(RunArgs),
    /// Reopen a run. With a prompt, send it as the next turn; without, rejoin the last turn
    Resume {
        run: String,
        prompt: Vec<String>,
        #[command(flatten)]
        limits: LimitArgs,
        #[command(flatten)]
        sandbox: SandboxArgs,
    },
    /// List runs, newest first
    Runs,
    /// List the prompt recipes from the swarm-riding article
    Recipes,
    /// Internal: run a prepared turn inside the sandbox
    #[command(name = "__drive", hide = true)]
    Drive {
        run: String,
        #[arg(long)]
        mode: String,
        #[arg(long)]
        prompt: Option<String>,
    },
}

#[derive(clap::Args)]
struct RunArgs {
    /// The goal. With --recipe, the target the recipe applies to
    #[arg(required = true)]
    goal: Vec<String>,
    /// Repository to work on
    #[arg(long, default_value = ".")]
    repo: PathBuf,
    /// Expand the goal with a recipe from `swarm recipes`
    #[arg(long)]
    recipe: Option<String>,
    /// Coordinator as harness:model
    #[arg(long, default_value = "claude:fable")]
    coordinator: String,
    /// Worker as harness:model. Repeat to offer several; the first is the default
    #[arg(long = "worker", default_values_t = vec!["codex:astra".to_owned()])]
    workers: Vec<String>,
    /// Most subagents running at the same time
    #[arg(long, default_value_t = 6)]
    max: usize,
    /// Default reasoning effort: low, medium, high, xhigh, max
    #[arg(long, default_value = "high")]
    thinking: String,
    /// Branch point for the run's worktree
    #[arg(long, default_value = "HEAD")]
    base: String,
    /// Work in the repo's current checkout instead of a new worktree
    #[arg(long)]
    in_place: bool,
    /// Turn on web search
    #[arg(long)]
    web: bool,
    /// A document run: workers research and review, the coordinator edits the text.
    /// The document recipes turn this on themselves
    #[arg(long)]
    doc: bool,
    #[command(flatten)]
    limits: LimitArgs,
    #[command(flatten)]
    sandbox: SandboxArgs,
}

#[derive(clap::Args)]
struct LimitArgs {
    /// Spend limit in USD. At the limit the coordinator is told to wrap up; at 1.25x the
    /// run stops (resumable)
    #[arg(long)]
    max_cost: Option<f64>,
    /// Time limit in minutes, with the same wrap-up and stop rules as --max-cost
    #[arg(long)]
    max_minutes: Option<u64>,
}

#[derive(clap::Args)]
struct SandboxArgs {
    /// Run without the macOS sandbox (workers get your full permissions)
    #[arg(long)]
    no_sandbox: bool,
    /// Extra folder the swarm may write to (repeatable)
    #[arg(long = "allow-write")]
    allow_write: Vec<PathBuf>,
    /// Extra folder the swarm may not read (repeatable)
    #[arg(long = "deny-read")]
    deny_read: Vec<PathBuf>,
}

fn main() -> std::process::ExitCode {
    // This binary is also the shell of every command the agents run: nanocode starts
    // `<this program> psh-shell ...` for each one, so serve that first.
    if let Some(code) = nanocode_psh::serve_if_requested(|arguments| psh::run_with(arguments, &[]))
    {
        return code;
    }
    if let Some(code) = nanocode_process::read_outputs_if_requested() {
        return code;
    }
    let chosen = nanocode_psh::shell().map(nanocode_home::shell::choose);
    if !matches!(chosen, Ok(Ok(()))) || nanocode_psh_embedded::embed().is_err() {
        eprintln!("error: failed to make psh the shell: {chosen:?}");
        return std::process::ExitCode::FAILURE;
    }

    match Cli::parse_from(std::env::args()).command.execute() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

impl Command {
    fn execute(self) -> Result<()> {
        match self {
            Command::Run(args) => start_run(args),
            Command::Resume { run, prompt, limits, sandbox } => {
                drive::seed_codex_login()?;
                let mut meta = RunMeta::load(&run)?;
                if limits.max_cost.is_some() {
                    meta.max_cost_usd = limits.max_cost;
                }
                if limits.max_minutes.is_some() {
                    meta.max_minutes = limits.max_minutes;
                }
                meta.allow_write.extend(sandbox.allow_write.iter().cloned());
                if sandbox.no_sandbox {
                    meta.sandbox = false;
                }
                meta.save()?;
                let prompt = prompt.join(" ");
                let (mode, prompt) = if prompt.trim().is_empty() {
                    ("rejoin", None)
                } else {
                    ("followup", Some(prompt))
                };
                launch(&meta, mode, prompt, &sandbox.deny_read)
            }
            Command::Runs => list_runs(),
            Command::Recipes => {
                for (kind, title) in [
                    (Kind::Code, "Code (workers write code)"),
                    (Kind::Document, "Documents (workers research and review)"),
                ] {
                    println!("{title}");
                    for recipe in recipes::RECIPES.iter().filter(|recipe| recipe.kind == kind) {
                        println!("  {:<15} {}", recipe.name, recipe.summary);
                    }
                    println!();
                }
                println!("Use: swarm run --recipe <name> \"<target>\"");
                println!("A document goal in your own words: swarm run --doc \"<goal>\"");
                Ok(())
            }
            Command::Drive { run, mode, prompt } => {
                let meta = RunMeta::load(&run)?;
                let start = match (mode.as_str(), prompt) {
                    ("goal", _) => Start::Goal,
                    ("followup", Some(text)) => Start::FollowUp(text),
                    ("rejoin", _) => Start::Rejoin,
                    _ => return Err("bad drive mode".into()),
                };
                block_on(drive::drive(meta, start))
            }
        }
    }
}

fn start_run(args: RunArgs) -> Result<()> {
    drive::seed_codex_login()?;
    let target = args.goal.join(" ");
    let recipe = match &args.recipe {
        Some(name) => Some(
            recipes::find(name)
                .ok_or_else(|| format!("unknown recipe {name}; see `swarm recipes`"))?,
        ),
        None => None,
    };
    let goal = recipe.map_or_else(|| target.clone(), |recipe| recipe.render(&target));
    let kind = match recipe {
        Some(recipe) if recipe.kind == Kind::Document => Kind::Document,
        _ if args.doc => Kind::Document,
        _ => Kind::Code,
    };
    let web = args.web || recipe.is_some_and(|recipe| recipe.web);
    if web && !args.web {
        eprintln!("note: this recipe opens cited sources, so web search is on");
    }
    let coordinator = normalize(&args.coordinator)?;
    let mut specs = args.workers;
    if !drive::codex_login_available() {
        // No Codex login here (for example an orb on a ChatGPT plan without access
        // tokens): fall back to Claude workers instead of failing.
        if specs == ["codex:astra"] {
            eprintln!("note: no Codex login; workers run on claude:opus instead of codex:astra");
            specs = vec!["claude:opus".to_owned()];
        }
        if coordinator.harness == "codex" || specs.iter().any(|spec| spec.starts_with("codex:")) {
            return Err("no Codex login: set CODEX_ACCESS_TOKEN or OPENAI_API_KEY, run \
                `codex login`, or use claude:* models"
                .into());
        }
    }
    let workers = specs
        .iter()
        .map(|spec| normalize(spec))
        .collect::<Result<Vec<_>>>()?;
    drive::parse_thinking(&args.thinking)?;

    let repo = git::open(&args.repo)?;
    // Pin the base to a commit, so "HEAD" keeps meaning the starting point.
    let base = git::git(&repo.top, &["rev-parse", "--verify", &format!("{}^{{commit}}", args.base)])?;
    let id = store::new_run_id(&goal);
    let (worktree, branch) = if args.in_place {
        let branch = git::git(&repo.top, &["branch", "--show-current"])?;
        if branch.is_empty() {
            return Err("--in-place needs a checked-out branch".into());
        }
        (repo.top.clone(), branch)
    } else {
        git::add_worktree(&repo, &id, &base)?
    };

    let (date, time) = store::utc_now();
    let meta = RunMeta {
        id,
        created: format!("{date}T{time}Z"),
        goal,
        repo: repo.top.clone(),
        git_dir: repo.git_dir.clone(),
        worktree,
        branch,
        base,
        in_place: args.in_place,
        coordinator: format!("{}:{}", coordinator.harness, coordinator.model),
        workers,
        max_subagents: args.max.max(1),
        thinking: args.thinking,
        web,
        // Seatbelt is macOS only. Elsewhere (for example an Amp orb, which is already a
        // disposable machine) the run goes without it.
        sandbox: !args.sandbox.no_sandbox && cfg!(target_os = "macos"),
        allow_write: args.sandbox.allow_write,
        session_id: None,
        last_request: None,
        turns: 0,
        status: "new".into(),
        max_cost_usd: args.limits.max_cost,
        max_minutes: args.limits.max_minutes,
        kind,
    };
    meta.save()?;
    launch(&meta, "goal", None, &args.sandbox.deny_read)
}

/// Turn `codex:astra` into `codex` + `gpt-6.2-astra`, checking the model exists.
fn normalize(spec: &str) -> Result<Worker> {
    let (harness, model) = spec
        .split_once(':')
        .ok_or_else(|| format!("{spec}: use harness:model, for example codex:astra"))?;
    let model = match harness {
        "codex" => model
            .parse::<Model>()
            .map_err(|_| format!("unknown Codex model {model}"))?
            .to_string(),
        "claude" => model
            .parse::<ClaudeModel>()
            .map_err(|_| format!("unknown Claude model {model}"))?
            .to_string(),
        other => return Err(format!("unknown harness {other}; use codex or claude").into()),
    };
    Ok(Worker {
        harness: harness.to_owned(),
        model,
    })
}

/// Run the turn, inside the sandbox unless it is off.
fn launch(meta: &RunMeta, mode: &str, prompt: Option<String>, deny_read: &[PathBuf]) -> Result<()> {
    let mut args = vec!["__drive".to_owned(), meta.id.clone(), "--mode".into(), mode.into()];
    if let Some(prompt) = &prompt {
        args.extend(["--prompt".to_owned(), prompt.clone()]);
    }
    let sandboxed = std::env::var_os("SWARM_SANDBOXED").is_some();
    if meta.sandbox && !sandboxed {
        if !std::path::Path::new(sandbox::SANDBOX_EXEC).exists() {
            return Err("sandbox-exec not found; pass --no-sandbox to run without it".into());
        }
        let profile = sandbox::profile(meta, &store::home_dir()?, &meta.dir()?, deny_read);
        std::fs::write(meta.dir()?.join("sandbox.sb"), &profile)?;
        sandbox::exec_sandboxed(&profile, &args)?;
        unreachable!();
    }
    if !meta.sandbox && cfg!(target_os = "macos") {
        eprintln!("warning: running without the sandbox; workers have your full permissions");
    } else if !meta.sandbox {
        eprintln!("note: no Seatbelt sandbox on this OS; the machine itself is the boundary");
    }
    Cli::parse_from(std::iter::once("swarm".to_owned()).chain(args))
        .command
        .execute()
}

fn block_on(future: impl Future<Output = Result<()>>) -> Result<()> {
    // nanocode runs on its own executor, not on Tokio.
    nanocode_executor::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(future)
}

fn list_runs() -> Result<()> {
    let runs = store::list()?;
    if runs.is_empty() {
        println!("no runs yet");
    }
    for run in runs {
        println!(
            "{:<44} {:<8} turns {:<2} {}",
            run.id,
            run.status,
            run.turns,
            run.repo.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
        );
    }
    Ok(())
}
