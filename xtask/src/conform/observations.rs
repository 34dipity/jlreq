// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Project the wire result onto measurable facts in the reviewed examples.
//!
//! Omitted coordinates mean contiguous glyphs on the ordinary baseline.
//! Omitted advances mean the measured advances of the request.

use super::{Json, difference_between};

fn number(value: &Json, name: &str) -> Option<i64> {
    value.get(name)?.as_integer()
}

pub(super) fn span(value: &Json) -> Option<(i64, i64)> {
    let [start, end] = value.get("range")?.as_array()? else {
        return None;
    };
    Some((start.as_integer()?, end.as_integer()?))
}

fn entries<'a>(value: &'a Json, name: &str) -> Option<&'a [Json]> {
    value.get(name)?.as_array()
}

#[derive(Default)]
struct Measurements {
    lines: Vec<String>,
    advances: Vec<String>,
    inline: Vec<String>,
    block: Vec<String>,
    orientations: String,
    attachments: Vec<String>,
    trims: Vec<String>,
    diagnostics: Vec<String>,
}

struct Cursor<'a> {
    inline: i64,
    block: i64,
    mode: &'a str,
}

impl Measurements {
    fn cluster(&mut self, original: &Json, placed: &Json, cursor: &mut Cursor<'_>) -> Option<()> {
        let index = number(placed.get("origin")?, "cluster")?;
        if usize::try_from(index) != Ok(self.orientations.len()) || span(placed)? != span(original)?
        {
            return None;
        }
        let transform = placed.get("transform")?.as_text()?;
        let (orientation, direction) = match transform {
            "identity" => ('I', cursor.mode),
            "rotate-clockwise" => ('R', cursor.mode),
            "tate-chu-yoko" => ('T', "horizontal-tb"),
            _ => return None,
        };
        if placed.get("writing_mode")?.as_text()? != direction {
            return None;
        }
        self.orientations.push(orientation);
        let advance = number(placed, "advance")?;
        for (list, value, default) in [
            (&mut self.advances, advance, number(original, "advance")?),
            (&mut self.inline, number(placed, "inline")?, cursor.inline),
            (&mut self.block, number(placed, "block")?, cursor.block),
        ] {
            if value != default {
                list.push(format!("{index}:{value}"));
            }
        }
        cursor.inline = number(placed, "inline")?.checked_add(advance)?;
        Some(())
    }

    fn attachments(&mut self, line: &Json, mode: &str) -> Option<()> {
        for attachment in entries(line, "attachments")? {
            if attachment.get("writing_mode")?.as_text()? != mode
                || attachment.get("transform")?.as_text()? != "identity"
            {
                return None;
            }
            let x = number(attachment, "inline")?;
            let y = number(attachment, "block")?;
            let width = number(attachment.get("size")?, "inline")?;
            let symbol = attachment.get("symbol")?;
            let mark = if symbol == &Json::Nothing {
                ""
            } else {
                symbol.as_text()?
            };
            self.attachments.push(format!("{mark}{x}:{y}:{width}"));
        }
        for trim in entries(line, "trims")? {
            let side = match trim.get("side")?.as_text()? {
                "before" => '<',
                "after" => '>',
                _ => return None,
            };
            if trim.get("rule")?.as_text()? != "3.1.2" {
                return None;
            }
            let index = number(trim, "cluster")?;
            let amount = number(trim, "amount")?;
            self.trims.push(format!("{index}{side}{amount}"));
        }
        Some(())
    }

    fn diagnostics(&mut self, result: &Json) -> Option<()> {
        for warning in entries(result, "diagnostics")? {
            let code = warning.get("code")?.as_text()?.strip_prefix("layout.")?;
            let rule = match code {
                "overfull" => "3.8.1",
                "widow" => "3.5.4",
                "frame-contradicts-advance" => "3.1.2",
                _ => return None,
            };
            if warning.get("severity")?.as_text()? != "warning"
                || warning.get("jlreq")?.as_text()? != rule
            {
                return None;
            }
            let (start, end) = span(warning)?;
            self.diagnostics.push(format!("{code}:{start}-{end}"));
        }
        Some(())
    }

    fn render(&self) -> String {
        let mut parts = vec![self.lines.join(",")];
        if self.orientations.contains(['T', 'R']) {
            parts.push(self.orientations.clone());
        }
        for (name, list) in [
            ("advance", &self.advances),
            ("inline", &self.inline),
            ("block", &self.block),
            ("attach", &self.attachments),
            ("trim", &self.trims),
            ("warn", &self.diagnostics),
        ] {
            if !list.is_empty() {
                parts.push(format!("{name}={}", list.join(",")));
            }
        }
        parts.join(" ")
    }
}

fn geometry(line: &Json, em: i64) -> Option<String> {
    let (_, end) = span(line)?;
    let width = number(line, "inline_extent")?;
    let height = number(line, "block_extent")?;
    let origin = number(line, "inline_origin")?;
    let extent = if height == em {
        format!("{end}@{width}")
    } else {
        format!("{end}@{width}x{height}")
    };
    Some(if origin == 0 {
        extent
    } else {
        format!("{extent}+{origin}")
    })
}

pub(super) fn observe(input: &Json, result: &Json) -> Option<String> {
    if let Some(refusal) = result.get("refusal") {
        let (start, end) = span(refusal)?;
        let code = refusal.get("code")?.as_text()?;
        return (result.as_object()?.len() == 1 && refusal.as_object()?.len() == 2)
            .then(|| format!("{code}:{start}-{end}"));
    }
    let mode = input
        .get("writing_mode")
        .map_or(Some("horizontal-tb"), Json::as_text)?;
    placements(input, result, mode)
}

fn contiguous_end(value: &Json, next: i64) -> Option<i64> {
    let (start, end) = span(value)?;
    (start == next && end > start).then_some(end)
}

fn check_sources(input: &Json, result: &Json) -> Option<()> {
    let lines = entries(result, "lines")?;
    let mut attachments = lines
        .iter()
        .flat_map(|line| entries(line, "attachments").unwrap_or_default());
    for (index, construct) in entries(input, "constructs")
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let Ok(index) = i64::try_from(index) else {
            return None;
        };
        if let Some(annotation) = construct.get("annotation") {
            for original in entries(annotation, "clusters")? {
                let placed = attachments.next()?;
                if number(placed, "construct")? != index
                    || span(placed)? != span(original)?
                    || number(placed, "advance")? != number(original, "advance")?
                    || placed.get("symbol")? != &Json::Nothing
                    || difference_between(
                        placed.get("size"),
                        original.get("size").or_else(|| annotation.get("size")),
                        &[],
                        "size",
                    )
                    .is_some()
                {
                    return None;
                }
            }
        } else if let Some(symbol) = construct.get("mark") {
            let (first, last) = span(construct)?;
            for original in entries(input, "clusters")? {
                let (start, end) = span(original)?;
                if first <= start && end <= last {
                    let placed = attachments.next()?;
                    let size = original.get("size").or_else(|| input.get("size"))?;
                    if number(placed, "construct")? != index
                        || span(placed)? != (0, 0)
                        || number(placed, "advance")? != 0
                        || placed.get("symbol")? != symbol
                        || number(placed.get("size")?, "block")?
                            != number(size, "block")?.checked_div(2)?
                    {
                        return None;
                    }
                }
            }
        }
    }
    attachments.next().is_none().then_some(())
}

fn placements(input: &Json, result: &Json, mode: &str) -> Option<String> {
    check_sources(input, result)?;
    let em = number(input.get("size")?, "block")?;
    let mut originals = entries(input, "clusters")?.iter();
    let mut data = Measurements::default();
    let mut next = 0;
    let mut block = 0;
    for line in entries(result, "lines")? {
        let end = contiguous_end(line, next)?;
        if number(line, "block_origin")? != block {
            return None;
        }
        let mut cursor = Cursor {
            inline: number(line, "inline_origin")?,
            block,
            mode,
        };
        let height = number(line, "block_extent")?;
        data.lines.push(geometry(line, em)?);
        for cluster in entries(line, "clusters")? {
            next = contiguous_end(cluster, next)?;
            let original = originals.next()?;
            for field in ["size", "frame"] {
                let value = original.get(field).or_else(|| input.get(field));
                if difference_between(value, cluster.get(field), &[], field).is_some() {
                    return None;
                }
            }
            data.cluster(original, cluster, &mut cursor)?;
        }
        if next != end {
            return None;
        }
        data.attachments(line, mode)?;
        block = if mode == "vertical-rl" {
            block.checked_sub(height)?
        } else {
            block.checked_add(height)?
        };
    }
    if originals.next().is_some()
        || usize::try_from(next) != Ok(input.get("source")?.as_text()?.len())
    {
        return None;
    }
    data.diagnostics(result)?;
    Some(data.render())
}
