// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Identify the source tree without making a tracked file depend on its own commit.

use std::io;
use std::path::Path;

use super::invalid;
use crate::process;

pub(super) fn revision(root: &Path) -> io::Result<String> {
    let head = process::git(root, &["rev-parse", "--verify", "HEAD"])?;
    if !head.succeeded() {
        return Err(invalid(format!(
            "git rev-parse failed: {}",
            head.stderr_text()?
        )));
    }
    let hash = head.stdout_text()?.trim();
    if !matches!(hash.len(), 40 | 64)
        || !hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(invalid("git did not return a full revision".to_owned()));
    }
    let status = process::git(root, &["status", "--porcelain", "--untracked-files=normal"])?;
    if !status.succeeded() {
        return Err(invalid(format!(
            "git status failed: {}",
            status.stderr_text()?
        )));
    }
    if status.stdout.is_empty() {
        Ok(hash.to_owned())
    } else {
        Ok(format!("{hash}-dirty"))
    }
}
