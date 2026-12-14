// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pre-push gate checks exactly the commit a push names, in a tree nothing else reaches.
//!
//! Every test here drives `scripts/pre-push-check.sh` against a scratch repository of its own, most of them through a real `git push` to a local bare remote with the script installed as that repository's hook.
//! The `mise` the gate finds on its `PATH` is a scripted stand-in that records where it was run and then does what the test says, so no test here runs `just ci`.

#![cfg(unix)]

mod check_support;

use check_support::{ensure, ensure_eq};

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use xtask::write;

#[derive(Debug)]
enum TestError {
    Io(io::Error),
    Utf8(std::string::FromUtf8Error),
    Paths(std::env::JoinPathsError),
    Violation(String),
}

impl From<io::Error> for TestError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<std::string::FromUtf8Error> for TestError {
    fn from(error: std::string::FromUtf8Error) -> Self {
        Self::Utf8(error)
    }
}

impl From<std::env::JoinPathsError> for TestError {
    fn from(error: std::env::JoinPathsError) -> Self {
        Self::Paths(error)
    }
}

impl From<String> for TestError {
    fn from(error: String) -> Self {
        Self::Violation(error)
    }
}

impl From<&str> for TestError {
    fn from(error: &str) -> Self {
        Self::Violation(error.to_owned())
    }
}

impl fmt::Display for TestError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Utf8(error) => error.fmt(formatter),
            Self::Paths(error) => error.fmt(formatter),
            Self::Violation(error) => formatter.write_str(error),
        }
    }
}

impl std::error::Error for TestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Utf8(error) => Some(error),
            Self::Paths(error) => Some(error),
            Self::Violation(_) => None,
        }
    }
}

/// The object name git writes for a ref that does not exist on one side of an update.
const ABSENT: &str = "0000000000000000000000000000000000000000";

/// The variables that point git at one particular repository, which a test must not inherit from a hook it happens to run under.
const REPOSITORY_VARIABLES: [&str; 9] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_PREFIX",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
];

/// The two settings the gate reads, which a developer's shell may have set and no test may inherit.
const SETTINGS: [&str; 2] = ["JLREQ_PUSH_EXPECTED_SECONDS", "JLREQ_PUSH_BUDGET_SECONDS"];

/// The root of this checkout.
fn workspace() -> Result<&'static Path, TestError> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("xtask has no parent directory")?)
}

/// The gate under test, in this checkout.
fn gate() -> Result<PathBuf, TestError> {
    Ok(workspace()?.join("scripts").join("pre-push-check.sh"))
}

/// A file of this checkout, read whole.
fn workspace_file(name: &str) -> Result<String, TestError> {
    Ok(fs::read_to_string(workspace()?.join(name))?)
}

/// What a process wrote to standard error, which is where the gate says everything it says.
fn stderr(output: &Output) -> Result<String, TestError> {
    Ok(String::from_utf8(output.stderr.clone())?)
}

/// Read the timestamp used to detect an unnecessary checkout.
#[expect(
    clippy::disallowed_methods,
    reason = "The test compares modification times to detect a rewritten checkout file."
)]
fn fixture_modified(path: &Path) -> io::Result<std::time::SystemTime> {
    fs::metadata(path)?.modified()
}

/// Make a file something a shell will run.
fn executable(path: &Path, text: &str) -> io::Result<()> {
    write::file(path, text.as_bytes())?;
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions)
}

/// One test's own directory, removed when the test ends.
///
/// It holds the repository being pushed from, the bare remote it pushes to, the hook that runs the gate, the stand-in `mise`, and the temporary directory the gate renders its tree into.
#[derive(Debug)]
struct Scratch {
    root: write::Scratch,
    work: PathBuf,
    remote: PathBuf,
    path: OsString,
}

impl Scratch {
    /// A repository with one commit and a remote that has none, whose gate runs `check` as `just ci`.
    ///
    /// The commit holds `tracked`, which reads `before`, and a `.gitignore` that ignores `/target` and `local-only`.
    /// `check` runs in bash and sees `run`, the number of this call in the scratch directory.
    /// Each push runs it exactly once, including compilation, within the same budget.
    #[track_caller]
    fn new(check: &str) -> Result<Self, TestError> {
        let caller = std::panic::Location::caller();
        let name = format!("pre-push-{}-{}", caller.line(), caller.column());
        let root = write::Scratch::empty(&name)?;
        let commands = root.path().join("bin");
        let mut paths = vec![commands.clone()];
        paths.extend(std::env::split_paths(
            &xtask::environment("PATH").unwrap_or_default(),
        ));
        let scratch = Self {
            work: root.path().join("work"),
            remote: root.path().join("remote.git"),
            path: std::env::join_paths(paths)?,
            root,
        };

        for directory in [
            &commands,
            &scratch.root.path().join("hooks"),
            &scratch.root.path().join("tmp"),
        ] {
            write::directory(directory)?;
        }
        let calls = scratch.root.path().join("calls");
        executable(
            &commands.join("mise"),
            &format!(
                "#!/usr/bin/env bash\nset -euo pipefail\n\
                 if [ \"$*\" != 'exec -- just ci' ]; then echo \"mise was asked for '$*'\" >&2; exit 99; fi\n\
                 pwd >> '{calls}'\nrun=$(($(wc -l < '{calls}')))\n{check}\n",
                calls = calls.display()
            ),
        )?;
        executable(
            &scratch.root.path().join("hooks").join("pre-push"),
            &format!("#!/bin/sh\nexec bash '{}' \"$@\"\n", gate()?.display()),
        )?;

        scratch.git(
            scratch.root.path(),
            &["init", "--quiet", "--bare", "remote.git"],
        )?;
        scratch.git(
            scratch.root.path(),
            &["init", "--quiet", "--initial-branch=main", "work"],
        )?;
        let hooks = scratch.root.path().join("hooks");
        let hooks = hooks.to_str().ok_or("a scratch path that is not UTF-8")?;
        scratch.git(&scratch.work, &["config", "core.hooksPath", hooks])?;
        scratch.git(&scratch.work, &["remote", "add", "origin", "../remote.git"])?;
        write::file(&scratch.work.join(".gitignore"), b"/target\nlocal-only\n")?;
        scratch.commit("before")?;
        Ok(scratch)
    }

    /// A command in `directory` that sees this scratch directory's `PATH`, temporary directory and git identity, and nothing of the repository or settings it was started from.
    fn command(&self, program: &str, directory: &Path) -> Command {
        let mut command = xtask::command(program.as_ref(), &[]);
        command
            .current_dir(directory)
            .env("PATH", &self.path)
            .env("TMPDIR", self.root.path().join("tmp"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "pre-push test")
            .env("GIT_AUTHOR_EMAIL", "pre-push@example.invalid")
            .env("GIT_COMMITTER_NAME", "pre-push test")
            .env("GIT_COMMITTER_EMAIL", "pre-push@example.invalid");
        for variable in REPOSITORY_VARIABLES.iter().chain(&SETTINGS) {
            command.env_remove(variable);
        }
        command
    }

    /// Run git in `directory` and return what it printed, trimmed, or fail with what it said.
    fn git(&self, directory: &Path, arguments: &[&str]) -> Result<String, TestError> {
        let output = self.command("git", directory).args(arguments).output()?;
        if !output.status.success() {
            return Err(format!("git {arguments:?}: {}", stderr(&output)?).into());
        }
        Ok(String::from_utf8(output.stdout)?.trim().to_owned())
    }

    /// Commit `tracked` reading `text` in the repository and return the commit.
    fn commit(&self, text: &str) -> Result<String, TestError> {
        self.commit_in(&self.work, text)
    }

    /// Commit `tracked` reading `text` in `directory` and return the commit.
    fn commit_in(&self, directory: &Path, text: &str) -> Result<String, TestError> {
        write::file(&directory.join("tracked"), format!("{text}\n").as_bytes())?;
        self.git(directory, &["add", "--all"])?;
        self.git(directory, &["commit", "--quiet", "--message", text])?;
        self.git(directory, &["rev-parse", "HEAD"])
    }

    /// Run `git push` in `directory` with `settings` in its environment, and let git run the gate as its hook.
    fn push(
        &self,
        directory: &Path,
        arguments: &[&str],
        settings: &[(&str, &str)],
    ) -> io::Result<Output> {
        self.command("git", directory)
            .arg("push")
            .arg("--quiet")
            .args(arguments)
            .envs(settings.iter().copied())
            .output()
    }

    /// Hand the gate `updates` as git would hand a hook its ref list, with `settings` in its environment.
    fn feed(&self, updates: &str, settings: &[(&str, &str)]) -> Result<Output, TestError> {
        let path = self.root.path().join("updates.stdin");
        write::file(&path, updates.as_bytes())?;
        let input = fs::File::open(&path)?;
        Ok(self
            .command("bash", &self.work)
            .arg(gate()?)
            .envs(settings.iter().copied())
            .stdin(input)
            .output()?)
    }

    fn fault_environment(&self, text: &str) -> io::Result<PathBuf> {
        let path = self.root.path().join("bash-environment");
        write::file(&path, text.as_bytes())?;
        Ok(path)
    }

    /// Every directory the stand-in `mise` was run in, in order.
    fn calls(&self) -> io::Result<Vec<String>> {
        match fs::read_to_string(self.root.path().join("calls")) {
            Ok(text) => Ok(text.lines().map(str::to_owned).collect()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }

    /// The tree the gate rendered, which is the only entry it makes in its temporary directory.
    fn tree(&self) -> Result<PathBuf, TestError> {
        let mut entries = fs::read_dir(self.root.path().join("tmp"))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<_>>>()?;
        let entry = entries.pop().ok_or("the gate rendered no tree")?;
        ensure!(entries.is_empty(), "{entries:?} beside {}", entry.display());
        let name = entry.file_name().and_then(|name| name.to_str());
        ensure!(
            name.is_some_and(|name| name.starts_with("jlreq-pre-push-")),
            "{}",
            entry.display()
        );
        Ok(entry.join("tree"))
    }

    /// The commit the bare remote's `branch` names, if it names one.
    fn remote_branch(&self, branch: &str) -> Option<String> {
        match self.git(
            &self.remote,
            &[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("refs/heads/{branch}"),
            ],
        ) {
            Ok(commit) => Some(commit),
            Err(_) => None,
        }
    }
}

/// A push of the checked-out commit runs `just ci` once within its budget in a tree outside the repository.
#[test]
fn a_push_of_head_is_checked_once_in_a_tree_outside_the_repository() -> Result<(), TestError> {
    let scratch = Scratch::new("test \"$(cat tracked)\" = before")?;
    let output = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
    ensure!(output.status.success(), "{}", stderr(&output)?);

    let tree = scratch.tree()?;
    ensure_eq!(scratch.calls()?, vec![tree.display().to_string()]);
    ensure!(!tree.starts_with(&scratch.work), "{}", tree.display());
    let head = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    ensure_eq!(scratch.git(&tree, &["rev-parse", "HEAD"])?, head);
    ensure_eq!(scratch.remote_branch("main"), Some(head));
    Ok(())
}

/// A failing check refuses the push with its diagnostics and its own exit status.
///
/// This is the gate's whole job, and every test that reads a check's answer from the push alone relies on it.
#[test]
fn a_check_that_fails_refuses_the_push() -> Result<(), TestError> {
    let check = "echo 'the check found a fault' >&2; exit 3";
    {
        let scratch = Scratch::new(check)?;
        let output = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;

        let said = stderr(&output)?;
        ensure!(!output.status.success(), "{said}");
        ensure!(said.contains("the check found a fault"), "{said}");
        ensure!(said.contains("just ci failed after"), "{said}");
        ensure!(!said.contains("passed just ci"), "{said}");
        ensure_eq!(scratch.calls()?.len(), 1);
        ensure_eq!(scratch.remote_branch("main"), None);
    }

    {
        let scratch = Scratch::new(check)?;
        let head = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
        let fed = scratch.feed(
            &format!("refs/heads/main {head} refs/heads/main {ABSENT}\n"),
            &[],
        )?;
        ensure_eq!(fed.status.code(), Some(3), "{}", stderr(&fed)?);
        ensure_eq!(scratch.calls()?.len(), 1);
    }
    Ok(())
}

/// A first-attempt failure remains visible on both output streams and cannot be replaced by a later success.
#[test]
fn a_first_attempt_failure_is_visible_and_never_retried() -> Result<(), TestError> {
    let scratch = Scratch::new(
        "if [ \"$run\" -eq 1 ]; then echo 'first attempt stdout'; echo 'first attempt stderr' >&2; exit 3; fi",
    )?;
    let output = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;

    let said = stderr(&output)?;
    ensure!(!output.status.success(), "{said}");
    ensure!(said.contains("first attempt stderr"), "{said}");
    ensure!(
        String::from_utf8(output.stdout)?.contains("first attempt stdout"),
        "{said}"
    );
    ensure_eq!(scratch.calls()?.len(), 1);
    ensure_eq!(scratch.remote_branch("main"), None);
    Ok(())
}

/// The next push moves the same clean tree to its commit rather than rendering it again, so what an earlier run built there is still there.
///
/// A file the two commits share keeps its modification time, which Cargo's fingerprints read, and an ignored file keeps its place, as the Racket engine's `compiled/` directories do.
#[test]
fn the_next_push_reuses_the_tree_and_its_build_directory() -> Result<(), TestError> {
    let scratch = Scratch::new(
        "if [ \"$(cat tracked)\" = after ]; then test -e target/built-by-an-earlier-push && test -e local-only && test ! -e stray; fi",
    )?;
    let first = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
    ensure!(first.status.success(), "{}", stderr(&first)?);
    let tree = scratch.tree()?;
    let build = scratch.work.join("target").join("pre-push");
    ensure_eq!(fs::read_link(tree.join("target"))?, build);
    let shared = fixture_modified(&tree.join(".gitignore"))?;

    write::file(&build.join("built-by-an-earlier-push"), b"")?;
    write::file(&tree.join("local-only"), b"built by an earlier run\n")?;
    let head = scratch.commit("after")?;
    let second = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
    ensure!(second.status.success(), "{}", stderr(&second)?);

    ensure_eq!(scratch.tree()?, tree);
    ensure_eq!(scratch.calls()?, vec![tree.display().to_string(); 2]);
    ensure_eq!(scratch.git(&tree, &["rev-parse", "HEAD"])?, head);
    ensure_eq!(
        fs::read_to_string(tree.join("local-only"))?,
        "built by an earlier run\n"
    );
    ensure_eq!(fixture_modified(&tree.join(".gitignore"))?, shared);
    ensure_eq!(fs::read_to_string(tree.join("tracked"))?, "after\n");
    ensure_eq!(scratch.remote_branch("main"), Some(head));
    Ok(())
}

/// A cached tree with tracked or untracked changes is refused without changing its commit or discarding the evidence.
#[test]
fn a_dirty_cached_tree_is_preserved_and_refused() -> Result<(), TestError> {
    for name in ["tracked", "stray"] {
        let scratch = Scratch::new("")?;
        let first = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
        ensure!(first.status.success(), "{}", stderr(&first)?);
        let tree = scratch.tree()?;
        let previous = scratch.git(&tree, &["rev-parse", "HEAD"])?;
        let evidence = "left by a run that was interrupted\n";
        write::file(&tree.join(name), evidence.as_bytes())?;
        scratch.commit("after")?;

        let second = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
        let said = stderr(&second)?;
        ensure!(!second.status.success(), "{name}: {said}");
        ensure!(said.contains("cached verification tree is dirty"), "{said}");
        ensure!(said.contains(name), "{said}");
        ensure_eq!(scratch.git(&tree, &["rev-parse", "HEAD"])?, previous);
        ensure_eq!(fs::read_to_string(tree.join(name))?, evidence);
        ensure_eq!(scratch.calls()?, vec![tree.display().to_string()]);
        ensure_eq!(scratch.remote_branch("main"), Some(previous));
    }
    Ok(())
}

/// A tree that disappeared between pushes, as a sweep of the temporary directory makes one disappear, is rendered again in the same place and registered once.
#[test]
fn a_tree_that_vanished_is_rendered_again() -> Result<(), TestError> {
    let scratch = Scratch::new("")?;
    let first = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
    ensure!(first.status.success(), "{}", stderr(&first)?);
    let tree = scratch.tree()?;
    write::remove_directory_tree(tree.parent().ok_or("the tree has no parent")?)?;

    let head = scratch.commit("after")?;
    let second = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
    ensure!(second.status.success(), "{}", stderr(&second)?);
    ensure_eq!(scratch.tree()?, tree);
    ensure_eq!(scratch.git(&tree, &["rev-parse", "HEAD"])?, head);
    let listed = scratch.git(&scratch.work, &["worktree", "list", "--porcelain"])?;
    let entry = format!("worktree {}", tree.display());
    ensure_eq!(
        listed.lines().filter(|line| *line == entry).count(),
        1,
        "{listed}"
    );
    Ok(())
}

/// A tree whose `.git` no longer leads back to this repository is not trusted to be the rendered one: it is removed and rendered again.
#[test]
fn a_tree_that_lost_its_repository_is_rendered_again() -> Result<(), TestError> {
    let scratch = Scratch::new("")?;
    let first = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
    ensure!(first.status.success(), "{}", stderr(&first)?);
    let tree = scratch.tree()?;
    write::file(&tree.join(".git"), b"gitdir: /nonexistent\n")?;
    write::file(&tree.join("stray"), b"from before\n")?;

    let head = scratch.commit("after")?;
    let second = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
    ensure!(second.status.success(), "{}", stderr(&second)?);
    ensure_eq!(scratch.git(&tree, &["rev-parse", "HEAD"])?, head);
    fs::metadata(tree.join("stray")).unwrap_err();
    let listed = scratch.git(&scratch.work, &["worktree", "list", "--porcelain"])?;
    let entry = format!("worktree {}", tree.display());
    ensure_eq!(
        listed.lines().filter(|line| *line == entry).count(),
        1,
        "{listed}"
    );
    Ok(())
}

/// Git tells a hook run from a linked worktree where that worktree's repository is, and none of that may reach the rendered tree or the check.
///
/// Inherited, it would have `git checkout` detach the worktree being pushed from rather than the rendered one.
#[test]
fn a_push_from_a_linked_worktree_leaves_that_worktree_where_it_was() -> Result<(), TestError> {
    let scratch = Scratch::new(concat!(
        "test -z \"${GIT_DIR",
        ":-}\" && test -z \"${GIT_INDEX_FILE",
        ":-}\""
    ))?;
    let linked = scratch.root.path().join("linked");
    scratch.git(
        &scratch.work,
        &["worktree", "add", "--quiet", "-b", "feature", "../linked"],
    )?;
    let first = scratch.push(&linked, &["origin", "HEAD:refs/heads/feature"], &[])?;
    ensure!(first.status.success(), "{}", stderr(&first)?);
    let head = scratch.commit_in(&linked, "after")?;
    let second = scratch.push(&linked, &["origin", "HEAD:refs/heads/feature"], &[])?;
    ensure!(second.status.success(), "{}", stderr(&second)?);

    ensure_eq!(
        scratch.git(&linked, &["symbolic-ref", "HEAD"])?,
        "refs/heads/feature"
    );
    ensure_eq!(scratch.git(&linked, &["rev-parse", "HEAD"])?, head);
    ensure_eq!(scratch.git(&linked, &["status", "--porcelain"])?, "");
    ensure_eq!(scratch.git(&scratch.tree()?, &["rev-parse", "HEAD"])?, head);
    ensure_eq!(scratch.remote_branch("feature"), Some(head));
    Ok(())
}

/// A push of any commit but the checked-out one is refused before anything runs, because the check reads a tree and HEAD is the tree it can render.
#[test]
fn a_ref_that_is_not_head_is_refused_before_the_check() -> Result<(), TestError> {
    let scratch = Scratch::new("")?;
    scratch.git(&scratch.work, &["branch", "earlier"])?;
    scratch.commit("after")?;
    let output = scratch.push(&scratch.work, &["origin", "earlier"], &[])?;

    ensure!(!output.status.success());
    ensure!(
        stderr(&output)?.contains("but the checked-out commit is"),
        "{}",
        stderr(&output)?
    );
    ensure_eq!(scratch.calls()?, Vec::<String>::new());
    ensure_eq!(scratch.remote_branch("earlier"), None);
    Ok(())
}

/// An update that would drop a commit the remote has, which is what git reports for a forced push over rewritten history, is refused before anything runs.
#[test]
fn an_update_that_is_not_a_fast_forward_is_refused_before_the_check() -> Result<(), TestError> {
    let scratch = Scratch::new("")?;
    let pushed = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
    ensure!(pushed.status.success(), "{}", stderr(&pushed)?);
    let published = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    scratch.git(
        &scratch.work,
        &["commit", "--quiet", "--amend", "--message", "rewritten"],
    )?;
    let rewritten = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    let output = scratch.feed(
        &format!("refs/heads/main {rewritten} refs/heads/main {published}\n"),
        &[],
    )?;

    ensure!(!output.status.success());
    ensure!(
        stderr(&output)?.contains("an update that is not a fast-forward is refused"),
        "{}",
        stderr(&output)?
    );
    ensure_eq!(scratch.calls()?.len(), 1, "only the first push was checked");
    ensure_eq!(scratch.remote_branch("main"), Some(published));
    Ok(())
}

/// A remote commit this repository does not have cannot be shown to be an ancestor, so the update is refused rather than assumed to be a fast-forward.
#[test]
fn a_remote_commit_that_is_not_here_is_refused_before_the_check() -> Result<(), TestError> {
    let scratch = Scratch::new("")?;
    let head = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    let unknown = "1".repeat(40);
    let output = scratch.feed(
        &format!("refs/heads/main {head} refs/heads/main {unknown}\n"),
        &[],
    )?;

    ensure!(!output.status.success());
    ensure!(
        stderr(&output)?.contains("which is not present locally"),
        "{}",
        stderr(&output)?
    );
    ensure_eq!(scratch.calls()?, Vec::<String>::new());
    Ok(())
}

/// A ref list that sends no commit, whether it is empty or only deletes, leaves nothing to check, and a check of nothing is not a pass.
#[test]
fn an_update_list_that_sends_no_commit_is_refused() -> Result<(), TestError> {
    let scratch = Scratch::new("")?;
    let head = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    for updates in [
        String::new(),
        format!("(delete) {ABSENT} refs/heads/gone {head}\n"),
    ] {
        let output = scratch.feed(&updates, &[])?;
        ensure!(!output.status.success(), "{updates:?}");
        ensure!(
            stderr(&output)?.contains("git supplied no ref update that sends a commit"),
            "{updates:?}: {}",
            stderr(&output)?
        );
    }
    ensure_eq!(scratch.calls()?, Vec::<String>::new());
    Ok(())
}

/// A ref update with a field missing, a field too many, or something other than an object name where one belongs is refused before anything runs.
#[test]
fn an_update_the_gate_cannot_read_is_refused_before_the_check() -> Result<(), TestError> {
    let scratch = Scratch::new("")?;
    let head = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    let cases = [
        (
            format!("refs/heads/main {head} refs/heads/main\n"),
            "incomplete ref update",
        ),
        ("\n".to_owned(), "incomplete ref update"),
        (
            format!("refs/heads/main {head} refs/heads/main {ABSENT} more\n"),
            "cannot read",
        ),
        (
            format!("refs/heads/main HEAD refs/heads/main {ABSENT}\n"),
            "cannot read",
        ),
        (
            format!(
                "refs/heads/main {head} refs/heads/main {}\n",
                "0".repeat(39)
            ),
            "cannot read",
        ),
    ];
    for (updates, refusal) in cases {
        let output = scratch.feed(&updates, &[])?;
        ensure!(!output.status.success(), "{updates:?}");
        ensure!(
            stderr(&output)?.contains(refusal),
            "{updates:?}: {}",
            stderr(&output)?
        );
    }
    ensure_eq!(scratch.calls()?, Vec::<String>::new());
    Ok(())
}

/// A caller that captures the ref list and replays it without its final newline still hands the gate that last update.
#[test]
fn a_last_update_nothing_terminates_is_still_read() -> Result<(), TestError> {
    let scratch = Scratch::new("")?;
    let head = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    let output = scratch.feed(
        &format!("refs/heads/main {head} refs/heads/main {ABSENT}"),
        &[],
    )?;
    ensure!(output.status.success(), "{}", stderr(&output)?);
    ensure_eq!(scratch.calls()?.len(), 1);
    Ok(())
}

/// An uncommitted edit, an untracked file and an ignored file in the checkout being pushed from are not in the tree the check reads.
#[test]
fn edits_beside_the_commit_cannot_reach_the_check() -> Result<(), TestError> {
    let scratch = Scratch::new(
        "test ! -e local-only && test ! -e adjacent && test \"$(cat tracked)\" = before",
    )?;
    write::file(&scratch.work.join("tracked"), b"edited\n")?;
    write::file(&scratch.work.join("local-only"), b"ignored input\n")?;
    write::file(&scratch.work.join("adjacent"), b"untracked input\n")?;
    let output = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;

    ensure!(output.status.success(), "{}", stderr(&output)?);
    ensure_eq!(
        fs::read_to_string(scratch.work.join("tracked"))?,
        "edited\n"
    );
    Ok(())
}

/// A check that edits a tracked file or leaves an untracked one has changed the tree it was asked about, and its answer is refused before the push goes ahead.
#[test]
fn a_check_that_changes_the_tree_is_refused() -> Result<(), TestError> {
    for change in ["printf 'after\\n' >> tracked", ": > stray"] {
        let scratch = Scratch::new(change)?;
        let output = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
        ensure!(!output.status.success(), "{change}");
        ensure!(
            stderr(&output)?.contains("the gate changed the tree of"),
            "{change}: {}",
            stderr(&output)?
        );
        ensure_eq!(scratch.calls()?.len(), 1, "{change}");
        ensure_eq!(scratch.remote_branch("main"), None, "{change}");
    }
    Ok(())
}

/// A check that moves the rendered tree's HEAD answered for some other commit, and its answer is refused.
#[test]
fn a_check_that_moves_head_is_refused() -> Result<(), TestError> {
    let scratch = Scratch::new("git commit --quiet --allow-empty --message moved")?;
    let output = scratch.push(&scratch.work, &["origin", "HEAD:refs/heads/main"], &[])?;
    ensure!(!output.status.success());
    ensure!(
        stderr(&output)?.contains("while the gate ran"),
        "{}",
        stderr(&output)?
    );
    ensure_eq!(scratch.calls()?.len(), 1);
    ensure_eq!(scratch.remote_branch("main"), None);
    Ok(())
}

/// A target directory named in the environment would build outside the tree's `target`, where a build of another tree could pass for this commit's, so the check cannot inherit one.
#[test]
fn a_target_directory_in_the_environment_does_not_reach_the_check() -> Result<(), TestError> {
    let scratch = Scratch::new(
        "test -z \"${CARGO_TARGET_DIR+set}\" && test -z \"${CARGO_BUILD_TARGET_DIR+set}\"",
    )?;
    let elsewhere = scratch.root.path().join("elsewhere");
    let elsewhere = elsewhere
        .to_str()
        .ok_or("a scratch path that is not UTF-8")?;
    let output = scratch.push(
        &scratch.work,
        &["origin", "HEAD:refs/heads/main"],
        &[
            ("CARGO_TARGET_DIR", elsewhere),
            ("CARGO_BUILD_TARGET_DIR", elsewhere),
        ],
    )?;
    ensure!(output.status.success(), "{}", stderr(&output)?);
    ensure_eq!(scratch.calls()?.len(), 1);
    ensure!(scratch.remote_branch("main").is_some());
    Ok(())
}

/// The first and only check past its budget is stopped with everything it started.
/// A process left running would hold the hook's output open until it finished.
#[test]
fn a_check_past_its_budget_is_stopped_with_everything_it_started() -> Result<(), TestError> {
    let scratch = Scratch::new("sleep 45 & wait")?;
    let head = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    let started = xtask::clock();
    let output = scratch.feed(
        &format!("refs/heads/main {head} refs/heads/main {ABSENT}\n"),
        &[("JLREQ_PUSH_BUDGET_SECONDS", "1")],
    )?;

    ensure!(
        started.elapsed() < Duration::from_secs(30),
        "the gate waited {:?} on a check that should have been stopped",
        started.elapsed()
    );
    ensure_eq!(output.status.code(), Some(124), "{}", stderr(&output)?);
    ensure!(
        stderr(&output)?.contains("just ci passed its 1s budget and was stopped"),
        "{}",
        stderr(&output)?
    );
    Ok(())
}

#[test]
fn cleanup_reports_signal_and_wait_failures_without_changing_timeout() -> Result<(), TestError> {
    let scratch = Scratch::new("sleep 45 & wait")?;
    let environment = scratch.fault_environment(
        "kill() {\n\
           if [ \"$1\" = -TERM ]; then return 7; fi\n\
           if [ \"$1\" = -KILL ]; then builtin kill \"$@\"; return 9; fi\n\
           builtin kill \"$@\"\n\
         }\n\
         wait() { builtin wait \"$@\"; return 11; }\n",
    )?;
    let environment = environment.to_str().ok_or("a non-UTF-8 fault path")?;
    let head = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    let started = xtask::clock();
    let output = scratch.feed(
        &format!("refs/heads/main {head} refs/heads/main {ABSENT}\n"),
        &[
            ("JLREQ_PUSH_BUDGET_SECONDS", "1"),
            ("BASH_ENV", environment),
        ],
    )?;
    let said = stderr(&output)?;
    ensure_eq!(output.status.code(), Some(124), "{said}");
    ensure!(started.elapsed() < Duration::from_secs(30), "{said}");
    ensure!(said.contains("cleanup TERM returned status 7"), "{said}");
    ensure!(said.contains("cleanup KILL returned status 9"), "{said}");
    ensure!(said.contains("cleanup wait returned status 11"), "{said}");
    ensure!(!said.contains("passed just ci"), "{said}");
    Ok(())
}

#[test]
fn cleanup_keeps_a_primary_failure_after_term_needs_escalation() -> Result<(), TestError> {
    let scratch = Scratch::new("sleep 45 & wait")?;
    let environment = scratch.fault_environment(concat!(
        "sleep() {\n\
           if [ -n \"${job",
        ":-}\" ] && [ \"${cleaning",
        ":-}\" != yes ]; then return 3; fi\n\
           command sleep \"$@\"\n\
         }\n\
         kill() {\n\
           if [ \"$1\" = -TERM ]; then cleaning=yes; return 7; fi\n\
           builtin kill \"$@\"\n\
         }\n",
    ))?;
    let environment = environment.to_str().ok_or("a non-UTF-8 fault path")?;
    let head = scratch.git(&scratch.work, &["rev-parse", "HEAD"])?;
    let started = xtask::clock();
    let output = scratch.feed(
        &format!("refs/heads/main {head} refs/heads/main {ABSENT}\n"),
        &[("BASH_ENV", environment)],
    )?;
    let said = stderr(&output)?;
    ensure_eq!(output.status.code(), Some(3), "{said}");
    ensure!(started.elapsed() < Duration::from_secs(30), "{said}");
    ensure!(said.contains("cleanup TERM returned status 7"), "{said}");
    ensure!(said.contains("cleanup wait returned status 137"), "{said}");
    ensure!(!said.contains("passed just ci"), "{said}");
    Ok(())
}

/// A check that passes but exceeds the planning expectation remains a pass and reports its duration.
#[test]
fn a_check_slower_than_expected_passes_with_a_warning() -> Result<(), TestError> {
    let scratch = Scratch::new("sleep 2")?;
    let output = scratch.push(
        &scratch.work,
        &["origin", "HEAD:refs/heads/main"],
        &[("JLREQ_PUSH_EXPECTED_SECONDS", "1")],
    )?;

    ensure!(output.status.success(), "{}", stderr(&output)?);
    ensure!(
        stderr(&output)?.contains("over the 1s planning expectation"),
        "{}",
        stderr(&output)?
    );
    ensure!(scratch.remote_branch("main").is_some());
    Ok(())
}

/// A setting that is not a positive whole number of seconds is refused before anything runs, rather than read as some other number.
#[test]
fn a_setting_that_is_not_a_whole_number_of_seconds_is_refused() -> Result<(), TestError> {
    let scratch = Scratch::new("")?;
    for (setting, value) in [
        ("JLREQ_PUSH_BUDGET_SECONDS", "10m"),
        ("JLREQ_PUSH_BUDGET_SECONDS", "0"),
        ("JLREQ_PUSH_EXPECTED_SECONDS", "090"),
        ("JLREQ_PUSH_EXPECTED_SECONDS", "-1"),
    ] {
        let output = scratch.push(
            &scratch.work,
            &["origin", "HEAD:refs/heads/main"],
            &[(setting, value)],
        )?;
        ensure!(!output.status.success(), "{setting}={value}");
        ensure!(
            stderr(&output)?.contains(&format!("{setting} is '{value}'")),
            "{setting}={value}: {}",
            stderr(&output)?
        );
    }
    ensure_eq!(scratch.calls()?, Vec::<String>::new());
    ensure_eq!(scratch.remote_branch("main"), None);
    Ok(())
}

/// Git runs this script as the pre-push hook and hands it the ref list, and the shell gate reads it.
#[test]
fn the_hook_runs_this_script_on_the_ref_list_and_shellcheck_reads_it() -> Result<(), TestError> {
    let hooks = workspace_file("lefthook.yml")?;
    let (_, pre_push) = hooks
        .split_once("\npre-push:\n")
        .ok_or("lefthook.yml has no pre-push hook")?;
    let pre_push = pre_push
        .split("\n\n")
        .next()
        .ok_or("the pre-push hook is empty")?;
    ensure!(
        pre_push.contains("run: bash scripts/pre-push-check.sh\n"),
        "{pre_push}"
    );
    ensure!(pre_push.contains("use_stdin: true"), "{pre_push}");

    let justfile = workspace_file("Justfile")?;
    let shellcheck = justfile
        .lines()
        .skip_while(|line| *line != "shellcheck:")
        .nth(1)
        .ok_or("the Justfile has no shellcheck recipe")?;
    ensure!(
        shellcheck
            .split_whitespace()
            .any(|word| word == "scripts/pre-push-check.sh"),
        "{shellcheck}"
    );
    Ok(())
}
