// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde_json::Value;

/// Read the paragraph requests for composition, measurement, and tracing.
pub(crate) fn paragraphs() -> std::io::Result<Vec<(String, Value, Value)>> {
    paragraphs_in(include_str!("../../suite.ndjson"))
}

pub(crate) fn paragraphs_in(source: &str) -> std::io::Result<Vec<(String, Value, Value)>> {
    let mut paragraphs = Vec::new();
    for line in source.lines().filter(|line| !line.trim().is_empty()) {
        let case = crate::common::parse_json(line)?;
        let field = |name: &str| {
            case.get(name)
                .ok_or_else(|| std::io::Error::other(format!("missing suite field {name}")))
        };
        let id = field("id")?
            .as_str()
            .ok_or_else(|| std::io::Error::other("expected a string case identifier"))?;
        let request = field("request")?;
        let expected = field("expected")?;
        match (field("protocol")?.as_str(), request.get("blocks")) {
            (Some("jlreq.conformance.document/1"), Some(Value::Array(_))) => {},
            (Some("jlreq.conformance.paragraph/1"), None) => {
                paragraphs.push((id.to_owned(), request.clone(), expected.clone()));
            },
            _ => {
                return Err(std::io::Error::other(format!(
                    "{id}: unexpected protocol or request"
                )));
            },
        }
    }
    Ok(paragraphs)
}
