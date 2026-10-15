// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Dependency checks use fresh owned databases without falling back after an update failure.

#![cfg(unix)]

mod check_support;

use check_support::{ensure, ensure_eq};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Output;
use xtask::{command, write};

const DATABASE_ENVIRONMENT: &str = "JLREQ_DENY_DB_PATH";
const CLONE_FAILURE_STATUS: i32 = 42;
const EXECUTABLE_PERMISSIONS: u32 = 0o755;

struct DenyFixture {
    scratch: write::Scratch,
    cargo: PathBuf,
    shared: PathBuf,
    record: PathBuf,
}

impl DenyFixture {
    #[track_caller]
    fn new(body: &str) -> io::Result<Self> {
        let caller = std::panic::Location::caller();
        let scratch = write::Scratch::empty(&format!("deny-test-{}", caller.line()))?;
        let cargo = scratch.path().join("cargo");
        write::file(&cargo, format!("#!/bin/sh\nset -eu\n{body}\n").as_bytes())?;
        let mut permissions = fs::metadata(&cargo)?.permissions();
        permissions.set_mode(EXECUTABLE_PERMISSIONS);
        fs::set_permissions(&cargo, permissions)?;
        let shared = scratch.path().join("shared-cache");
        write::file(&shared.join("evidence"), b"pre-existing changes\n")?;
        let record = scratch.path().join("invocations");
        Ok(Self {
            scratch,
            cargo,
            shared,
            record,
        })
    }

    fn run(&self, arguments: &[&str]) -> io::Result<Output> {
        command(OsStr::new(env!("CARGO_BIN_EXE_xtask")), &[])
            .arg("deny")
            .args(arguments)
            .env("CARGO", &self.cargo)
            .env(DATABASE_ENVIRONMENT, &self.shared)
            .env("DENY_TEST_SHARED", &self.shared)
            .env("DENY_TEST_RECORD", &self.record)
            .env("TMPDIR", self.scratch.path())
            .output()
    }
}

fn diagnostic(output: &Output) -> io::Result<String> {
    String::from_utf8(output.stderr.clone()).map_err(io::Error::other)
}

fn missing(path: &Path) -> io::Result<bool> {
    match fs::metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Ok(_) => Ok(false),
        Err(error) => Err(error),
    }
}

#[test]
fn every_run_owns_a_fresh_database_and_preserves_the_complete_online_check() -> io::Result<()> {
    let fixture = DenyFixture::new(
        "test \"$*\" = 'deny --all-features check advisories bans licenses sources'\n\
         test \"$JLREQ_DENY_DB_PATH\" != \"$DENY_TEST_SHARED\"\n\
         test ! -e \"$JLREQ_DENY_DB_PATH\"\n\
         printf '%s\\n' \"$JLREQ_DENY_DB_PATH\" >> \"$DENY_TEST_RECORD\"\n\
         mkdir \"$JLREQ_DENY_DB_PATH\"\n\
         printf 'fresh database checked\\n'",
    )?;
    let first = fixture.run(&[])?;
    ensure!(first.status.success(), "{}", diagnostic(&first)?);
    let first_database = fs::read_to_string(&fixture.record)?;
    let second = fixture.run(&[])?;
    ensure!(second.status.success(), "{}", diagnostic(&second)?);
    let recorded = fs::read_to_string(&fixture.record)?;
    let mut paths = recorded.lines();
    let first_path = paths
        .next()
        .ok_or_else(|| io::Error::other("no first database"))?;
    let second_path = paths
        .next()
        .ok_or_else(|| io::Error::other("no second database"))?;
    ensure_eq!(first_database.trim(), first_path);
    ensure!(first_path != second_path, "{recorded}");
    ensure!(paths.next().is_none(), "{recorded}");
    ensure!(missing(Path::new(first_path))?, "{first_path}");
    ensure!(missing(Path::new(second_path))?, "{second_path}");
    ensure_eq!(
        fs::read_to_string(fixture.shared.join("evidence"))?,
        "pre-existing changes\n"
    );
    let reported = String::from_utf8(second.stdout).map_err(io::Error::other)?;
    ensure!(reported.contains("fresh database checked"));
    Ok(())
}

#[test]
fn a_failed_dependency_tool_refuses_the_check_without_using_the_existing_cache() -> io::Result<()> {
    let fixture = DenyFixture::new(
        "test ! -e \"$JLREQ_DENY_DB_PATH\"\n\
         printf '%s\\n' \"$JLREQ_DENY_DB_PATH\" > \"$DENY_TEST_RECORD\"\n\
         printf 'injected RustSec clone failure\\n' >&2\nexit 42",
    )?;
    let output = fixture.run(&[])?;
    let said = diagnostic(&output)?;
    ensure!(!output.status.success(), "{said}");
    ensure!(said.contains("injected RustSec clone failure"), "{said}");
    ensure!(
        said.contains(&format!("Some({CLONE_FAILURE_STATUS})")),
        "{said}"
    );
    let database = fs::read_to_string(&fixture.record)?;
    ensure!(missing(Path::new(database.trim()))?, "{database}");
    ensure_eq!(
        fs::read_to_string(fixture.shared.join("evidence"))?,
        "pre-existing changes\n"
    );
    Ok(())
}

#[test]
fn invalid_arguments_are_refused_before_the_dependency_tool_runs() -> io::Result<()> {
    let fixture = DenyFixture::new("printf 'unexpected invocation\\n' > \"$DENY_TEST_RECORD\"")?;
    let output = fixture.run(&["--offline"])?;
    let said = diagnostic(&output)?;
    ensure!(!output.status.success(), "{said}");
    ensure!(said.contains("deny accepts no arguments"), "{said}");
    ensure!(missing(&fixture.record)?);
    Ok(())
}
