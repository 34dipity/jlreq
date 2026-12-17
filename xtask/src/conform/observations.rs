// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Project the wire result onto measurable facts in the reviewed examples.
//!
//! Omitted coordinates mean contiguous glyphs on the ordinary baseline.
//! Omitted advances mean the measured advances of the request.

use super::Json;

fn number(value: &Json, name: &str) -> Option<i64> {
    value.get(name)?.as_integer()
}

fn span(value: &Json) -> Option<(i64, i64)> {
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

impl Measurements {
    fn cluster(
        &mut self,
        original: &Json,
        placed: &Json,
        inline: i64,
        block: i64,
        mode: &str,
    ) -> Option<i64> {
        let index = number(placed.get("origin")?, "cluster")?;
        if usize::try_from(index) != Ok(self.orientations.len()) || span(placed)? != span(original)?
        {
            return None;
        }
        let transform = placed.get("transform")?.as_text()?;
        let (orientation, direction) = match transform {
            "identity" => ('I', mode),
            "rotate-clockwise" => ('R', mode),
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
            (&mut self.inline, number(placed, "inline")?, inline),
            (&mut self.block, number(placed, "block")?, block),
        ] {
            if value != default {
                list.push(format!("{index}:{value}"));
            }
        }
        number(placed, "inline")?.checked_add(advance)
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
            let mark = match attachment.get("symbol")? {
                Json::Nothing => "",
                symbol => symbol.as_text()?,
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
    let em = number(input.get("size")?, "block")?;
    let mut originals = entries(input, "clusters")?.iter();
    let mut data = Measurements::default();
    let mut next = 0;
    let mut block = 0;
    for line in entries(result, "lines")? {
        let (start, end) = span(line)?;
        if start != next || end <= start || number(line, "block_origin")? != block {
            return None;
        }
        let mut inline = number(line, "inline_origin")?;
        let height = number(line, "block_extent")?;
        let width = number(line, "inline_extent")?;
        let mut geometry = format!("{end}@{width}");
        if height != em {
            geometry.push_str(&format!("x{height}"));
        }
        if inline != 0 {
            geometry.push_str(&format!("+{inline}"));
        }
        data.lines.push(geometry);
        for cluster in entries(line, "clusters")? {
            let (from, to) = span(cluster)?;
            if from != next || to <= from {
                return None;
            }
            inline = data.cluster(originals.next()?, cluster, inline, block, mode)?;
            next = to;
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
