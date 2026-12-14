// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! File operations for recorded layout fixtures.

use std::{fs, io, path::Path};

pub(super) const BLESS: &str = "JLREQ_BLESS";

#[expect(
    clippy::disallowed_methods,
    reason = "Only the fixture runner reads the request to replace golden files."
)]
pub(super) fn blessing() -> bool {
    std::env::var_os(BLESS).is_some()
}

#[expect(
    clippy::disallowed_methods,
    reason = "The fixture runner creates the output directory for its recorded files."
)]
pub(super) fn directory(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

#[expect(
    clippy::disallowed_methods,
    reason = "The fixture runner replaces a recorded file only during an explicit update."
)]
pub(super) fn record(path: &Path, contents: &[u8]) -> io::Result<()> {
    fs::write(path, contents)
}
