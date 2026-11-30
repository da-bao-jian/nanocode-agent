//! macOS Seatbelt sandbox for the whole swarm process tree.
//!
//! nanocode's shell tool runs commands with your user permissions. Workers run for hours
//! without review, so the runner re-executes itself under `sandbox-exec`:
//!
//! - It cannot write anywhere in your home folder except the run's worktree, the repo's
//!   `.git`, nanocode's session store, the Codex login file, build caches, and paths you
//!   add with `--allow-write`.
//! - It cannot read or write secret folders (SSH keys, `~/.config/env`, cloud credentials,
//!   wallet keystores) or paths you add with `--deny-read`.
//! - Network stays open, because the models are remote.
//!
//! In Seatbelt the last matching rule wins, so the order below matters.

use std::path::{Path, PathBuf};

use crate::Result;
use crate::store::RunMeta;

pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// Folders under `$HOME` that hold secrets. Nothing in the swarm can read them.
const SECRET_DIRS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".config/env",
    ".config/gcloud",
    ".config/vastai",
    ".config/gh",
    ".docker",
    ".kube",
    ".foundry/keystores",
    ".ethereum",
    ".solana",
    ".password-store",
    "Library/Application Support/Google/Chrome",
    "Library/Application Support/BraveSoftware",
    "Library/Application Support/Firefox",
    "Library/Cookies",
];

/// Single files under `$HOME` that often hold tokens.
const SECRET_FILES: &[&str] = &[".netrc", ".npmrc", ".pypirc", ".git-credentials"];

/// Build caches under `$HOME` that toolchains write to.
const CACHE_DIRS: &[&str] = &[
    "Library/Caches",
    ".cache",
    ".npm",
    "Library/pnpm",
    ".local/share/pnpm",
    ".bun/install",
    ".yarn",
    ".cargo/registry",
    ".cargo/git",
    ".rustup/tmp",
    ".rustup/downloads",
    ".foundry/cache",
    ".svm",
    "go/pkg",
    ".gradle",
    ".m2",
];

fn quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn regex_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if "\\.^$|?*+()[]{}".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub fn profile(meta: &RunMeta, home: &Path, run_dir: &Path, deny_read: &[PathBuf]) -> String {
    let mut writable: Vec<PathBuf> = vec![
        meta.worktree.clone(),
        meta.git_dir.clone(),
        run_dir.to_path_buf(),
        nanocode_home(home),
    ];
    writable.extend(CACHE_DIRS.iter().map(|dir| home.join(dir)));
    writable.extend(meta.allow_write.iter().cloned());

    let mut p = String::from("(version 1)\n(allow default)\n");
    // 1. No writes anywhere in the home folder ...
    p.push_str(&format!("(deny file-write* (subpath {}))\n", quote(home)));
    // 2. ... except the run's own places.
    p.push_str("(allow file-write*\n");
    for path in &writable {
        p.push_str(&format!("  (subpath {})\n", quote(path)));
    }
    // The Codex login file, its lock, and nanocode's refresh claim next to it.
    let codex_auth = home.join(".codex/auth.json");
    p.push_str(&format!(
        "  (regex #\"^{}[^/]*$\"))\n",
        regex_escape(&codex_auth.to_string_lossy())
    ));
    // 3. Secrets: no reads and no writes, even inside an allowed folder.
    p.push_str("(deny file-read* file-write*\n");
    for dir in SECRET_DIRS {
        p.push_str(&format!("  (subpath {})\n", quote(&home.join(dir))));
    }
    for file in SECRET_FILES {
        p.push_str(&format!("  (literal {})\n", quote(&home.join(file))));
    }
    for path in deny_read {
        p.push_str(&format!("  (subpath {})\n", quote(path)));
    }
    p.push_str(")\n");
    p
}

fn nanocode_home(home: &Path) -> PathBuf {
    std::env::var_os("NANOCODE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".nanocode"))
}

/// Replace this process with `sandbox-exec -p <profile> <this program> __drive ...`.
pub fn exec_sandboxed(profile: &str, args: &[String]) -> Result<std::convert::Infallible> {
    use std::os::unix::process::CommandExt as _;
    let exe = std::env::current_exe()?;
    let error = std::process::Command::new(SANDBOX_EXEC)
        .arg("-p")
        .arg(profile)
        .arg(exe)
        .args(args)
        .env("SWARM_SANDBOXED", "1")
        .exec();
    Err(format!("cannot start {SANDBOX_EXEC}: {error}").into())
}
