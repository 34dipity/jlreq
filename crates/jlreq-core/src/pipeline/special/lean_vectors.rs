// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Compare the paragraph rules inside a warichu with the choices in section 3.4.2.

use crate::axis::InlineExtent;
use crate::construct::Construct;
use crate::model::{Cluster, Frame, ShapedText, Size};
use crate::paragraph::{Break, Paragraph};
use crate::style::{KinsokuLevel, RelaxationMechanism, Style};

use super::super::vector_input::{VectorError, rows};
use super::choose_warichu_split;

#[test]
fn choose_warichu_split_obeys_paragraph_rules_before_balancing() -> Result<(), VectorError> {
    const VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/warichu_split.tsv");
    const HEADER: &str = "source\twidths\toffsets\tstrict\tvery-strict";
    for input in rows(VECTORS, HEADER, 255)? {
        let [source, widths, offsets, strict, strictest] = input.fields()?;
        let advances = input.numbers::<i32>("widths", widths)?;
        let count = source.chars().count();
        input.equal(&advances.len(), &count, "cluster count")?;
        let starts = source.char_indices().map(|(offset, _)| offset);
        let ends = starts.clone().skip(1).chain(core::iter::once(source.len()));
        let clusters = starts
            .zip(ends)
            .zip(advances)
            .map(|((start, end), advance)| {
                Cluster::new(start..end, InlineExtent::from_units(advance))
            });
        let size = Size::square(500).map_err(|error| input.error("em", source, error))?;
        let text = ShapedText::new(source, size, Frame::FullEm, clusters)
            .map_err(|error| input.error("clusters", source, error))?;
        let offered = input.numbers::<usize>("offsets", offsets)?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(2000))
            .constructs([Construct::warichu(0..source.len())])
            .breaks(offered.into_iter().map(Break::allowed))
            .build()
            .map_err(|error| input.error("warichu", source, error))?;
        for (level, answer) in [
            (KinsokuLevel::Strict, strict),
            (KinsokuLevel::VeryStrict, strictest),
        ] {
            let style = Style {
                kinsoku_level: level,
                relaxation_mechanism: RelaxationMechanism::Matrix,
                ..Style::jlreq_2020()
            };
            let split = choose_warichu_split(&paragraph, &style, 0..count);
            input.equal(
                &split,
                &input.number("split", answer)?,
                format_args!("{level:?}"),
            )?;
        }
    }
    Ok(())
}

#[test]
fn choose_warichu_split_respects_forbidden_pairs_before_balancing() -> Result<(), VectorError> {
    const VECTORS: &str =
        include_str!("../../../../../proofs/lean/vectors/warichu_prohibitions.tsv");
    const HEADER: &str = "source\tlevel\tordinal\tpermitted\tfirst\tsecond\tselected";
    for input in rows(VECTORS, HEADER, 79)? {
        let [source, level, ordinal, permitted, first, second, selected] = input.fields()?;
        let level = input.number::<usize>("level", level)?;
        let style = Style {
            kinsoku_level: *input.require(
                "level",
                KinsokuLevel::ALL.get(level),
                "unknown level",
            )?,
            relaxation_mechanism: RelaxationMechanism::Matrix,
            ..Style::jlreq_2020()
        };
        let ordinal = input.number::<usize>("ordinal", ordinal)?;
        let count = source.chars().count();
        let (offset, _) = input.require(
            "ordinal",
            source.char_indices().nth(ordinal),
            "missing boundary",
        )?;
        let ends = source
            .char_indices()
            .skip(1)
            .map(|(i, _)| i)
            .chain(core::iter::once(source.len()));
        let clusters = source.char_indices().zip(ends).map(|((start, ch), end)| {
            let cluster = Cluster::new(start..end, InlineExtent::from_units(500));
            if ch.is_ascii_alphabetic() {
                cluster.with_frame(Frame::Proportional)
            } else {
                cluster
            }
        });
        let size = Size::square(500).map_err(|error| input.error("em", source, error))?;
        let text = ShapedText::new(source, size, Frame::FullEm, clusters)
            .map_err(|error| input.error("clusters", source, error))?;
        let paragraph = Paragraph::builder(text, InlineExtent::from_units(2000))
            .constructs([Construct::warichu(0..source.len())])
            .build()
            .map_err(|error| input.error("warichu", source, error))?;
        input.equal(
            &super::break_is_legal(&paragraph, &style, offset),
            &input.flag("permitted", permitted)?,
            "Table 2 and C.3 at the split",
        )?;
        input.equal(
            &(
                super::warichu_lane_width(&paragraph, &style, &(0..ordinal)),
                super::warichu_lane_width(&paragraph, &style, &(ordinal..count)),
            ),
            &(
                input.number("first", first)?,
                input.number("second", second)?,
            ),
            "lengths after division",
        )?;
        input.equal(
            &choose_warichu_split(&paragraph, &style, 0..count),
            &input.number("selected", selected)?,
            "chosen boundary",
        )?;
    }
    Ok(())
}
