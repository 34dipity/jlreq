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

#[test]
fn a_peer_path_with_spaces_selects_one_program() {
    let path = Path::new("reference engines/jlreq");
    let command = executable(path);
    assert_eq!(command.get_program(), path.as_os_str());
    assert_eq!(command.get_args().len(), 0);
}
