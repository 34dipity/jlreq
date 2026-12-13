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
