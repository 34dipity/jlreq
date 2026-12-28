// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Separate comparable measurements from the revision of a particular run.

use std::io;

use super::{PROTOCOL, SPECIFICATION, engines::Engine, invalid, pairs};
use crate::shared::{SPDX_LICENSE_TAG, checked_total};

const MINIMUM: usize = 328_013;
pub(super) type Row<'a> = (&'a str, usize, Vec<usize>);

pub(super) fn requests(count: usize) -> String {
    if count == 1 {
        "1 request".to_owned()
    } else {
        format!("{count} requests")
    }
}

fn header(labels: &[(&str, &str)]) -> String {
    let pairs = labels
        .iter()
        .map(|(a, b)| format!("{a} ↔ {b}"))
        .collect::<Vec<_>>();
    let rules = " ---: |".repeat(labels.len());
    format!(
        "<!--\nSPDX-FileCopyrightText: 2026 jlreq contributors\n\n{SPDX_LICENSE_TAG} MIT OR Apache-2.0\n-->\n\
        # Conformance census summary\n\n\
        Run `just census-all` to check the figures.\n\n\
        Protocol `{PROTOCOL}`, specification `{SPECIFICATION}`.\n\n\
        | Census | Cases | {} |\n| --- | ---: |{rules}",
        pairs.join(" | ")
    )
}

pub(super) fn render(
    columns: &[Engine<'_>],
    rows: &[Row<'_>],
) -> io::Result<(String, Vec<String>)> {
    let labels = pairs(columns);
    let mut lines = vec![header(&labels)];
    let mut totals = vec![0_usize; labels.len()];
    for (kind, cases, counts) in rows {
        if counts.len() != labels.len() || counts.iter().any(|n| n > cases) {
            return Err(invalid(format!("invalid pair counts for {kind}")));
        }
        for (total, count) in totals.iter_mut().zip(counts) {
            *total = total
                .checked_add(*count)
                .ok_or_else(|| invalid("difference count overflow".to_owned()))?;
        }
        let cells = counts
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(" | ");
        lines.push(format!("| `{kind}` | {cases} | {cells} |"));
    }
    let mut findings = Vec::new();
    let cases = checked_total(rows.iter().map(|row| row.1))
        .ok_or_else(|| invalid("case count overflow".to_owned()))?;
    if cases < MINIMUM {
        findings.push(format!(
            "expected at least {MINIMUM} cases, generated {cases}"
        ));
    }
    let mut cells = Vec::new();
    for ((first, second), count) in labels.iter().zip(totals) {
        if count != 0 {
            findings.push(format!(
                "{first} and {second} differ on {}",
                requests(count)
            ));
        }
        cells.push(format!("**{count}**"));
    }
    lines.push(format!(
        "| **Total** | **{cases}** | {} |\n",
        cells.join(" | ")
    ));
    Ok((lines.join("\n"), findings))
}
