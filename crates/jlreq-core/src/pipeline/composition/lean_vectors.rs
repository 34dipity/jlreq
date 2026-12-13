// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `Composer::compose` against `Jlreq.Partition.lines` and `Jlreq.Partition.byteRange`, the Lean models `proofs/lean/THEOREMS.toml` proves the partition theorems about.
//!
//! `just lean-vectors` cuts fixed paragraphs with the models and writes each as a row of `proofs/lean/vectors/compose.tsv`: its clusters' widths in bytes and the break sequence it is cut at, then the bytes each cluster holds and the clusters and bytes each line holds.
//! This test builds the paragraph a row describes, with a mandatory break at each break and no other break opportunity, so that the row's break sequence is the one cut the composer may make, and requires the layout to hold, line by line, the clusters and the bytes the model's lines hold.
//! Where it does, what the theorems say of the model's lines they say of the layout at those inputs: every cluster and every byte of the source on one line, once, and in order.

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

use crate::layout::PlacementOrigin;
use crate::model::{Cluster, Frame, ShapedText, Size};
use crate::paragraph::{Break, Paragraph};
use crate::style::Style;

use super::super::vector_input::{VectorError, VectorLine, rows};
use super::Composer;

/// The vectors, as the oracle wrote them: a line naming the columns, then one paragraph and the model's cut of it to a line.
const VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/compose.tsv");

/// The columns the oracle writes, in its order.
const COLUMNS: &str = "widths\tbreaks\tclusters\tlines\tbytes";

/// The advance of every cluster, and the size of the em.
const EM: i32 = 1_000;

/// One row of the vectors.
#[derive(Debug)]
struct Row {
    /// The length of each cluster in bytes, in order.
    widths: Vec<usize>,
    /// The cluster ordinals the paragraph is cut at, from `0` to the number of clusters.
    breaks: Vec<usize>,
    /// The bytes the model says each cluster holds.
    clusters: Vec<Range<usize>>,
    /// The clusters the model says each line holds.
    lines: Vec<Range<usize>>,
    /// The bytes the model says each line holds.
    bytes: Vec<Range<usize>>,
}

fn range(
    input: VectorLine<'_>,
    context: &'static str,
    text: &str,
) -> Result<Range<usize>, VectorError> {
    let (start, end) = text
        .split_once("..")
        .ok_or_else(|| input.error(context, text, "expected start..end"))?;
    let start = input.number(context, start)?;
    let end = input.number(context, end)?;
    if start > end {
        return Err(input.error(context, text, "range start exceeds its end"));
    }
    Ok(start..end)
}

/// One row of the vectors, read.
fn row(input: VectorLine<'_>) -> Result<Row, VectorError> {
    let [widths, breaks, clusters, lines, bytes] = input.fields()?;
    let ranges = |context, field| {
        VectorLine::items(field)
            .into_iter()
            .map(|text| range(input, context, text))
            .collect::<Result<Vec<_>, VectorError>>()
    };
    Ok(Row {
        widths: input.numbers("widths", widths)?,
        breaks: input.numbers("breaks", breaks)?,
        clusters: ranges("clusters", clusters)?,
        lines: ranges("lines", lines)?,
        bytes: ranges("bytes", bytes)?,
    })
}

#[test]
fn malformed_lean_vector_input_reports_composition_errors() {
    let input = VectorLine {
        number: 7,
        text: "1\tnone\t0..bad\tnone\tnone",
    };
    let error = row(input).expect_err("invalid interval must return an error");
    assert_eq!(
        (error.line, error.context, error.token.as_str()),
        (7, "clusters", "bad")
    );
    assert_eq!(
        range(input, "clusters", "2..1")
            .expect_err("reversed range")
            .context,
        "clusters"
    );
    assert_eq!(
        range(input, "clusters", "1")
            .expect_err("missing range separator")
            .context,
        "clusters"
    );
    assert_eq!(
        paragraph(input, &[1], &[2])
            .expect_err("absent break ordinal")
            .context,
        "breaks"
    );
    assert_eq!(
        paragraph(input, &[usize::MAX], &[0])
            .expect_err("unallocatable source")
            .context,
        "widths"
    );
}

/// The paragraph a row describes: a source of `a`, a cluster one em wide for each width, as many bytes long as it says, and a mandatory break at each break, so the composer can cut it nowhere else.
///
/// The clusters are proportional, the one frame in which a cluster of more than one character need not be one Appendix A key.
#[cfg(test)]
fn paragraph(
    input: VectorLine<'_>,
    widths: &[usize],
    breaks: &[usize],
) -> Result<Paragraph, VectorError> {
    let mut offsets = Vec::from([0_usize]);
    for bytes in widths {
        let reached = offsets
            .last()
            .and_then(|start| start.checked_add(*bytes))
            .ok_or_else(|| input.error("widths", input.text, "source length overflow"))?;
        offsets.push(reached);
    }
    let total = input.require("widths", offsets.last().copied(), "missing source extent")?;
    let mut source = String::new();
    source
        .try_reserve_exact(total)
        .map_err(|error| input.error("widths", input.text, error))?;
    source.extend(core::iter::repeat_n('a', total));
    let clusters = offsets
        .iter()
        .zip(offsets.iter().skip(1))
        .map(|(start, end)| Cluster::new(*start..*end, crate::axis::InlineExtent::from_units(EM)));
    let text = ShapedText::new(
        source,
        Size::square(EM).map_err(|error| input.error("size", input.text, error))?,
        Frame::Proportional,
        clusters,
    )
    .map_err(|error| input.error("clusters", input.text, error))?;
    let count = i32::try_from(widths.len().max(1))
        .map_err(|error| input.error("widths", input.text, error))?;
    let extent = count
        .checked_mul(EM)
        .ok_or_else(|| input.error("widths", input.text, "line extent overflow"))?;
    let mandatory = breaks
        .iter()
        .map(|ordinal| {
            let offset = offsets.get(*ordinal).copied().ok_or_else(|| {
                input.error(
                    "breaks",
                    &alloc::format!("{ordinal}"),
                    "break ordinal is outside the paragraph",
                )
            })?;
            Ok(Break::mandatory(offset))
        })
        .collect::<Result<Vec<_>, VectorError>>()?;
    Paragraph::builder(text, crate::axis::InlineExtent::from_units(extent))
        .breaks(mandatory)
        .build()
        .map_err(|error| input.error("breaks", input.text, error))
}

/// What one line holds: its bytes, then each placement's origin and bytes, in order.
type Held = (Range<usize>, Vec<(PlacementOrigin, Range<usize>)>);

#[test]
fn compose_keeps_both_quarters_at_the_table_five_minimum() -> Result<(), VectorError> {
    use crate::axis::InlineExtent;
    use crate::paragraph::Alignment;
    use crate::style::ReductionTable;

    const GAPS: &str = include_str!("../../../../../proofs/lean/vectors/book_comma_gap.tsv");
    let mut composer = Composer::new();
    let style = Style {
        reduction_table: ReductionTable::Table5,
        ..Style::jlreq_2020()
    };
    for input in rows(GAPS, "left\tright\tmeasure\tgap\tend", 21)? {
        let [left, right, measure, gap, trailing] = input.fields()?;
        let left = input.number::<i32>("left", left)?;
        let right = input.number::<i32>("right", right)?;
        let body = left.div_euclid(2);
        let mark = right.div_euclid(2);
        let size = |em| Size::square(em).map_err(|error| input.error("em", input.text, error));
        let text = ShapedText::new(
            "、・",
            size(left)?,
            Frame::HalfEm,
            [
                Cluster::new(0..3, InlineExtent::from_units(body)),
                Cluster::new(3..6, InlineExtent::from_units(mark)).with_size(size(right)?),
            ],
        )
        .map_err(|error| input.error("text", input.text, error))?;
        let available = input.number::<i32>("measure", measure)?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(available))
            .alignment(Alignment::Start)
            .build()
            .map_err(|error| input.error("paragraph", input.text, error))?;
        let layout = composer
            .compose(&paragraph, &style)
            .map_err(|error| input.error("compose", input.text, error))?;
        let [line] = layout.lines() else {
            return Err(input.error("lines", input.text, "expected one line"));
        };
        let [comma, dot] = line.clusters() else {
            return Err(input.error("placements", input.text, "expected two marks"));
        };
        let start = dot.inline().units();
        input.equal(
            &(
                start - comma.inline().units() - body,
                line.inline_extent().units() - start - mark,
            ),
            &(
                input.number::<i32>("gap", gap)?,
                input.number::<i32>("end", trailing)?,
            ),
            "D.2 note 3 keeps the dot's quarter when the comma reaches its floor",
        )?;
    }
    Ok(())
}

#[test]
fn compose_obeys_both_sides_of_the_final_dot() -> Result<(), VectorError> {
    use crate::axis::InlineExtent;
    use crate::paragraph::Alignment;

    const DOTS: &str = include_str!("../../../../../proofs/lean/vectors/final_dot.tsv");
    const HALF: i32 = 500;
    const QUARTER: i32 = 250;
    const WORD_SPACE: i32 = 350;
    let mut composer = Composer::new();
    for input in rows(DOTS, "source\tshortage\tbefore\tafter", 49)? {
        let [source, shortage, before, after] = input.fields()?;
        let shortage = input.number::<i32>("shortage", shortage)?;
        let (body, frame, previous) = match source {
            "日・" => (EM, Frame::FullEm, 0_i32),
            "。・" | "、・" => (HALF, Frame::HalfEm, HALF),
            "・・" => (HALF, Frame::HalfEm, QUARTER),
            "A B・" => (HALF, Frame::Proportional, 0_i32),
            _ => return Err(input.error("source", source, "unexpected pair")),
        };
        let split = input
            .require("source", source.strip_suffix('・'), "expected a final dot")?
            .len();
        let mut clusters = Vec::new();
        let (base, prefix, earlier) = if source.starts_with("A ") {
            clusters.push(Cluster::new(0..1, InlineExtent::from_units(HALF)).with_frame(frame));
            clusters
                .push(Cluster::new(1..2, InlineExtent::from_units(WORD_SPACE)).with_frame(frame));
            (2, HALF + WORD_SPACE, WORD_SPACE - QUARTER)
        } else {
            (0, 0_i32, 0_i32)
        };
        clusters.extend([
            Cluster::new(base..split, InlineExtent::from_units(body)).with_frame(frame),
            Cluster::new(split..source.len(), InlineExtent::from_units(HALF)),
        ]);
        let text = ShapedText::new(
            String::from(source),
            Size::square(EM).map_err(|error| input.error("size", source, error))?,
            Frame::HalfEm,
            clusters,
        )
        .map_err(|error| input.error("clusters", source, error))?;
        let available = (prefix + body + previous + EM)
            .checked_sub(shortage)
            .ok_or_else(|| input.error("shortage", input.text, "line measure overflow"))?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(available))
            .alignment(Alignment::Start)
            .build()
            .map_err(|error| input.error("line", source, error))?;
        let layout = composer
            .compose(&paragraph, &Style::default())
            .map_err(|error| input.error("compose", source, error))?;
        let [line] = layout.lines() else {
            return Err(input.error("lines", source, "expected a single line"));
        };
        let [.., prior, dot] = line.clusters() else {
            return Err(input.error("placements", source, "expected a final pair"));
        };
        let origin = i64::from(prior.inline().units());
        input.equal(
            &origin,
            &(i64::from(prefix) - i64::from(shortage.min(earlier))),
            "§3.8.3 word space reduction precedes middle dot reduction",
        )?;
        let start = i64::from(dot.inline().units());
        let end = i64::from(line.inline_extent().units());
        input.equal(
            &(
                start - origin - i64::from(body),
                end - start - i64::from(HALF),
            ),
            &(
                input.number::<i64>("before", before)?,
                input.number::<i64>("after", after)?,
            ),
            "§3.1.9 final middle dot",
        )?;
    }
    Ok(())
}

#[test]
fn compose_centers_every_tate_chu_yoko_member() -> Result<(), VectorError> {
    use super::super::vector_input::VectorText;
    use crate::axis::InlineExtent;
    use crate::construct::Construct;
    use crate::layout::CoordinateTransform;
    use crate::model::WritingMode;

    const EDGES: &str = include_str!("../../../../../proofs/lean/vectors/tcy_edges.tsv");
    const HEADER: &str = "em\tadvances\tline\tedges";
    let mut composer = Composer::new();
    for input in rows(EDGES, HEADER, 80)? {
        let [em, widths, extent, edges] = input.fields()?;
        let em = input.number::<i32>("em", em)?;
        let advances = input.numbers::<i32>("advances", widths)?;
        let text = input.shaped(
            "tate-chu-yoko",
            VectorText {
                character: '1',
                advances: &advances,
                em,
            },
        )?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(em))
            .writing_mode(WritingMode::VerticalRl)
            .constructs([Construct::tate_chu_yoko(0..advances.len())])
            .build()
            .map_err(|error| input.error("paragraph", input.text, error))?;
        let layout = composer
            .compose(&paragraph, &Style::default())
            .map_err(|error| input.error("compose", input.text, error))?;
        let [line] = layout.lines() else {
            return Err(input.error("lines", input.text, "expected one vertical line"));
        };
        input.equal(
            &line.block_extent().units(),
            &input.number::<i32>("line", extent)?,
            "line width before centering",
        )?;
        let positions: Vec<_> = line.clusters().iter().map(|c| c.block().units()).collect();
        input.equal(
            &positions,
            &input.numbers::<i32>("edges", edges)?,
            "right edges of the horizontal cells",
        )?;
        for cluster in line.clusters() {
            input.equal(
                &(cluster.writing_mode(), cluster.transform()),
                &(WritingMode::HorizontalTb, CoordinateTransform::TateChuYoko),
                "horizontal orientation inside the vertical line",
            )?;
        }
    }
    Ok(())
}

#[test]
fn compose_keeps_the_sentence_space_on_the_first_line_only_when_it_fits() -> Result<(), VectorError>
{
    use crate::axis::InlineExtent;
    use crate::model::ClusterRole;
    use crate::paragraph::Alignment;

    const WRAPS: &str = include_str!("../../../../../proofs/lean/vectors/sentence_wrap.tsv");
    const HEADER: &str = "em\tmeasure\tposition\texplicit\ttrailing\thead";
    let mut composer = Composer::new();
    for input in rows(WRAPS, HEADER, 35)? {
        let [em, measure, position, explicit, trailing, head] = input.fields()?;
        let em = input.number::<i32>("em", em)?;
        let measure = input.number::<i32>("measure", measure)?;
        let position = input.number::<u8>("position", position)?;
        let occupied = i32::from(position)
            .checked_mul(em)
            .ok_or_else(|| input.error("position", input.text, "line measure overflow"))?;
        let preceding = input.require(
            "position",
            position.checked_sub(1),
            "positions start at one",
        )?;
        let mut source = "日".repeat(usize::from(preceding));
        source.push('？');
        let wrap = source.len();
        if input.flag("explicit", explicit)? {
            source.push('　');
        }
        source.push('日');
        let source = source.as_str();
        let mut clusters = Vec::new();
        let mut characters = source.char_indices();
        while let Some((start, character)) = characters.next() {
            let end = characters.offset();
            let cluster = Cluster::new(start..end, InlineExtent::from_units(em));
            clusters.push(if character == '？' {
                cluster.with_role(ClusterRole::SentenceTerminator)
            } else {
                cluster
            });
        }
        let text = ShapedText::new(
            String::from(source),
            Size::square(em).map_err(|error| input.error("em", source, error))?,
            Frame::FullEm,
            clusters,
        )
        .map_err(|error| input.error("clusters", source, error))?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(measure))
            .alignment(Alignment::Start)
            .breaks([Break::mandatory(wrap)])
            .build()
            .map_err(|error| input.error("line", source, error))?;
        let layout = composer
            .compose(&paragraph, &Style::default())
            .map_err(|error| input.error("compose", source, error))?;
        let [first, second] = layout.lines() else {
            return Err(input.error("lines", source, "expected two lines"));
        };
        let next = input.require("head", second.clusters().last(), "missing next character")?;
        let kept = i64::from(first.inline_extent().units()) - i64::from(occupied);
        input.equal(
            &(kept, next.inline().units()),
            &(
                input.number::<i64>("trailing", trailing)?,
                input.number::<i32>("head", head)?,
            ),
            "§3.1.6 space after the mark and before the next character",
        )?;
    }
    Ok(())
}

#[test]
fn compose_restarts_at_the_first_stop_only_when_the_tab_can_move() -> Result<(), VectorError> {
    use crate::axis::InlineExtent;
    use crate::construct::Construct;
    use crate::paragraph::{Alignment, TabAlignment, TabStop};

    const TABS: &str = include_str!("../../../../../proofs/lean/vectors/tab_restart.tsv");
    let mut composer = Composer::new();
    for input in rows(TABS, "kind\tprefix\tstops\trestart\ttarget", 69)? {
        let [kind, prefix, stops, restart, target] = input.fields()?;
        let prefix_advance = InlineExtent::from_units(input.number("prefix", prefix)?);
        let source = if kind == "head" { "\tB" } else { "A\tB" };
        let construct = match kind {
            "plain" | "head" => None,
            "emphasis" => Some(Construct::emphasis_dots(0..source.len(), '•')),
            "jidori" => Some(Construct::jidori(0..source.len(), 1)),
            _ => return Err(input.error("kind", kind, "unexpected tab context")),
        };
        let mut characters = source.char_indices();
        let mut clusters = Vec::new();
        while let Some((start, ch)) = characters.next() {
            let advance = match ch {
                'A' => prefix_advance,
                '\t' => InlineExtent::from_units(10),
                _ => InlineExtent::from_units(EM),
            };
            clusters.push(Cluster::new(start..characters.offset(), advance));
        }
        let size = Size::square(EM).map_err(|error| input.error("em", input.text, error))?;
        let text = ShapedText::new(source, size, Frame::Proportional, clusters)
            .map_err(|error| input.error("text", source, error))?;
        let stops = input
            .numbers::<i32>("stops", stops)?
            .into_iter()
            .map(|p| {
                TabStop::new(InlineExtent::from_units(p), TabAlignment::Start)
                    .map_err(|error| input.error("stops", stops, error))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(5000))
            .alignment(Alignment::Start)
            .constructs(construct)
            .first_line_indent(InlineExtent::from_units(500))
            .tab_stops(stops)
            .build()
            .map_err(|error| input.error("paragraph", input.text, error))?;
        let layout = composer
            .compose(&paragraph, &Style::jlreq_2020())
            .map_err(|error| input.error("compose", input.text, error))?;
        let line = match (input.flag("restart", restart)?, layout.lines()) {
            (false, [only]) => only,
            (true, [first, second]) => {
                input.equal(&first.range(), &(0..1), "prefix before the tab")?;
                input.equal(&second.range(), &(1..3), "sign and target on the next line")?;
                second
            },
            _ => return Err(input.error("lines", input.text, "unexpected tab break")),
        };
        let last = input.require("target", line.clusters().last(), "missing target")?;
        input.equal(
            &last.inline().units(),
            &input.number("target", target)?,
            "target position",
        )?;
    }
    Ok(())
}

#[test]
fn compose_cuts_every_paragraph_into_the_lines_the_lean_model_cuts() -> Result<(), VectorError> {
    let mut composer = Composer::new();
    for input in rows(VECTORS, COLUMNS, 900)? {
        let Row {
            widths,
            breaks,
            clusters,
            lines,
            bytes,
        } = row(input)?;
        if lines.len() != bytes.len() {
            return Err(input.error("bytes", input.text, "each line must have its byte range"));
        }
        let paragraph = paragraph(input, &widths, &breaks)?;
        let layout = composer
            .compose(&paragraph, &Style::default())
            .map_err(|error| input.error("compose", input.text, error))?;
        let laid: Vec<Held> = layout
            .lines()
            .iter()
            .map(|line| {
                let placed = line
                    .clusters()
                    .iter()
                    .map(|placement| (placement.origin(), placement.range()))
                    .collect();
                (line.range(), placed)
            })
            .collect();
        let expected: Vec<Held> = lines
            .iter()
            .zip(&bytes)
            .map(|(held, reached)| {
                let placed = held
                    .clone()
                    .map(|ordinal| {
                        let range = clusters.get(ordinal).cloned().ok_or_else(|| {
                            input.error(
                                "lines",
                                &alloc::format!("{ordinal}"),
                                "line references an absent cluster",
                            )
                        })?;
                        Ok((PlacementOrigin::Cluster(ordinal), range))
                    })
                    .collect::<Result<Vec<_>, VectorError>>()?;
                Ok((reached.clone(), placed))
            })
            .collect::<Result<Vec<_>, VectorError>>()?;
        input.equal(
            &laid, &expected,
            format_args!("compose cuts the paragraph of widths {widths:?} at breaks {breaks:?} otherwise than the Lean model"),
        )?;
    }
    Ok(())
}
