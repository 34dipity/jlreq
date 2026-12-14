// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Process and temporary file operations for protocol fixtures.

use std::{fs, io, path::Path, process::Command};

#[expect(
    clippy::disallowed_methods,
    reason = "The protocol fixture starts the selected engine or runner as a child process."
)]
pub(super) fn executable(path: &Path) -> Command {
    Command::new(path)
}

pub(super) fn conformance() -> Command {
    executable(Path::new(env!("CARGO_BIN_EXE_jlreq-conformance")))
}

#[expect(
    clippy::disallowed_methods,
    reason = "The protocol fixture removes its temporary suite after collecting the child output."
)]
pub(super) fn remove_suite(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}
