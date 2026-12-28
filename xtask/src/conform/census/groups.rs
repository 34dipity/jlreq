// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Validate the probe registry before using any name to capture responses.

use std::collections::BTreeSet;
use std::io;

use super::invalid;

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
