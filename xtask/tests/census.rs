// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Census comparisons distinguish genuine differences from tool failures.

#![cfg(unix)]

mod check_support;

use check_support::{ensure, ensure_eq};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Output;
use xtask::{command, environment, write};

fn executable(path: &Path, text: &str) -> io::Result<()> {
    write::file(path, text.as_bytes())?;
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions)
}

struct Census {
    root: write::Scratch,
    path: OsString,
}

impl Census {
    #[track_caller]
    fn new(diff: &str) -> io::Result<Self> {
        let caller = std::panic::Location::caller();
        let root = write::Scratch::empty(&format!("census-{}", caller.line()))?;
        let commands = root.path().join("bin");
        write::directory(&commands)?;
        executable(&commands.join("diff"), &format!("#!/bin/sh\n{diff}\n"))?;
        executable(
            &root.path().join("probe"),
            "#!/bin/sh\nset -eu\ncase $1 in\n\
             kinds) printf 'kind%02d\\n' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 ;;\n\
             generate) printf '%s\\n' '{\"request\":1}' ;;\n\
             normalize) cat ;;\n\
             *) exit 2 ;;\nesac\n",
        )?;
        for (name, answer) in [("first", "{\"advance\":1}"), ("second", "{\"advance\":2}")] {
            executable(
                &root.path().join(name),
                &format!("#!/bin/sh\ncat > /dev/null\nprintf '%s\\n' '{answer}'\n"),
            )?;
        }
        let mut paths = vec![commands];
        paths.extend(std::env::split_paths(
            &environment("PATH").unwrap_or_default(),
        ));
        Ok(Self {
            root,
            path: std::env::join_paths(paths).map_err(io::Error::other)?,
        })
    }

    fn run(&self) -> io::Result<Output> {
        command(OsStr::new("sh"), &[])
            .arg(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../engines/census-all.sh"))
            .args([
                "./probe",
                "committed.md",
                "First=./first",
                "Second=./second",
            ])
            .current_dir(self.root.path())
            .env("PATH", &self.path)
            .output()
    }
}

fn diagnostic(output: &Output) -> io::Result<String> {
    String::from_utf8(output.stderr.clone()).map_err(io::Error::other)
}

#[test]
fn a_difference_keeps_the_actual_diff_and_fails_the_census() -> io::Result<()> {
    let census = Census::new("exec /usr/bin/diff \"$@\"")?;
    let output = census.run()?;
    let said = diagnostic(&output)?;
    ensure_eq!(output.status.code(), Some(1), "{said}");
    ensure!(said.contains("differs between First and Second"), "{said}");
    let difference = fs::read_to_string(
        census
            .root
            .path()
            .join("target/census/kind01.first-second.diff"),
    )?;
    ensure!(difference.contains("{\"advance\":1}"), "{difference}");
    ensure!(difference.contains("{\"advance\":2}"), "{difference}");
    Ok(())
}

#[test]
fn a_diff_tool_failure_keeps_its_status_and_diagnostic() -> io::Result<()> {
    let census = Census::new("echo 'injected diff failure' >&2; exit 2")?;
    let output = census.run()?;
    let said = diagnostic(&output)?;
    ensure_eq!(output.status.code(), Some(2), "{said}");
    ensure!(said.contains("injected diff failure"), "{said}");
    ensure!(said.contains("diff failed with status 2"), "{said}");
    ensure!(!said.contains("differs between"), "{said}");
    Ok(())
}

#[test]
fn diff_cannot_claim_equality_after_cmp_found_a_difference() -> io::Result<()> {
    let census = Census::new("exit 0")?;
    let output = census.run()?;
    let said = diagnostic(&output)?;
    ensure_eq!(output.status.code(), Some(1), "{said}");
    ensure!(
        said.contains("diff reported equality after cmp failed"),
        "{said}"
    );
    ensure!(!said.contains("differs between"), "{said}");
    Ok(())
}
