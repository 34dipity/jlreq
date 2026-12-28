// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Validate the probe registry before using any name to capture responses.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::path::Path;
use std::process::Stdio;

use super::invalid;
use crate::{command, write};

pub(super) fn kinds(list: &str) -> io::Result<Vec<&str>> {
    let groups: Vec<_> = list.lines().collect();
    if groups.len() != 14 {
        return Err(invalid(format!(
            "the paragraph census requires 14 kinds, found {}",
            groups.len()
        )));
    }
    let mut seen = BTreeSet::new();
    for &group in &groups {
        if group.is_empty()
            || !group
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(invalid(format!("invalid census kind {group:?}")));
        }
        if !seen.insert(group) {
            return Err(invalid(format!("duplicate census kind {group}")));
        }
    }
    Ok(groups)
}

pub(super) fn capture(
    executable: &str,
    args: &[&str],
    input: Option<&Path>,
    output: &Path,
) -> io::Result<()> {
    let source = match input {
        Some(path) => Stdio::from(File::open(path)?),
        None => Stdio::null(),
    };
    let status = command(OsStr::new(executable), &[])
        .args(args)
        .stdin(source)
        .stdout(write::capture_file(output)?)
        .status()
        .map_err(|error| io::Error::new(error.kind(), format!("{executable}: {error}")))?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "{executable} failed with {status} writing {}",
            output.display()
        )));
    }
    Ok(())
}
