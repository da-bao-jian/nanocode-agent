//! Run records: one folder per run under `~/.swarm/runs/<id>`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::Result;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Worker {
    /// nanocode harness family: "codex" or "claude".
    pub harness: String,
    /// Full model identifier, for example "gpt-6.2-astra".
    pub model: String,
}

/// What a run produces. It picks the coordinator's standing instructions.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Workers write code; the coordinator reviews, measures and commits.
    #[default]
    Code,
    /// Workers research and review; the coordinator edits the document.
    Document,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RunMeta {
    pub id: String,
    pub created: String,
    pub goal: String,
    pub repo: PathBuf,
    pub git_dir: PathBuf,
    pub worktree: PathBuf,
    pub branch: String,
    pub base: String,
    pub in_place: bool,
    pub coordinator: String,
    pub workers: Vec<Worker>,
    pub max_subagents: usize,
    pub thinking: String,
    pub web: bool,
    pub sandbox: bool,
    pub allow_write: Vec<PathBuf>,
    pub session_id: Option<String>,
    /// Request ID and prompt of the latest turn, so a resume can rejoin it.
    pub last_request: Option<(String, String)>,
    pub turns: u32,
    pub status: String,
    /// Spend limit in USD for one drive (coordinator and workers together).
    #[serde(default)]
    pub max_cost_usd: Option<f64>,
    /// Wall-clock limit in minutes for one drive.
    #[serde(default)]
    pub max_minutes: Option<u64>,
    /// Runs recorded before document runs existed are code runs.
    #[serde(default)]
    pub kind: Kind,
}

pub fn swarm_home() -> Result<PathBuf> {
    if let Some(home) = std::env::var_os("SWARM_HOME") {
        return Ok(PathBuf::from(home));
    }
    Ok(home_dir()?.join(".swarm"))
}

pub fn home_dir() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".into())
}

pub fn runs_dir() -> Result<PathBuf> {
    Ok(swarm_home()?.join("runs"))
}

pub fn run_dir(id: &str) -> Result<PathBuf> {
    Ok(runs_dir()?.join(id))
}

impl RunMeta {
    pub fn dir(&self) -> Result<PathBuf> {
        run_dir(&self.id)
    }

    pub fn load(id: &str) -> Result<Self> {
        let path = run_dir(id)?.join("run.json");
        let body = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        Ok(serde_json::from_str(&body)?)
    }

    pub fn save(&self) -> Result<()> {
        let dir = self.dir()?;
        std::fs::create_dir_all(&dir)?;
        let temp = dir.join("run.json.tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(temp, dir.join("run.json"))?;
        Ok(())
    }
}

/// All runs, newest first.
pub fn list() -> Result<Vec<RunMeta>> {
    let dir = runs_dir()?;
    let mut runs = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(runs);
    };
    for entry in entries.flatten() {
        if let Some(id) = entry.file_name().to_str()
            && let Ok(meta) = RunMeta::load(id)
        {
            runs.push(meta);
        }
    }
    runs.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(runs)
}

/// A sortable run ID such as `20261130-0142-make-the-matcher`.
pub fn new_run_id(goal: &str) -> String {
    let (date, time) = utc_now();
    let slug: String = goal
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(4)
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-");
    let slug: String = slug.chars().take(32).collect();
    let id = format!("{}-{}", date.replace('-', ""), time.replace(':', ""));
    if slug.is_empty() { id } else { format!("{id}-{slug}") }
}

/// Current UTC date (`YYYY-MM-DD`) and time (`HH:MM`).
pub fn utc_now() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default();
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days, after Howard Hinnant.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        format!("{year:04}-{month:02}-{day:02}"),
        format!("{:02}:{:02}", rem / 3_600, rem % 3_600 / 60),
    )
}

pub fn append_line(path: &Path, line: &str) {
    use std::io::Write as _;
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}
