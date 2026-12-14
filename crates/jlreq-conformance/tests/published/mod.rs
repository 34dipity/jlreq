// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde_json::Value;

/// Read each published request with its identifier and expected response.
pub(crate) fn cases() -> std::io::Result<Vec<(String, Value, Value)>> {
    include_str!("../../suite.ndjson")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let case = crate::common::parse_json(line)?;
            let field = |name: &str| {
                case.get(name)
                    .ok_or_else(|| std::io::Error::other(format!("missing suite field {name}")))
            };
            let id = field("id")?
                .as_str()
                .ok_or_else(|| std::io::Error::other("expected a string case identifier"))?;
            Ok((
                id.to_owned(),
                field("request")?.clone(),
                field("expected")?.clone(),
            ))
        })
        .collect()
}
