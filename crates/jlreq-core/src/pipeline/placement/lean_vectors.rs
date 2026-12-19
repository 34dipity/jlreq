// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `clamp_i32` against `Jlreq.Contract.clampSigned` at 32 bits, `proportional_shares` against `Jlreq.Distribute.proportionalShares`, and `place_ruby_span` against `Jlreq.Ruby.centerSplit` and `Jlreq.Ruby.groupShares`: the Lean models `proofs/lean/THEOREMS.toml` proves the clamp's theorems, `proportionalShares_weighted` and the ruby theorems about.
//!
//! `just lean-vectors` evaluates the clamp's model over fixed `i64` inputs and writes each input and its clamp into 32 bits as a row of `proofs/lean/vectors/clamp_i32.tsv`.
//! Where `clamp_i32` answers every row as the model does, what `clampSigned_mem`, `clampSigned_of_mem` and `clampSigned_nearest` say of the model they say of the function at those inputs: it answers an `i32`, it answers an input that is an `i32` unchanged, and no `i32` is nearer the input than its answer.
//!
//! It evaluates the model of `proportional_shares` over fixed totals and weights and writes each, with the model's shares, as a row of `proofs/lean/vectors/proportional_shares.tsv`.
//! The rows stay inside the domain on which the model's documentation in `proofs/lean/Jlreq/Distribute.lean` says the function computes what the model does, and reach its edges: no share of the model is past `i32::MAX`, at which the function clamps a share.
//! Where the function answers a row as the model does, what the theorems say of the model they say of the function at that input.
//!
//! `proportional_shares` answers every row as its model does.
//!
//! `just lean-vectors` also writes `proofs/lean/vectors/place_ruby_span.tsv`: to a row a span of a base and its ruby characters, as the advance of each, whether the reading is centered or distributed as `jis` or `flush`, and the spaces the models give it.
//! The test sets the base on a line of its own and places the span, then measures where each ruby character landed.
//! It sets each row's base twice, as one base character as wide as the row says and as two that are as wide together.
//! No row's distributed reading is longer than its base, so over two base characters `base_distribution_plan_from_extent` declines it, and the function takes the base characters only through the extent they cover.
//! A centered reading takes the two parts `centerSplit` makes of the difference between the reading and the base, past the base where the reading is the longer and inside it where the base is, whatever the remainder, as `centerSplit_iff` says.
//! A distributed reading takes the space `groupShares` opens before its first character and between every two, which is all the function decides of it.
//!
//! The space after a distributed reading's last character is not one the function computes, and the test's check of it adds nothing to the others.
//! The test expects there the model's last share and whatever the model leaves unapplied, which is the difference between the base and the reading less the model's other shares.
//! It measures there the difference less the spaces it measured before, because the spaces it measures always add up to the difference.
//! So the two agree exactly when the other spaces do, and neither the model's last share nor the whole surplus `groupShares_flush_single` says one character under `flush` leaves unapplied is held to the function apart from them.

use alloc::vec::Vec;
use core::ops::Range;

use crate::axis::{Inline, WideOffset};
use crate::index::ConstructIndex;
use crate::index::TypedIndex as _;
use crate::layout::{ClusterPlacement, CoordinateTransform, Line, PlacementOrigin};
use crate::model::{Frame, Size};
use crate::paragraph::Paragraph;
use crate::style::{GroupRubyDistribution, Remainder, Style};

use super::super::composition::LineContext;
use super::super::vector_input::{VectorError, VectorLine, VectorText, rows};
use super::RubySpan;
use super::RubySpanContext;
use super::RubySpanId;
use super::{clamp_i32, place_ruby_span, proportional_shares};

#[test]
fn reclassified_break_class_applies_only_the_permitted_c_2_notes() -> Result<(), VectorError> {
    const VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/break_class.tsv");
    let styles = kinsoku_styles();
    for input in rows(VECTORS, "class\tkey\tresolved", 35)? {
        let [class, key, resolved] = input.fields()?;
        let class = input.number::<u8>("class", class)?;
        let key = input.number::<u32>("key", key)?;
        let character = input.require("key", char::from_u32(key), "invalid scalar")?;
        let actual = styles
            .iter()
            .filter(|style| style.inseparable_kind() == crate::style::InseparableKind::Member)
            .map(|style| super::reclassified_break_class(style, class, Some(character)))
            .collect::<Vec<_>>();
        input.equal(
            &actual,
            &input.numbers::<u8>("resolved", resolved)?,
            "C.2 notes 1 through 3 and the strictest level of C.3",
        )?;
    }
    Ok(())
}

fn kinsoku_styles() -> Vec<Style> {
    use crate::style::{
        InseparableKind, IterationMarkAtLineHead, KinsokuLevel, RelaxationMechanism,
    };

    let mut styles = Vec::new();
    for level in KinsokuLevel::ALL {
        for mechanism in RelaxationMechanism::ALL {
            for iteration in IterationMarkAtLineHead::ALL {
                for kind in InseparableKind::ALL {
                    styles.push(Style {
                        kinsoku_level: level,
                        relaxation_mechanism: mechanism,
                        iteration_mark_at_line_head: iteration,
                        inseparable_kind: kind,
                        ..Style::jlreq_2020()
                    });
                }
            }
        }
    }
    styles
}

#[test]
fn class_pair_allows_break_applies_the_ordered_exceptions_and_roles() -> Result<(), VectorError> {
    use crate::model::ClusterRole;
    use crate::style::{GroupedNumeralBeforeWestern, IterationMarkAtLineHead};
    use GroupedNumeralBeforeWestern::{Breakable, Unbreakable};

    const VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/occurrence_breaks.tsv");
    const HEADER: &str = "before\tafter\tfirst\tsecond\tpermitted";
    let styles = kinsoku_styles();
    for input in rows(VECTORS, HEADER, 87)? {
        let [before, after, first, second, permitted] = input.fields()?;
        let pair = crate::spec::ClassPair::new(
            input.number("before", before)?,
            input.number("after", after)?,
        );
        let key = |value| -> Result<Option<char>, VectorError> {
            match input.number::<u32>("key", value)? {
                0 => Ok(None),
                n => input
                    .require("key", char::from_u32(n), "invalid scalar")
                    .map(Some),
            }
        };
        let keys = (key(first)?, key(second)?);
        let mut actual = alloc::string::String::new();
        for &style in &styles {
            if style.iteration_mark_at_line_head() != IterationMarkAtLineHead::Prohibited {
                continue;
            }
            for choice in [Unbreakable, Breakable] {
                let configured = Style {
                    grouped_numeral_before_western: choice,
                    ..style
                };
                for role in [None, Some(ClusterRole::QuantitySymbol)] {
                    let ok = super::class_pair_allows_break(&configured, pair, keys, role);
                    actual.push(if ok { '1' } else { '0' });
                }
            }
        }
        input.equal(&actual.as_str(), &permitted, "occurrence permissions")?;
    }
    Ok(())
}

#[test]
fn c_3_relaxes_boundary_only_within_the_selected_list() -> Result<(), VectorError> {
    const VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/kinsoku.tsv");
    const HEADER: &str = "before\tafter\tfirst\tsecond\tprotected\texceptions";
    let styles = kinsoku_styles();
    for input in rows(VECTORS, HEADER, 798)? {
        let [before, after, first, second, protected, flags] = input.fields()?;
        let before = input.number::<u8>("before", before)?;
        let after = input.number::<u8>("after", after)?;
        let key = |value| -> Result<Option<char>, VectorError> {
            match input.number::<u32>("key", value)? {
                0 => Ok(None),
                n => input
                    .require("key", char::from_u32(n), "invalid scalar")
                    .map(Some),
            }
        };
        let pair = crate::spec::ClassPair::new(before, after);
        let keys = (key(first)?, key(second)?);
        let held = super::common_prohibition(before, after);
        input.equal(
            &held,
            &input.flag("protected", protected)?,
            "common prohibitions",
        )?;
        input.equal(&flags.len(), &styles.len(), "all C.3 choices")?;
        for (style, flag) in styles.iter().zip(flags.bytes()) {
            let expected = match flag {
                b'1' => true,
                b'0' => false,
                _ => return Err(input.error("exceptions", flags, "expected binary choices")),
            };
            let relaxed = !held && super::c_3_relaxes_boundary(style, pair, keys);
            input.equal(&relaxed, &expected, "scope of C.3 exceptions")?;
            if held || expected || (before == 27 && after == 27) {
                input.equal(
                    &super::class_pair_allows_break(style, pair, keys, None),
                    &expected,
                    "common prohibitions, direct permissions and Western words",
                )?;
            }
        }
    }
    Ok(())
}

/// The vectors, as the oracle wrote them: a line naming the columns, then one input and the model's answer to a line.
const VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/clamp_i32.tsv");

/// One row of the vectors, read as the `i64` input and the `i32` answer it holds.
fn row(input: VectorLine<'_>) -> Result<(i64, i32), VectorError> {
    let [value, clamped] = input.fields()?;
    Ok((
        input.number("value", value)?,
        input.number("clamped", clamped)?,
    ))
}

#[test]
fn malformed_lean_vector_input_reports_placement_errors() {
    let input = VectorLine {
        number: 11,
        text: "0\tbad",
    };
    let error = row(input).expect_err("invalid clamp value must return an error");
    assert_eq!(
        (error.line, error.context, error.token.as_str()),
        (11, "clamped", "bad")
    );
    let unknown_layout = RubyReading {
        layout: "unknown",
        advances: &[EM],
    };
    assert_eq!(
        placed(input, unknown_layout, Remainder::Leading, &[EM])
            .expect_err("unknown layout")
            .context,
        "layout"
    );
    let centered = RubyReading {
        layout: "mono",
        advances: &[EM],
    };
    assert_eq!(
        expected_spaces(input, centered, 0, &[0])
            .expect_err("missing centered spaces")
            .context,
        "spaces"
    );
    let distributed = RubyReading {
        layout: "jis",
        advances: &[EM],
    };
    assert_eq!(
        expected_spaces(input, distributed, 0, &[])
            .expect_err("missing distributed spaces")
            .context,
        "spaces"
    );
}

#[test]
fn clamp_i32_answers_every_row_as_the_lean_model_does() -> Result<(), VectorError> {
    for input in rows(VECTORS, "value\tclamped", 350)? {
        let (value, clamped) = row(input)?;
        input.equal(
            &clamp_i32(value),
            &clamped,
            format_args!("clamp_i32({value}) differs from the Lean model"),
        )?;
    }
    Ok(())
}

/// The vectors of `proportional_shares`, as the oracle wrote them: a line naming the columns, then one total and weights and the model's shares to a line.
const SHARES_VECTORS: &str =
    include_str!("../../../../../proofs/lean/vectors/proportional_shares.tsv");

#[test]
fn proportional_shares_answers_every_row_as_the_lean_model_does() -> Result<(), VectorError> {
    for input in rows(SHARES_VECTORS, "remainder\ttotal\tweights\tshares", 3_000)? {
        let [answer, total, weights, expected] = input.fields()?;
        let total: i64 = input.number("total", total)?;
        let weights: Vec<i32> = input.numbers("weights", weights)?;
        let expected: Vec<i32> = input.numbers("shares", expected)?;
        let shares = proportional_shares(total, &weights, input.remainder(answer)?);
        let number = input.number;
        input.equal(&shares, &expected, format_args!("proportional_shares({total}, {weights:?}, {answer}) at line {number} differs from the Lean model"))?;
    }
    Ok(())
}

/// The vectors of `place_ruby_span`, as the oracle wrote them: a line naming the columns, then to a line how a span is set, a remainder, the advance of its base character and those of its ruby characters, and the spaces the models give it.
const SPAN_VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/place_ruby_span.tsv");

/// The columns the oracle writes for the spans, in its order.
const SPAN_COLUMNS: &str = "layout\tremainder\tbase\treading\tspaces";

/// The em of the fixtures' text.
const EM: i32 = 1_000;

#[derive(Clone, Copy)]
struct RubyReading<'a> {
    layout: &'a str,
    advances: &'a [i32],
}

fn span_context<'a>(
    paragraph: &'a Paragraph,
    style: &'a Style,
    exact_inline: &'a [WideOffset<Inline>],
) -> RubySpanContext<'a> {
    RubySpanContext {
        paragraph,
        style,
        line: LineContext {
            start: 0,
            end: paragraph.text().clusters().len(),
            index: 0,
        },
        exact_inline,
        id: RubySpanId {
            construct: ConstructIndex::new(0),
            ordinal: 0,
        },
        overrides: None,
    }
}

/// Place the span one row describes over base characters as wide as `bases`, and measure it: how far inside its base the reading starts, how far apart each two of its characters are, and how far inside the base it ends, each negative where the reading reaches past.
///
/// The base characters `日` are set end to end at the start of a line, each a cluster as wide as `bases` says, and the ruby characters `あ` are each a cluster as wide as the row says.
#[cfg(test)]
fn placed(
    input: VectorLine<'_>,
    reading: RubyReading<'_>,
    remainder: Remainder,
    bases: &[i32],
) -> Result<Vec<i64>, VectorError> {
    let RubyReading {
        layout,
        advances: reading,
    } = reading;
    let text = input.shaped(
        "base",
        VectorText {
            character: '日',
            advances: bases,
            em: EM,
        },
    )?;
    let range = 0..text.source().len();
    let base_clusters: Vec<(Range<usize>, i32)> = text
        .clusters()
        .iter()
        .map(|cluster| (cluster.range(), cluster.advance_units()))
        .collect();
    let paragraph = Paragraph::builder(text, crate::axis::InlineExtent::from_units(i32::MAX))
        .build()
        .map_err(|error| input.error("base", input.text, error))?;
    let mut extent = 0_i32;
    let mut clusters = Vec::new();
    let mut exact_inline = Vec::new();
    for (ordinal, (cluster_range, advance)) in base_clusters.into_iter().enumerate() {
        exact_inline.push(WideOffset::<Inline>::from_wide(i64::from(extent)));
        clusters.push(ClusterPlacement {
            origin: PlacementOrigin::Cluster(ordinal),
            range: cluster_range,
            inline: crate::InlineOffset::from_units(extent),
            block: crate::BlockOffset::zero(),
            advance: crate::InlineExtent::from_units(advance),
            size: Size::square(EM).map_err(|error| input.error("size", input.text, error))?,
            frame: Frame::FullEm,
            writing_mode: paragraph.writing_mode,
            transform: CoordinateTransform::Identity,
        });
        extent = extent
            .checked_add(advance)
            .ok_or_else(|| input.error("base", input.text, "base extent overflow"))?;
    }
    let mut line = Line {
        range: range.clone(),
        inline_origin: crate::InlineOffset::zero(),
        block_origin: crate::BlockOffset::from_units(EM),
        inline_extent: crate::InlineExtent::from_units(extent),
        block_extent: crate::BlockExtent::from_units(EM),
        clusters,
        attachments: Vec::new(),
        trims: Vec::new(),
    };
    let annotation = input.shaped(
        "reading",
        VectorText {
            character: 'あ',
            advances: reading,
            em: EM,
        },
    )?;
    let distribution = span_distribution(input, layout)?;
    let style = Style::builder()
        .remainder(remainder)
        .build()
        .map_err(|error| input.error("style", input.text, error))?;
    let span = RubySpan {
        annotation: &annotation,
        base_range: range,
        annotation_range: 0..annotation.source().len(),
        distribution,
    };
    place_ruby_span(
        &mut line,
        &span_context(&paragraph, &style, &exact_inline),
        &span,
    )
    .map_err(|error| input.error("placements", input.text, error))?;
    measure_reading(input, &line, reading.len(), extent)
}

fn span_distribution(
    input: VectorLine<'_>,
    layout: &str,
) -> Result<Option<GroupRubyDistribution>, VectorError> {
    match layout {
        "mono" => Ok(None),
        "jis" => Ok(Some(GroupRubyDistribution::Jis)),
        "flush" => Ok(Some(GroupRubyDistribution::Flush)),
        _ => Err(input.error("layout", layout, "expected mono, jis or flush")),
    }
}

fn measure_reading(
    input: VectorLine<'_>,
    line: &Line,
    reading_count: usize,
    extent: i32,
) -> Result<Vec<i64>, VectorError> {
    if line.attachments.len() != reading_count {
        return Err(input.error(
            "placements",
            input.text,
            "place_ruby_span must place each reading cluster once",
        ));
    }
    let mut reached = 0_i64;
    let mut measured = Vec::new();
    for attachment in &line.attachments {
        let inline = i64::from(attachment.inline.units());
        measured.push(input.distance("placements", reached, inline)?);
        reached = input.sum(
            "placements",
            [inline, i64::from(attachment.advance.units())],
        )?;
    }
    measured.push(input.distance("placements", reached, i64::from(extent))?);
    Ok(measured)
}

fn expected_spaces(
    input: VectorLine<'_>,
    reading: RubyReading<'_>,
    difference: i64,
    spaces: &[i64],
) -> Result<Vec<i64>, VectorError> {
    let RubyReading {
        layout,
        advances: reading,
    } = reading;
    if layout == "mono" {
        let [start, end] = spaces else {
            return Err(input.error("spaces", input.text, "centered reading requires two spaces"));
        };
        let placed = |space: i64| {
            if difference < 0 {
                input.require("spaces", space.checked_neg(), "space negation overflow")
            } else {
                Ok(space)
            }
        };
        let mut expected = alloc::vec![placed(*start)?];
        expected.extend(reading.iter().skip(1).map(|_| 0_i64));
        expected.push(placed(*end)?);
        Ok(expected)
    } else {
        let (before_last, last) = input.require(
            "spaces",
            spaces.split_at_checked(reading.len()),
            "missing distributed spaces",
        )?;
        let [trailing] = last else {
            return Err(input.error(
                "spaces",
                input.text,
                "distributed reading requires one trailing space",
            ));
        };
        let unapplied = input.distance(
            "spaces",
            input.sum("spaces", spaces.iter().copied())?,
            difference,
        )?;
        let mut expected = before_last.to_vec();
        expected.push(input.sum("spaces", [*trailing, unapplied])?);
        Ok(expected)
    }
}

#[test]
fn place_ruby_span_sets_every_row_as_the_lean_models_do() -> Result<(), VectorError> {
    for input in rows(SPAN_VECTORS, SPAN_COLUMNS, 950)? {
        let line = input.text;
        let [layout, answer, base, reading, spaces] = input.fields()?;
        let remainder = input.remainder(answer)?;
        let base: i32 = input.number("base", base)?;
        let reading: Vec<i32> = input.numbers("reading", reading)?;
        let spaces: Vec<i64> = input.numbers("spaces", spaces)?;
        let difference = input.distance(
            "base",
            input.sum("reading", reading.iter().copied().map(i64::from))?,
            i64::from(base),
        )?;
        let first_half = base
            .checked_div(2)
            .ok_or_else(|| input.error("base", input.text, "base halving overflow"))?;
        let halves = [
            first_half,
            base.checked_sub(first_half)
                .ok_or_else(|| input.error("base", input.text, "base split overflow"))?,
        ];
        let reading = RubyReading {
            layout,
            advances: &reading,
        };
        let expected = expected_spaces(input, reading, difference, &spaces)?;
        for bases in [&[base][..], &halves[..]] {
            input.equal(
                &placed(input, reading, remainder, bases)?,
                &expected,
                format_args!("place_ruby_span sets the reading over {} base character(s) otherwise than the Lean models at {line}", bases.len()),
            )?;
        }
    }
    Ok(())
}

#[test]
fn select_tab_stop_uses_the_first_unused_position_past_the_cursor() -> Result<(), VectorError> {
    use crate::axis::InlineExtent;
    use crate::paragraph::{TabAlignment, TabStop};

    const POSITIONS: &str = include_str!("../../../../../proofs/lean/vectors/tab_positions.tsv");
    for input in rows(POSITIONS, "stops\tused\tcursor\tindex\tposition", 159)? {
        let [stops, used, cursor, index, position] = input.fields()?;
        let stops = input
            .numbers::<i32>("stops", stops)?
            .into_iter()
            .map(|p| {
                TabStop::new(InlineExtent::from_units(p), TabAlignment::Start)
                    .map_err(|error| input.error("stops", stops, error))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let used = input.number("used", used)?;
        let cursor = WideOffset::from_wide(input.number("cursor", cursor)?);
        let expected = match (index, position) {
            ("none", "none") => None,
            _ => Some((
                input.number("index", index)?,
                input.number("position", position)?,
            )),
        };
        let chosen = super::select_tab_stop(&stops, used, cursor);
        input.equal(
            &chosen.map(|(i, stop)| (i, stop.position_units())),
            &expected,
            "tab stop in line order",
        )?;
    }
    Ok(())
}
