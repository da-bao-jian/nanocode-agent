//! Git helpers: each run works in its own worktree and branch, so the swarm never
//! touches your checkout.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Result;

pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git").arg("-C").arg(dir).args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub struct Repo {
    pub top: PathBuf,
    pub git_dir: PathBuf,
}

pub fn open(path: &Path) -> Result<Repo> {
    let path = path
        .canonicalize()
        .map_err(|error| format!("cannot open {}: {error}", path.display()))?;
    let top = git(&path, &["rev-parse", "--show-toplevel"])
        .map_err(|_| format!("{} is not inside a git repository", path.display()))?;
    let git_dir = git(&path, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
    Ok(Repo {
        top: PathBuf::from(top),
        git_dir: PathBuf::from(git_dir),
    })
}

/// Create `<repo>/.claude/worktrees/swarm-<id>` on a new branch `swarm/<id>` from `base`.
pub fn add_worktree(repo: &Repo, id: &str, base: &str) -> Result<(PathBuf, String)> {
    let branch = format!("swarm/{id}");
    let path = repo.top.join(".claude/worktrees").join(format!("swarm-{id}"));
    exclude_worktrees(repo)?;
    git(
        &repo.top,
        &["worktree", "add", "-b", &branch, &path.to_string_lossy(), base],
    )?;
    Ok((path, branch))
}

/// Keep worktree folders out of `git status` without editing the repo's .gitignore.
fn exclude_worktrees(repo: &Repo) -> Result<()> {
    let exclude = repo.git_dir.join("info/exclude");
    let current = std::fs::read_to_string(&exclude).unwrap_or_default();
    if !current.lines().any(|line| line.trim() == ".claude/worktrees/") {
        std::fs::create_dir_all(exclude.parent().unwrap_or(&repo.git_dir))?;
        let mut next = current;
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(".claude/worktrees/\n");
        std::fs::write(exclude, next)?;
    }
    Ok(())
}

/// Short summary of what the run committed and left uncommitted.
pub fn summary(worktree: &Path, base: &str) -> String {
    let log = git(worktree, &["log", "--oneline", &format!("{base}..HEAD")]).unwrap_or_default();
    let stat = git(worktree, &["diff", "--stat", base]).unwrap_or_default();
    let dirty = git(worktree, &["status", "--short"]).unwrap_or_default();
    let mut out = String::new();
    out.push_str("Commits:\n");
    out.push_str(if log.is_empty() { "  (none)\n" } else { "" });
    for line in log.lines() {
        out.push_str(&format!("  {line}\n"));
    }
    out.push_str("Diff against base (committed and uncommitted):\n");
    out.push_str(if stat.is_empty() { "  (no changes)\n" } else { "" });
    for line in stat.lines() {
        out.push_str(&format!("  {line}\n"));
    }
    if !dirty.is_empty() {
        out.push_str("Uncommitted:\n");
        for line in dirty.lines() {
            out.push_str(&format!("  {line}\n"));
        }
    }
    out
}
