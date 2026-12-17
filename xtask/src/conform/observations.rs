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

fn expected_turn(input: &Json, attachment: &Json, mode: &str) -> Option<&'static str> {
    let Ok(index) = usize::try_from(number(attachment, "construct")?) else {
        return None;
    };
    let constructs = entries(input, "constructs")?;
    let owner = constructs.get(index)?;
    let (first, last) = span(owner)?;
    let upright = constructs.iter().any(|other| {
        other.get("kind").and_then(Json::as_text) == Some("tate-chu-yoko")
            && span(other).is_some_and(|(start, end)| start <= first && last <= end)
    });
    let turn = if mode == "vertical-rl" && owner.get("kind")?.as_text()? == "script" && !upright {
        "rotate-clockwise"
    } else {
        "identity"
    };
    Some(turn)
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
    input: &'a Json,
    inline: i64,
    block: i64,
    mode: &'a str,
}

impl Measurements {
    fn cluster(&mut self, original: &Json, placed: &Json, cursor: &mut Cursor<'_>) -> Option<()> {
        if !["size", "frame"]
            .iter()
            .all(|field| matches_field(placed, original, cursor.input, field))
        {
            return None;
        }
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

    fn attachments(&mut self, line: &Json, mode: &str, input: &Json) -> Option<()> {
        for attachment in entries(line, "attachments")? {
            let turn = expected_turn(input, attachment, mode)?;
            if attachment.get("writing_mode")?.as_text()? != mode
                || attachment.get("transform")?.as_text()? != turn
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
    check_sources(input, result)?;
    placements(input, result, mode)
}

fn contiguous_end(value: &Json, next: i64) -> Option<i64> {
    let (start, end) = span(value)?;
    (start == next && end > start).then_some(end)
}

fn matches_field(placed: &Json, original: &Json, defaults: &Json, name: &str) -> bool {
    let value = original.get(name).or_else(|| defaults.get(name));
    difference_between(value, placed.get(name), &[], name).is_none()
}

fn reading(placed: &Json, original: &Json, annotation: &Json) -> Option<()> {
    (span(placed)? == span(original)?
        && number(placed, "advance")? == number(original, "advance")?
        && placed.get("symbol")? == &Json::Nothing
        && matches_field(placed, original, annotation, "size"))
    .then_some(())
}

fn dot(placed: &Json, size: &Json, symbol: &Json) -> Option<()> {
    (span(placed)? == (0, 0)
        && number(placed, "advance")? == 0
        && placed.get("symbol")? == symbol
        && number(placed.get("size")?, "block")? == number(size, "block")?.checked_div(2)?)
    .then_some(())
}

/// Published readings and marks follow their base text in declaration order.
fn check_sources(input: &Json, result: &Json) -> Option<()> {
    let mut attachments = entries(result, "lines")?
        .iter()
        .flat_map(|line| entries(line, "attachments").unwrap_or_default());
    for (index, construct) in entries(input, "constructs")
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let mut next = || {
            let placed = attachments.next()?;
            (usize::try_from(number(placed, "construct")?) == Ok(index)).then_some(placed)
        };
        if let Some(annotation) = construct.get("annotation") {
            for original in entries(annotation, "clusters")? {
                reading(next()?, original, annotation)?;
            }
        } else if let Some(symbol) = construct.get("mark") {
            let (first, last) = span(construct)?;
            for original in entries(input, "clusters")? {
                let (start, end) = span(original)?;
                if first <= start && end <= last {
                    dot(
                        next()?,
                        original.get("size").or_else(|| input.get("size"))?,
                        symbol,
                    )?;
                }
            }
        }
    }
    attachments.next().is_none().then_some(())
}

fn placements(input: &Json, result: &Json, mode: &str) -> Option<String> {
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
            input,
            inline: number(line, "inline_origin")?,
            block,
            mode,
        };
        let height = number(line, "block_extent")?;
        data.lines.push(geometry(line, em)?);
        for cluster in entries(line, "clusters")? {
            next = contiguous_end(cluster, next)?;
            data.cluster(originals.next()?, cluster, &mut cursor)?;
        }
        if next != end {
            return None;
        }
        data.attachments(line, mode, input)?;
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
