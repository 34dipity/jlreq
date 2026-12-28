// SPDX-FileCopyrightText: 2026 jlreq contributors

// SPDX-License-Identifier: MIT OR Apache-2.0

//! Start the runner or a layout engine for a protocol test.

use std::{path::Path, process::Command};

#[expect(
    clippy::disallowed_methods,
    reason = "The protocol fixture starts the selected engine or runner as a child process."
)]
pub(crate) fn executable(path: &Path) -> Command {
    Command::new(path)
}
