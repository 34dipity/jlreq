// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Online dependency checks clone `RustSec` into a fresh owned directory on every run.

use std::ffi::OsStr;
use std::io;

use crate::{process, shared, write};

pub(crate) const GATE: shared::Gate = shared::Gate {
    name: "deny",
    purpose: "fresh RustSec advisories and the unchanged dependency bans, licenses and sources policy pass",
    reference: "deny.toml",
    run,
};

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    if !arguments.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "deny accepts no arguments",
        ));
    }
    let root = shared::workspace_root()?;
    let scratch = write::Scratch::exclusive("deny", || Ok(()))?;
    let database = scratch.path().join("advisories");
    let command_arguments = [
        "deny",
        "--all-features",
        "check",
        "advisories",
        "bans",
        "licenses",
        "sources",
    ]
    .map(OsStr::new);
    let output = process::cargo(
        &root,
        &command_arguments,
        &[("JLREQ_DENY_DB_PATH", database.as_os_str())],
    )?;
    print!("{}", output.stdout_text()?);
    eprint!("{}", output.stderr_text()?);
    if !output.succeeded() {
        return Err(io::Error::other(format!(
            "cargo-deny failed with status {:?}",
            output.code
        )));
    }
    Ok(Vec::new())
}
