// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every process `xtask` starts.
//!
//! A gate asks git what the repository holds, asks Cargo to build or lint, and runs what Cargo built.
//! Each of those is one function here, and no other module names `std::process::Command`, so what this program can make the machine do is read in one file.
//! The other module that acts on the machine rather than reading it is `write`, which owns every file this program writes, creates or removes.
//!
//! Ordinary commands run to completion; the Nextest fixture transfers its intentional pipe holder to a bounded supervisor lease.
//! All but `tracked_paths` hand back a [`Finished`] and leave what its exit code means to the caller, because the same code is an answer to one gate and a broken tool to another: `git merge-base --is-ancestor` exits with one to say no.
//! `tracked_paths` is the exception, because a listing git could not make has no reading but a failure.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Output, Stdio};

/// What a process said by the time it exited.
#[derive(Debug)]
pub(crate) struct Finished {
    /// The exit code, or `None` when a signal ended the process before it chose one.
    pub(crate) code: Option<i32>,
    /// Everything it wrote to standard output.
    pub(crate) stdout: Vec<u8>,
    /// Everything it wrote to standard error.
    pub(crate) stderr: Vec<u8>,
}

impl Finished {
    /// Whether the process exited with status zero.
    pub(crate) fn succeeded(&self) -> bool {
        self.code == Some(0)
    }

    /// Standard output as UTF-8.
    pub(crate) fn stdout_text(&self) -> io::Result<&str> {
        text(&self.stdout, "standard output")
    }

    /// Standard error as UTF-8.
    pub(crate) fn stderr_text(&self) -> io::Result<&str> {
        text(&self.stderr, "standard error")
    }
}

fn text<'a>(bytes: &'a [u8], stream: &str) -> io::Result<&'a str> {
    std::str::from_utf8(bytes).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("process {stream} is not UTF-8: {error}"),
        )
    })
}

impl From<Output> for Finished {
    fn from(output: Output) -> Self {
        Self {
            code: output.status.code(),
            stdout: output.stdout,
            stderr: output.stderr,
        }
    }
}

/// Run `git -C <root> <arguments>`.
pub(crate) fn git(root: &Path, arguments: &[&str]) -> io::Result<Finished> {
    command(OsStr::new("git"), &[])
        .arg("-C")
        .arg(root)
        .args(arguments)
        .output()
        .map(Finished::from)
}

/// Run `git -C <root> <arguments>` with `input` on its standard input.
///
/// The input is written from a second thread while this one reads the output, so a git that answers before it has read everything cannot fill a pipe and stall both sides.
pub(crate) fn git_with_input(
    root: &Path,
    arguments: &[&str],
    input: String,
) -> io::Result<Finished> {
    let mut child = command(OsStr::new("git"), &[])
        .arg("-C")
        .arg(root)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("git was started without a standard input"))?;
    std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(input.as_bytes()));
        let pending = child.wait_with_output();
        let result = writer.join();
        let output = pending?;
        let Ok(written) = result else {
            return Err(io::Error::other(
                "the thread writing to git's standard input panicked",
            ));
        };
        written?;
        Ok(Finished::from(output))
    })
}

/// Every existing path under `pathspecs` that belongs to the repository at `root`.
///
/// A path belongs when git tracks it, or when it is untracked and no ignore rule covers it, so a file being written is found before it is committed.
/// No pathspec at all asks for the whole repository.
pub(crate) fn tracked_paths(root: &Path, pathspecs: &[&str]) -> io::Result<Vec<String>> {
    let mut arguments = vec![
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
    ];
    arguments.extend_from_slice(pathspecs);
    let listed = git(root, &arguments)?;
    if !listed.succeeded() {
        return Err(io::Error::other(format!(
            "git ls-files failed: {}",
            listed.stderr_text()?.trim()
        )));
    }
    let mut paths = Vec::new();
    for path in listed.stdout.split(|byte| *byte == 0) {
        if path.is_empty() {
            continue;
        }
        let path = std::str::from_utf8(path)
            .map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("git listed a non-UTF-8 path: {error}"),
                )
            })?
            .to_owned();
        match fs::symlink_metadata(root.join(&path)) {
            Ok(_) => paths.push(path),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {},
            Err(error) => return Err(error),
        }
    }
    Ok(paths)
}

/// Run Cargo in `directory` with `arguments`, and with each of `environment` set on top of this program's own.
///
/// The Cargo is the one running this program when there is one, named by `$CARGO`, so a gate reached through `cargo run` builds with the toolchain that built the gate; otherwise it is `cargo` on the `PATH`.
pub(crate) fn cargo(
    directory: &Path,
    arguments: &[&OsStr],
    environment: &[(&str, &OsStr)],
) -> io::Result<Finished> {
    command(&cargo_executable(), &[])
        .current_dir(directory)
        .args(arguments)
        .envs(environment.iter().copied())
        .output()
        .map(Finished::from)
}

/// Run Cargo in `directory` with `arguments`, and with each variable `removed` names taken out of the environment it would otherwise inherit from this program.
///
/// Unset rather than set to nothing, because the two differ to some tools: Kani hands its compiler every piece of `RUSTFLAGS` split on spaces, and an empty one arrives as an empty file name the compiler refuses.
pub(crate) fn cargo_without(
    directory: &Path,
    arguments: &[&OsStr],
    removed: &[&str],
) -> io::Result<Finished> {
    cargo_command_without(directory, arguments, removed)
        .output()
        .map(Finished::from)
}

/// Run Cargo as [`cargo_without`] does, show its output as it arrives, and return its exit code.
pub(crate) fn cargo_shown_without(
    directory: &Path,
    arguments: &[&OsStr],
    removed: &[&str],
) -> io::Result<Option<i32>> {
    cargo_command_without(directory, arguments, removed)
        .status()
        .map(|status| status.code())
}

/// Run rustup in `directory`, removing inherited variables that could weaken a verifier.
pub(crate) fn rustup_without(
    directory: &Path,
    arguments: &[&OsStr],
    removed: &[&str],
) -> io::Result<Finished> {
    rustup_command_without(directory, arguments, removed)
        .output()
        .map(Finished::from)
}

/// Run rustup with verifier-owned values after removing inherited overrides.
pub(crate) fn rustup_with_environment(
    directory: &Path,
    arguments: &[&OsStr],
    removed: &[&str],
    environment: &[(&str, &OsStr)],
) -> io::Result<Finished> {
    rustup_command_with_environment(directory, arguments, removed, environment)
        .output()
        .map(Finished::from)
}

fn rustup_command_with_environment(
    directory: &Path,
    arguments: &[&OsStr],
    removed: &[&str],
    environment: &[(&str, &OsStr)],
) -> Command {
    let mut command = rustup_command_without(directory, arguments, removed);
    command.envs(environment.iter().copied());
    command
}

fn rustup_command_without(directory: &Path, arguments: &[&OsStr], removed: &[&str]) -> Command {
    command_without(directory, OsStr::new("rustup"), arguments, removed)
}

/// The command [`cargo_without`] runs, built and not started, so a test can read the environment it takes out.
fn cargo_command_without(directory: &Path, arguments: &[&OsStr], removed: &[&str]) -> Command {
    command_without(directory, &cargo_executable(), arguments, removed)
}

/// Read one process environment variable without requiring UTF-8.
#[must_use]
#[expect(
    clippy::disallowed_methods,
    reason = "The process adapter reads the requested environment variable for its caller."
)]
pub fn environment(variable: &str) -> Option<OsString> {
    std::env::var_os(variable)
}

fn cargo_executable() -> OsString {
    environment("CARGO").unwrap_or_else(|| OsString::from("cargo"))
}

/// Prepare a command with its initial arguments without starting it.
#[must_use]
pub fn command(executable: &OsStr, arguments: &[&OsStr]) -> Command {
    #[expect(
        clippy::disallowed_methods,
        reason = "Only the process adapter constructs commands to run external programs."
    )]
    let mut command = Command::new(executable);
    command.args(arguments);
    command
}

/// Read the monotonic clock for bounded process supervision.
#[must_use]
#[expect(
    clippy::disallowed_methods,
    reason = "Process deadlines use a monotonic clock."
)]
pub fn clock() -> std::time::Instant {
    std::time::Instant::now()
}

#[expect(
    clippy::disallowed_methods,
    reason = "The child status poll waits between attempts until the process exits or the deadline expires."
)]
fn wait_for(duration: std::time::Duration) {
    std::thread::park_timeout(duration);
}

pub(crate) mod kani_docker {
    use super::{Finished, command};
    use crate::kani_container::policy::{self, Completion};
    use std::cell::Cell;
    use std::ffi::{OsStr, OsString};
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, ExitStatus};
    use std::time::{Duration, Instant};

    const MAX_CAPTURE_BYTES: u64 = 4 * 1024 * 1024;
    const POLL: Duration = Duration::from_millis(10);
    const STOP_GRACE: &str = "1";
    const OWNER_FORMAT: &str = "{{index .Config.Labels \"jlreq.kani-owner\"}}";

    pub(crate) struct Job {
        started: Instant,
        name: String,
        owned: bool,
        endpoint: Option<String>,
        evidence: PathBuf,
        operation: Cell<usize>,
    }

    impl Job {
        pub(crate) fn new(root: &Path, started: Instant) -> io::Result<Self> {
            let evidence =
                crate::write::job_directory(root, || remaining(started, false).map(|_| ()))?;
            let name = evidence
                .file_name()
                .and_then(OsStr::to_str)
                .ok_or_else(|| io::Error::other("owned job directory has no UTF-8 identity"))?
                .to_owned();
            Ok(Self {
                started,
                name,
                owned: false,
                endpoint: None,
                evidence,
                operation: Cell::new(0),
            })
        }

        pub(crate) fn name(&self) -> &str {
            &self.name
        }

        pub(crate) fn check(&self) -> io::Result<()> {
            self.remaining(false).map(|_| ())
        }

        pub(crate) fn evidence(&self) -> &Path {
            &self.evidence
        }

        pub(crate) fn pin_local_endpoint(&mut self) -> io::Result<()> {
            if super::environment("DOCKER_HOST").is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "kani-container refuses a DOCKER_HOST override",
                ));
            }
            let context = match super::environment("DOCKER_CONTEXT") {
                Some(context) => context.into_string().map_err(|original| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!(
                            "Docker context is not UTF-8: {:?}",
                            original.as_encoded_bytes()
                        ),
                    )
                })?,
                None => require_context(&self.run(&["context", "show"].map(OsString::from))?)?,
            };
            if context.is_empty()
                || context.starts_with('-')
                || !context
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Docker context name is not supported",
                ));
            }
            let inspected = self.run(
                &[
                    "context",
                    "inspect",
                    "--format",
                    "{{json .Endpoints.docker.Host}}",
                    &context,
                ]
                .map(OsString::from),
            )?;
            let endpoint =
                crate::conform::Json::parse(&require_context(&inspected)?).map_err(|error| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("invalid Docker endpoint: {error:?}"),
                    )
                })?;
            let endpoint = endpoint.as_text().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Docker endpoint is not a string",
                )
            })?;
            validate_endpoint(endpoint)?;
            crate::write::file(
                &self.evidence.join("docker-endpoint.txt"),
                endpoint.as_bytes(),
            )?;
            self.endpoint = Some(endpoint.to_owned());
            Ok(())
        }

        fn remaining(&self, cleanup: bool) -> io::Result<Duration> {
            remaining(self.started, cleanup)
        }

        pub(crate) fn run(&self, arguments: &[OsString]) -> io::Result<Finished> {
            self.run_bounded(arguments, false)
        }

        pub(crate) fn create(&mut self, arguments: &[OsString]) -> io::Result<Finished> {
            let finished = self.run(arguments);
            match &finished {
                Ok(completed) if completed.succeeded() => {
                    self.owned = true;
                    finished
                },
                Ok(_) | Err(_) => {
                    let recovery = self.recover_owner();
                    preserve_primary(finished, recovery)
                },
            }
        }

        fn recover_owner(&mut self) -> io::Result<()> {
            let arguments = ["inspect", "--format", OWNER_FORMAT, &self.name].map(OsString::from);
            match self.run_bounded(&arguments, true) {
                Ok(finished) if finished.succeeded() => {
                    if finished.stdout_text()?.trim() == self.name {
                        self.owned = true;
                        Ok(())
                    } else {
                        Err(io::Error::other(
                            "Docker create did not recover an exact owned container",
                        ))
                    }
                },
                Ok(_) => Err(io::Error::other(
                    "Docker create failed; no exact owner was recoverable and delayed daemon completion remains unknown",
                )),
                Err(error) => Err(io::Error::new(
                    error.kind(),
                    format!("container ownership recovery unavailable: {error}"),
                )),
            }
        }

        fn run_bounded(&self, arguments: &[OsString], cleanup: bool) -> io::Result<Finished> {
            let limit =
                policy::operation_budget(self.started.elapsed(), cleanup).ok_or_else(expired)?;
            let captures = self.capture_paths()?;
            let mut child = self
                .docker_command(arguments)
                .stdout(crate::write::capture_file(&captures.stdout)?)
                .stderr(crate::write::capture_file(&captures.stderr)?)
                .spawn()?;
            let status = wait_client(&mut child, limit, &captures)?;
            captures.check()?;
            Ok(Finished {
                code: status.code(),
                stdout: fs::read(&captures.stdout)?,
                stderr: fs::read(&captures.stderr)?,
            })
        }

        fn capture_paths(&self) -> io::Result<Captures> {
            let ordinal = self.operation.get();
            self.operation.set(
                ordinal
                    .checked_add(1)
                    .ok_or_else(|| io::Error::other("Docker capture sequence overflow"))?,
            );
            Ok(Captures {
                stdout: self.evidence.join(format!("command-{ordinal}.stdout")),
                stderr: self.evidence.join(format!("command-{ordinal}.stderr")),
            })
        }

        fn docker_command(&self, arguments: &[OsString]) -> Command {
            let mut docker = command(OsStr::new("docker"), &[]);
            for variable in [
                "DOCKER_HOST",
                "DOCKER_CONTEXT",
                "DOCKER_TLS_VERIFY",
                "DOCKER_CERT_PATH",
            ] {
                docker.env_remove(variable);
            }
            if let Some(endpoint) = &self.endpoint {
                docker.args(["--host", endpoint]);
            }
            docker.args(arguments);
            docker
        }

        pub(crate) fn finish<T>(&mut self, primary: io::Result<T>) -> io::Result<T> {
            preserve_primary(primary, self.cleanup())
        }

        fn cleanup(&mut self) -> io::Result<()> {
            if !self.owned {
                return Ok(());
            }
            let mut failures = Vec::new();
            for arguments in [
                vec!["stop", "--time", STOP_GRACE],
                vec!["wait"],
                vec!["rm", "--force"],
            ] {
                let removing = arguments.first() == Some(&"rm");
                let mut arguments: Vec<_> = arguments.into_iter().map(OsString::from).collect();
                arguments.push(OsString::from(&self.name));
                match self.run_bounded(&arguments, true) {
                    Ok(finished) if finished.succeeded() => {
                        if removing {
                            self.owned = false;
                        }
                    },
                    Ok(finished) => failures.push(match finished.stderr_text() {
                        Ok(stderr) => format!("owned container cleanup failed: {stderr}"),
                        Err(error) => format!("owned container cleanup failed with invalid UTF-8: {error}; original capture is retained"),
                    }),
                    Err(error) => failures.push(format!("owned container cleanup failed: {error}")),
                }
            }
            if failures.is_empty() {
                self.owned = false;
                Ok(())
            } else {
                Err(io::Error::other(failures.join("\n")))
            }
        }
    }

    fn remaining(started: Instant, cleanup: bool) -> io::Result<Duration> {
        policy::remaining_budget(started.elapsed(), cleanup).ok_or_else(expired)
    }

    fn expired() -> io::Error {
        io::Error::new(
            io::ErrorKind::TimedOut,
            "kani-container exceeded its whole-job deadline",
        )
    }

    struct Captures {
        stdout: PathBuf,
        stderr: PathBuf,
    }

    impl Captures {
        fn check(&self) -> io::Result<()> {
            capture_limit(&self.stdout).and_then(|()| capture_limit(&self.stderr))
        }
    }

    fn wait_client(
        child: &mut Child,
        limit: Duration,
        captures: &Captures,
    ) -> io::Result<ExitStatus> {
        let started = super::clock();
        let outcome = loop {
            if let Err(error) = captures.check() {
                break Err(error);
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) if started.elapsed() < limit => super::wait_for(POLL),
                Ok(None) => {
                    break Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "bounded Docker command exceeded its deadline",
                    ));
                },
                Err(error) => break Err(error),
            }
        };
        match outcome {
            Ok(status) => Ok(status),
            Err(error) => {
                if let Err(cleanup_error) = child.kill() {
                    eprintln!("Docker client kill failed: {cleanup_error}");
                }
                if let Err(cleanup_error) = child.wait() {
                    eprintln!("Docker client wait failed: {cleanup_error}");
                }
                Err(io::Error::new(
                    error.kind(),
                    format!(
                        "{error}; captured output: {} and {}",
                        captures.stdout.display(),
                        captures.stderr.display()
                    ),
                ))
            },
        }
    }

    fn capture_limit(path: &Path) -> io::Result<()> {
        if fs::metadata(path)?.len() <= MAX_CAPTURE_BYTES {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Docker capture exceeded its host memory limit",
            ))
        }
    }

    fn require_context(finished: &Finished) -> io::Result<String> {
        if finished.succeeded() {
            finished.stdout_text().map(|text| text.trim().to_owned())
        } else {
            Err(io::Error::other(format!(
                "Docker context inspection failed: {}",
                finished.stderr_text()?
            )))
        }
    }

    fn validate_endpoint(endpoint: &str) -> io::Result<()> {
        let Some(socket) = endpoint.strip_prefix("unix://") else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "kani-container requires a local Unix Docker socket",
            ));
        };
        if Path::new(socket).is_absolute() && !socket.bytes().any(|byte| byte.is_ascii_control()) {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Docker socket path is not absolute",
            ))
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            if let Err(error) = self.cleanup() {
                eprintln!("kani-container cleanup: {error}");
            }
        }
    }

    pub(crate) fn registry() -> io::Result<Option<PathBuf>> {
        let home = super::environment("CARGO_HOME")
            .map(PathBuf::from)
            .or_else(|| super::environment("HOME").map(|home| PathBuf::from(home).join(".cargo")));
        let Some(registry) = home.map(|home| home.join("registry")) else {
            return Ok(None);
        };
        match fs::metadata(&registry) {
            Ok(metadata) if metadata.is_dir() => fs::canonicalize(registry).map(Some),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Cargo registry cache is not a directory",
            )),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn preserve_primary<T>(primary: io::Result<T>, cleanup: io::Result<()>) -> io::Result<T> {
        match policy::completion(primary, cleanup) {
            Completion::Passed(value) => Ok(value),
            Completion::Failed(error) => Err(error),
            Completion::BothFailed { primary, cleanup } => Err(io::Error::new(
                primary.kind(),
                format!("{primary}; cleanup also failed: {cleanup}"),
            )),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::{preserve_primary, validate_endpoint};
        use std::io;

        #[test]
        fn failed_cleanup_preserves_the_primary_timeout() -> io::Result<()> {
            let result: io::Result<()> = preserve_primary(
                Err(io::Error::new(io::ErrorKind::TimedOut, "proof timeout")),
                Err(io::Error::other("cleanup failed")),
            );
            match result {
                Err(error)
                    if error.kind() == io::ErrorKind::TimedOut
                        && error.to_string().contains("cleanup failed") =>
                {
                    Ok(())
                },
                Err(error) => Err(error),
                Ok(()) => Err(io::Error::other("timeout became success")),
            }
        }

        #[test]
        fn cleanup_failure_prevents_a_success_receipt() -> io::Result<()> {
            let result = preserve_primary(Ok(()), Err(io::Error::other("cleanup failed")));
            match result {
                Err(error) if error.kind() == io::ErrorKind::Other => Ok(()),
                Err(error) => Err(error),
                Ok(()) => Err(io::Error::other("cleanup failure became success")),
            }
        }

        #[test]
        fn remote_or_control_character_endpoints_are_refused() -> io::Result<()> {
            for endpoint in [
                "tcp://host:2375",
                "ssh://host",
                "unix://relative",
                "unix:///socket\n",
            ] {
                match validate_endpoint(endpoint) {
                    Err(error) if error.kind() == io::ErrorKind::InvalidInput => {},
                    Err(error) => return Err(error),
                    Ok(()) => return Err(io::Error::other("invalid endpoint was admitted")),
                }
            }
            Ok(())
        }
    }
}

fn command_without(
    directory: &Path,
    executable: &OsStr,
    arguments: &[&OsStr],
    removed: &[&str],
) -> Command {
    let mut command = command(executable, arguments);
    command.current_dir(directory);
    for variable in removed {
        command.env_remove(variable);
    }
    command
}

/// Run the program at `path` with `arguments`: a binary this program had Cargo build.
pub(crate) fn program(path: &Path, arguments: &[&OsStr]) -> io::Result<Finished> {
    command(path.as_os_str(), arguments)
        .output()
        .map(Finished::from)
}

/// Run a pinned verifier in its source directory without inherited tool overrides.
pub(crate) fn verifier(
    directory: &Path,
    executable: &OsStr,
    arguments: &[&OsStr],
    removed: &[&str],
) -> io::Result<Finished> {
    command_without(directory, executable, arguments, removed)
        .output()
        .map(Finished::from)
}

/// Native fixtures for the pinned Nextest inherited-output contract.
pub mod nextest_leaks {
    use std::fs;
    use std::io::{self, Read as _, Write as _};
    use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
    use std::path::Path;
    use std::process::{Child, ExitStatus, Output, Stdio};
    use std::time::{Duration, Instant};

    const DEADLINE: Duration = Duration::from_secs(10);
    const POLL: Duration = Duration::from_millis(5);
    const LEASE_ADDRESS: &str = "JLREQ_NEXTEST_LEASE_ADDRESS";
    const READY_ADDRESS: &str = "JLREQ_NEXTEST_READY_ADDRESS";
    const READY: [u8; 1] = [0x52];

    fn invalid(message: &str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidData, message)
    }

    /// Whether the test parent waits for its inherited-stderr holder.
    #[derive(Clone, Copy, Debug)]
    pub enum Fixture {
        /// Release and reap the holder before the test exits.
        Clean,
        /// Keep the holder alive until Nextest has reported its leak verdict.
        Leak,
    }

    impl Fixture {
        /// The exact ignored integration test selected by the supervisor.
        #[must_use]
        pub const fn name(self) -> &'static str {
            match self {
                Self::Clean => "fixture_clean_output",
                Self::Leak => "fixture_retained_stderr",
            }
        }
    }

    struct Deadline(Instant);

    impl Deadline {
        fn observe<T>(mut ready: impl FnMut() -> io::Result<Option<T>>) -> io::Result<T> {
            let deadline = Self(super::clock());
            loop {
                if let Some(value) = ready()? {
                    return Ok(value);
                }
                if deadline.0.elapsed() >= DEADLINE {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "native Nextest fixture exceeded its readiness deadline",
                    ));
                }
                super::wait_for(POLL);
            }
        }
    }

    struct OwnedChild(Option<Child>);

    impl OwnedChild {
        fn wait(&mut self) -> io::Result<ExitStatus> {
            let child = self.0.as_mut().ok_or_else(|| invalid("child released"))?;
            Deadline::observe(|| child.try_wait())
        }

        fn transfer_to_lease(mut self) {
            let transferred = self.0.take();
            drop(transferred);
        }
    }

    impl Drop for OwnedChild {
        fn drop(&mut self) {
            let Some(child) = self.0.as_mut() else {
                return;
            };
            match child.try_wait() {
                Ok(Some(_)) => {},
                Ok(None) | Err(_) => {
                    if let Err(error) = child.kill() {
                        eprintln!("fixture cleanup kill: {error}");
                    }
                    if let Err(error) = child.wait() {
                        eprintln!("fixture cleanup wait: {error}");
                    }
                },
            }
        }
    }

    fn listener() -> io::Result<TcpListener> {
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
    }

    fn bounded(stream: TcpStream) -> io::Result<TcpStream> {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(DEADLINE))?;
        stream.set_write_timeout(Some(DEADLINE))?;
        Ok(stream)
    }

    fn receive(listener: &TcpListener) -> io::Result<TcpStream> {
        listener.set_nonblocking(true)?;
        let stream = Deadline::observe(|| match listener.accept() {
            Ok((stream, _)) => Ok(Some(stream)),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(error) => Err(error),
        })?;
        bounded(stream)
    }

    fn connect(variable: &str) -> io::Result<TcpStream> {
        let value = super::environment(variable)
            .ok_or_else(|| invalid("fixture control endpoint is absent"))?;
        let address: SocketAddr = value
            .to_str()
            .ok_or_else(|| invalid("fixture endpoint is not UTF-8"))?
            .parse()
            .map_err(|error: std::net::AddrParseError| invalid(&error.to_string()))?;
        if !address.ip().is_loopback() {
            return Err(invalid("fixture control endpoint must be loopback"));
        }
        bounded(TcpStream::connect_timeout(&address, DEADLINE)?)
    }

    fn acknowledge(stream: &mut TcpStream) -> io::Result<()> {
        let mut observed = [0_u8; 1];
        stream.read_exact(&mut observed)?;
        if observed != READY {
            return Err(invalid(
                "fixture holder did not acknowledge inherited stderr",
            ));
        }
        Ok(())
    }

    /// Hold inherited stderr until the supervisor releases its lease.
    ///
    /// # Errors
    /// Returns endpoint, readiness, or lease errors.
    pub fn hold_stderr() -> io::Result<()> {
        let mut lease = connect(LEASE_ADDRESS)?;
        lease.write_all(&READY)?;
        let mut ready = connect(READY_ADDRESS)?;
        ready.write_all(&READY)?;
        drop(ready);
        let mut release = [0_u8; 1];
        match lease.read(&mut release) {
            Ok(0) => Ok(()),
            Ok(_) => Err(invalid("fixture lease may only be released by EOF")),
            Err(error) => Err(error),
        }
    }

    /// Start the exact ignored pipe holder in the current integration-test executable.
    ///
    /// # Errors
    /// Returns process, readiness, or cleanup errors.
    pub fn produce(fixture: Fixture) -> io::Result<()> {
        let ready = listener()?;
        let executable = std::env::current_exe()?;
        let child = super::command(executable.as_os_str(), &[])
            .args(["--ignored", "--exact", "fixture_pipe_holder", "--nocapture"])
            .env(READY_ADDRESS, ready.local_addr()?.to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()?;
        let mut owned = OwnedChild(Some(child));
        acknowledge(&mut receive(&ready)?)?;
        match fixture {
            Fixture::Clean => {
                if !owned.wait()?.success() {
                    return Err(invalid("clean fixture holder failed"));
                }
            },
            Fixture::Leak => owned.transfer_to_lease(),
        }
        Ok(())
    }

    /// Paths and profile for one exact native fixture invocation.
    #[derive(Clone, Copy, Debug)]
    pub struct Run<'a> {
        /// Workspace containing the maintained integration fixture.
        pub root: &'a Path,
        /// Actual configuration, or its deliberately faulty scratch copy.
        pub configuration: &'a Path,
        /// Either the default or CI profile.
        pub profile: &'a str,
        /// Clean completion or retained stderr.
        pub fixture: Fixture,
        /// Owned scratch directory for separate stdout and stderr captures.
        pub capture_directory: &'a Path,
    }

    fn release(held: &mut TcpStream) -> io::Result<()> {
        match held.shutdown(Shutdown::Write) {
            Ok(()) => {},
            Err(error) if error.kind() == io::ErrorKind::NotConnected => {},
            Err(error) => return Err(error),
        }
        let mut end = [0_u8; 1];
        if held.read(&mut end)? != 0 {
            return Err(invalid("native leak holder did not close after release"));
        }
        Ok(())
    }

    /// Run one fixture with a readiness barrier and release its stderr lease afterward.
    ///
    /// # Errors
    /// Returns invalid-profile, process, readiness, capture, or cleanup errors.
    pub fn observe(run: Run<'_>) -> io::Result<Output> {
        if !matches!(run.profile, "default" | "ci") {
            return Err(invalid("fixture profile must be default or ci"));
        }
        let lease = listener()?;
        let stdout = run.capture_directory.join("stdout");
        let stderr = run.capture_directory.join("stderr");
        let mut command = super::cargo_command_without(run.root, &[], &[]);
        command
            .args(["nextest", "run", "--color", "never", "--config-file"])
            .arg(run.configuration)
            .args([
                "--profile",
                run.profile,
                "-p",
                "xtask",
                "--test",
                "nextest_leaks",
                "--run-ignored",
                "only",
                "--no-tests=fail",
                "-E",
            ])
            .arg(format!("test(={})", run.fixture.name()))
            .env(LEASE_ADDRESS, lease.local_addr()?.to_string())
            .stdin(Stdio::null())
            .stdout(crate::write::capture_file(&stdout)?)
            .stderr(crate::write::capture_file(&stderr)?);
        let mut child = OwnedChild(Some(command.spawn()?));
        let mut held = receive(&lease)?;
        acknowledge(&mut held)?;
        if matches!(run.fixture, Fixture::Clean) {
            held.shutdown(Shutdown::Write)?;
        }
        let result = child.wait();
        let cleanup = release(&mut held);
        let status = match result {
            Ok(status) => {
                cleanup?;
                status
            },
            Err(primary) => {
                if let Err(error) = cleanup {
                    eprintln!("fixture lease cleanup: {error}");
                }
                return Err(primary);
            },
        };
        Ok(Output {
            status,
            stdout: fs::read(stdout)?,
            stderr: fs::read(stderr)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::path::Path;

    use super::{
        Finished, cargo, cargo_command_without, cargo_without, git, git_with_input, program,
        rustup_command_with_environment, rustup_command_without, tracked_paths,
    };
    use crate::shared::workspace_root;
    use crate::write::Scratch;

    #[test]
    fn git_reports_its_exit_code_and_both_streams() {
        let root = workspace_root().expect("the workspace root");
        let head = git(&root, &["rev-parse", "--verify", "HEAD"]).expect("git runs");
        assert!(
            head.succeeded(),
            "{}",
            head.stderr_text().expect("git writes UTF-8")
        );
        assert_eq!(head.stdout.trim_ascii().len(), 40, "{:?}", head.stdout);

        let refused = git(&root, &["rev-parse", "--verify", "no-such-revision"]).expect("git runs");
        assert!(!refused.succeeded());
        assert!(refused.code.is_some_and(|code| code != 0));
        assert_ne!(refused.stderr_text().expect("git writes UTF-8").trim(), "");
    }

    #[test]
    fn process_text_refuses_non_utf8_output() {
        let finished = Finished {
            code: Some(0),
            stdout: vec![0xff],
            stderr: vec![0xfe],
        };
        assert_eq!(
            finished
                .stdout_text()
                .expect_err("stdout is not UTF-8")
                .kind(),
            std::io::ErrorKind::InvalidData
        );
        assert_eq!(
            finished
                .stderr_text()
                .expect_err("stderr is not UTF-8")
                .kind(),
            std::io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn rustup_selection_is_explicit_and_verifier_overrides_are_removed() {
        let arguments = ["run", "nightly-2026-10-01", "cargo", "miri", "--version"].map(OsStr::new);
        let removed = crate::miri::REMOVED;
        let command = rustup_command_without(Path::new("."), &arguments, removed);
        assert_eq!(command.get_program(), OsStr::new("rustup"));
        assert_eq!(command.get_args().collect::<Vec<_>>(), arguments);
        assert_eq!(command.get_current_dir(), Some(Path::new(".")));
        for variable in removed {
            assert!(
                command
                    .get_envs()
                    .any(|(name, value)| { name == OsStr::new(variable) && value.is_none() })
            );
        }
        let sysroot = OsStr::new("target/miri-check/owned-sysroot");
        let isolated = rustup_command_with_environment(
            Path::new("."),
            &arguments,
            removed,
            &[("MIRI_SYSROOT", sysroot)],
        );
        assert!(
            isolated.get_envs().any(|(name, value)| {
                name == OsStr::new("MIRI_SYSROOT") && value == Some(sysroot)
            })
        );
        assert!(
            isolated
                .get_envs()
                .any(|(name, value)| { name == OsStr::new("MIRIFLAGS") && value.is_none() })
        );
    }

    #[test]
    fn tracked_paths_finds_a_tracked_file_and_only_under_its_pathspec() {
        let root = workspace_root().expect("the workspace root");
        let found = tracked_paths(&root, &["xtask/src/process.rs"]).expect("git lists");
        assert_eq!(found, ["xtask/src/process.rs"]);
        let everything = tracked_paths(&root, &[]).expect("git lists");
        assert!(everything.iter().any(|path| path == "Cargo.toml"));
        assert!(everything.iter().any(|path| path == "xtask/src/process.rs"));
        assert!(
            !everything.iter().any(|path| path.starts_with("target/")),
            "an ignored build directory is not part of the repository"
        );
    }

    #[test]
    fn tracked_paths_outside_a_repository_is_an_error_that_quotes_git() {
        let scratch = Scratch::new("process-outside", &[]).expect("a scratch directory");
        let error = tracked_paths(scratch.path(), &[]).expect_err("git refuses");
        assert!(
            error.to_string().starts_with("git ls-files failed: "),
            "{error}"
        );
    }

    #[test]
    fn tracked_paths_excludes_a_tracked_file_deleted_from_the_worktree() {
        let scratch = Scratch::new(
            "process-deleted",
            &[("kept.md", ""), ("deleted.md", ""), ("new.md", "")],
        )
        .expect("a scratch directory");
        let root = scratch.path();
        assert!(
            git(root, &["init", "--quiet"])
                .expect("git runs")
                .succeeded()
        );
        assert!(
            git(root, &["add", "kept.md", "deleted.md"])
                .expect("git runs")
                .succeeded()
        );
        crate::write::remove_file(&root.join("deleted.md")).expect("the tracked file is removed");

        let mut paths = tracked_paths(root, &["*.md"]).expect("git lists");
        paths.sort();
        assert_eq!(paths, ["kept.md", "new.md"]);
    }

    #[test]
    fn git_reads_what_it_is_given_on_standard_input() {
        let root = workspace_root().expect("the workspace root");
        let answered = git_with_input(
            &root,
            &["check-ignore", "--no-index", "--stdin"],
            "spec/upstream/\nCargo.toml\n".to_owned(),
        )
        .expect("git runs");
        assert_eq!(
            answered.code,
            Some(0),
            "{}",
            answered.stderr_text().expect("git writes UTF-8")
        );
        assert_eq!(
            answered.stdout_text().expect("git writes UTF-8"),
            "spec/upstream/\n"
        );
    }

    #[test]
    fn cargo_runs_in_the_directory_it_is_given_with_the_environment_it_is_given() {
        let root = workspace_root().expect("the workspace root");
        let located = cargo(
            &root.join("xtask"),
            &[
                OsStr::new("locate-project"),
                OsStr::new("--message-format=plain"),
            ],
            &[("CARGO_TERM_COLOR", OsStr::new("never"))],
        )
        .expect("cargo runs");
        assert!(
            located.succeeded(),
            "{}",
            located.stderr_text().expect("Cargo writes UTF-8")
        );
        let manifest = located.stdout_text().expect("Cargo writes UTF-8");
        assert_eq!(
            Path::new(manifest.trim()),
            root.join("xtask").join("Cargo.toml")
        );
    }

    #[test]
    fn cargo_without_a_variable_runs_in_the_directory_it_is_given() {
        let root = workspace_root().expect("the workspace root");
        let located = cargo_without(
            &root.join("xtask"),
            &[
                OsStr::new("locate-project"),
                OsStr::new("--message-format=plain"),
            ],
            &["RUSTFLAGS"],
        )
        .expect("cargo runs");
        assert!(
            located.succeeded(),
            "{}",
            located.stderr_text().expect("Cargo writes UTF-8")
        );
        assert_eq!(
            Path::new(located.stdout_text().expect("Cargo writes UTF-8").trim()),
            root.join("xtask").join("Cargo.toml")
        );

        let refused = cargo_without(&root, &[OsStr::new("no-such-subcommand")], &["RUSTFLAGS"])
            .expect("cargo runs");
        assert!(!refused.succeeded());
    }

    #[test]
    fn cargo_without_a_variable_takes_it_out_of_the_environment_and_nothing_else() {
        let root = workspace_root().expect("the workspace root");
        let command = cargo_command_without(
            &root,
            &[OsStr::new("kani"), OsStr::new("--version")],
            &["RUSTFLAGS", "RUSTDOCFLAGS"],
        );
        let mut changed: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
        changed.sort_unstable();
        assert_eq!(
            changed,
            [
                (OsStr::new("RUSTDOCFLAGS"), None),
                (OsStr::new("RUSTFLAGS"), None)
            ],
            "each variable named is removed, rather than set to nothing, and no other is touched"
        );
        assert_eq!(command.get_current_dir(), Some(root.as_path()));
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            [OsStr::new("kani"), OsStr::new("--version")]
        );
    }

    #[test]
    fn a_program_runs_with_its_arguments_and_a_missing_one_is_an_error() {
        let version = program(Path::new("git"), &[OsStr::new("--version")]).expect("git runs");
        assert!(
            version.succeeded(),
            "{}",
            version.stderr_text().expect("git writes UTF-8")
        );
        assert!(version.stdout.starts_with(b"git version "));

        let scratch = Scratch::new("process-missing", &[]).expect("a scratch directory");
        let missing = program(&scratch.path().join("no-such-program"), &[OsStr::new("x")]);
        assert!(missing.is_err(), "{missing:?}");
    }
}
