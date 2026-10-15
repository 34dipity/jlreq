// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Output;

pub(super) use xtask::nextest_leaks::{Fixture, hold_stderr, produce};
use xtask::nextest_leaks::{Run, observe};
use xtask::write::Scratch;

const FAIL_POLICY: &str = "leak-timeout = { period = \"200ms\", result = \"fail\" }";
const PASS_POLICY: &str = "leak-timeout = { period = \"200ms\", result = \"pass\" }";
const RUN_FAILURE: i32 = 100;

pub(super) fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(super) struct Capture(Output);

impl Capture {
    fn require(&self, accepted: bool) -> io::Result<()> {
        if !accepted {
            return Err(invalid(&format!(
                "native Nextest verdict mismatch: {:?}",
                self.0
            )));
        }
        let mut summaries = self
            .stderr()?
            .lines()
            .filter_map(|line| line.trim().strip_prefix("Summary ["));
        let exact_count = matches!(summaries.next().and_then(|summary| summary.split_once("] ")),
            Some((_, result)) if result.starts_with("1 test run:"));
        if !exact_count || summaries.next().is_some() {
            return Err(invalid(
                "native Nextest did not execute exactly one fixture",
            ));
        }
        Ok(())
    }

    fn stderr(&self) -> io::Result<&str> {
        std::str::from_utf8(&self.0.stderr).map_err(|error| invalid(&error.to_string()))
    }

    pub(super) fn require_pass(&self) -> io::Result<()> {
        let stderr = self.stderr()?;
        self.require(
            self.0.status.success() && stderr.contains("PASS [") && !stderr.contains("LEAK"),
        )
    }

    pub(super) fn reject_multiple_fixture_count(&self) -> io::Result<()> {
        let mut changed = self.0.clone();
        changed.stderr = self
            .stderr()?
            .replacen("1 test run:", "11 test run:", 1)
            .into_bytes();
        match Self(changed).require_pass() {
            Err(error) if error.kind() == io::ErrorKind::InvalidData => Ok(()),
            Err(error) => Err(error),
            Ok(()) => Err(invalid(
                "multiple fixture count escaped the exact native census",
            )),
        }
    }

    pub(super) fn require_leak_failure(&self) -> io::Result<()> {
        let stderr = self.stderr()?;
        self.require(
            self.0.status.code() == Some(RUN_FAILURE)
                && stderr.contains("LEAK-FAIL [")
                && stderr.contains("exited with code 0, but leaked handles"),
        )
    }

    pub(super) fn require_passing_leak(&self) -> io::Result<()> {
        let stderr = self.stderr()?;
        self.require(
            self.0.status.success() && stderr.contains("LEAK [") && !stderr.contains("LEAK-FAIL"),
        )
    }
}

pub(super) struct Session {
    label: String,
    scratch: Scratch,
    root: PathBuf,
    configuration: PathBuf,
    original: String,
}

impl Session {
    pub(super) fn new(label: &str) -> io::Result<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or_else(|| invalid("xtask has no workspace parent"))?
            .to_path_buf();
        let configuration = root.join(".config/nextest.toml");
        Ok(Self {
            label: label.to_owned(),
            scratch: Scratch::empty(&format!("nextest-leaks-{label}"))?,
            original: fs::read_to_string(&configuration)?,
            root,
            configuration,
        })
    }

    pub(super) fn configuration(&self) -> &Path {
        &self.configuration
    }

    pub(super) fn permissive_configuration(&self) -> io::Result<PathBuf> {
        if self.original.matches(FAIL_POLICY).count() != 1 {
            return Err(invalid("exact leak-fail policy is absent or ambiguous"));
        }
        let path = self.scratch.path().join("permissive.toml");
        xtask::write::file(
            &path,
            self.original
                .replacen(FAIL_POLICY, PASS_POLICY, 1)
                .as_bytes(),
        )?;
        Ok(path)
    }

    pub(super) fn require_unchanged_configuration(&self) -> io::Result<()> {
        if fs::read_to_string(&self.configuration)? != self.original {
            return Err(invalid(
                "native gate configuration changed during the control",
            ));
        }
        Ok(())
    }

    pub(super) fn run(
        &self,
        profile: &str,
        fixture: Fixture,
        configuration: &Path,
    ) -> io::Result<Capture> {
        let captured = Capture(observe(Run {
            root: &self.root,
            configuration,
            profile,
            fixture,
            capture_directory: self.scratch.path(),
        })?);
        eprintln!(
            "native Nextest {}/{profile}/{} config={}:\n{}",
            self.label,
            fixture.name(),
            configuration.display(),
            captured.stderr()?
        );
        Ok(captured)
    }
}
