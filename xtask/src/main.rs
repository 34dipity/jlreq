// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The `xtask` command: reads which task to run and hands it to the library's gate of that name.
//!
//! Argument parsing and dispatch are all this file holds.
//! The gates, the table enumerating them and the usage message are the library's (`src/lib.rs`).

use std::process::ExitCode;

fn main() -> ExitCode {
    #[expect(
        clippy::disallowed_methods,
        reason = "The entry point reads command line arguments once for the task dispatcher."
    )]
    let mut arguments = std::env::args().skip(1);
    let Some(task) = arguments.next() else {
        eprint!("{}", xtask::usage());
        return ExitCode::FAILURE;
    };
    let Some(gate) = xtask::gate(&task) else {
        eprintln!("xtask: unknown task `{task}`");
        eprint!("{}", xtask::usage());
        return ExitCode::FAILURE;
    };
    gate.report(&arguments.collect::<Vec<String>>())
}
