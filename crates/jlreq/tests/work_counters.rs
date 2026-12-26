// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the stack *does* to lay out a paragraph, counted and pinned.
//!
//! `crates/jlreq/examples/benchmark.rs` measures wall time, which is a property of the machine as much as of the code: it cannot fail a build, and a ten-percent regression disappears into the noise of whatever else the runner is doing.
//! The recorded traces pin reasoning byte for byte, but only on paragraphs small enough to read — a golden for a thousand clusters is not a document anyone will diff.
//!
//! This is the missing third thing: **deterministic work counters on inputs big enough for an algorithmic change to show up in**. Layout is integer arithmetic over in-memory text,
//! so every number here is identical on every platform and every run ([ADR 0005](../../../docs/adr/0005-integer-layout-units.md)); a change in one is a change in what the code does, never in how busy the machine was.
//!
//! The counters are trace events per family, which is a channel this crate already publishes, so pinning them needs no new API and no `#[cfg(test)]` hatch.
//! A search that weighs more candidates, a ladder that visits more sites, a shaper called once per cluster instead of once per run: each moves a number here and nothing else.
//!
//! When one of these moves, read it as a finding.
//! Faster and fewer is a real improvement and the number should be lowered in the same commit; more is a regression until someone says in the commit message why the extra work buys something.

mod boundary_support;
mod condition_support;
mod options_support;

use boundary_support::FixtureError;
use condition_support::ensure;
use options_support::layout_options;

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Arc;

use jlreq::trace::{Categories, DocumentTrace};
use jlreq::{FontLibrary, FontStyle, LayoutEngine, LayoutOptions};

fn fonts() -> Result<FontLibrary, jlreq::LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    Ok(fonts)
}

/// Every event kind the trace recorded, with how many times it fired.
fn counted(text: &str, options: &LayoutOptions) -> Result<BTreeMap<String, usize>, FixtureError> {
    let fonts = fonts()?;
    let mut engine = LayoutEngine::new();
    let mut trace =
        DocumentTrace::with_categories(Categories::ALL, jlreq_core::trace::Categories::ALL);
    trace.set_max_events(usize::MAX);
    let layout = engine.layout_traced(
        text,
        jlreq::LayoutContext::new(&fonts, options.clone()),
        &mut trace,
    )?;
    ensure!(layout.source() == text);
    ensure!(
        !trace.is_truncated(),
        "the counter trace hit its ceiling, so these counts are of a prefix"
    );
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for event in trace.events() {
        let seen = counts.entry(event.kind().to_owned()).or_default();
        *seen = seen
            .checked_add(1)
            .ok_or_else(|| FixtureError::Mismatch("event count exceeds usize".into()))?;
    }
    Ok(counts)
}

/// Assert the counted work against the committed figures, reporting every difference at once rather than the first.
fn holds(name: &str, counts: &BTreeMap<String, usize>, expected: &[(&str, usize)]) -> Vec<String> {
    let mut differences = Vec::new();
    for (kind, wanted) in expected {
        let observed = counts.get(*kind).copied().unwrap_or(0);
        if observed != *wanted {
            differences.push(format!("{name}: {kind} {wanted} → {observed}"));
        }
    }
    differences
}

#[test]
fn the_work_one_paragraph_costs_is_what_it_was() -> Result<(), Box<dyn Error>> {
    let options = layout_options(640.0, 16.0)?;

    let prose = "日本語組版では、行長と約物の間隔を整える。".repeat(12);
    let counts = counted(&prose, &options)?;
    let mut differences = holds("prose", &counts, &PROSE);

    let vertical = options.with_writing_mode(jlreq::WritingMode::VerticalRl);
    let turned = counted(&prose, &vertical)?;
    for (kind, count) in &counts {
        let observed = turned.get(kind).copied().unwrap_or(0);
        if observed != *count {
            differences.push(format!(
                "vertical: {kind} costs {observed} where horizontal costs {count}; the two \
                 are one algorithm on two axes"
            ));
        }
    }

    ensure!(
        differences.is_empty(),
        "{count} work counter(s) moved:\n{report}\n\nFewer is an improvement: lower the \
         figure in this file in the same commit. More is a regression until the commit \
         message says what the extra work buys.",
        count = differences.len(),
        report = differences.join("\n")
    );
    Ok(())
}

/// One paragraph's committed work, by trace kind.
///
/// Two hundred and fifty-two clusters over seven lines.
/// The numbers worth reading before the rest: `search.candidate` is what the break search weighed and is the one that grows faster than the text if the bound ever stops working; `text.run` is one, because the shaper is called per run and not per cluster; `space.boundary` is one per adjacency;
/// `trim.frame` is §3.1.2's conditional space found inside a supplied advance, which is twenty-four here because the fixture face reports a full em for every punctuation mark.
const PROSE: [(&str, usize); 18] = [
    ("classify.cluster", 252),
    ("draw.cell", 252),
    ("draw.line", 7),
    ("face.fallback", 21),
    ("line.finished", 7),
    ("line.fit", 7),
    ("para.segment", 1),
    ("place.cluster", 252),
    ("prepare.paragraph", 1),
    ("search.bound-stop", 189),
    ("search.candidate", 8_320),
    ("search.chosen", 7),
    ("space.boundary", 245),
    ("text.breaks", 1),
    ("text.itemized", 1),
    ("text.run", 1),
    ("text.segmented", 1),
    ("trim.frame", 24),
];
