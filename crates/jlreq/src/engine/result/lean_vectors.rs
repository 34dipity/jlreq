// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! `visual_order` against `Jlreq.Bidi.visualOrder` and the definitions it is made of, the Lean models `proofs/lean/THEOREMS.toml` proves the bidi theorems about.
//!
//! `just lean-vectors` evaluates the models over fixed lines and writes each as a row of `proofs/lean/vectors/visual_order.tsv`.
//! A row holds the line's cells, each as its level and the construct it carries, if any; the level `unitLevels` gives each unit; the order `reorder`, rule L2 as UAX #9 words it, puts the units in at those levels; the order `visualOrder` draws the cells in; and the order `visualCells` lays the cells out in when the units come in the reverse of their logical order.
//! Three tests read every row.
//!
//! - `visual_order` draws the line's cells in the order `visualOrder` does.
//! - `unicode-bidi`'s `reorder_visual`, which `visual_order` hands the units' levels to, puts units at the model's levels in the order `reorder` does, so rule L2 written from the text of UAX #9 and the crate that runs it are the same function at those levels.
//! - `visual_order` draws the same cells, every one at level 1, where every unit takes level 1 and rule L2 reverses the order of the units, in the order `visualCells` lays out the model's units reversed, so the units `visual_order` groups the cells into and the order it expands each one in are the model's, apart from rule L2.
//!
//! The raw-byte model normalizes rejected embedding levels to level 0 before this bridge constructs native `Level` inputs.
//! Production accepts that native type directly and performs no such fallback.
//! Where they hold, what the theorems say of the models they say of `visual_order` at those inputs.
//!
//! The rows at the edges name construct ordinals up to `usize::MAX` of a 64-bit target, which is where the vectors are checked.
//! A narrower target has no `usize` that large, so the tests pass over a row naming an ordinal its `usize` cannot hold rather than panic on reading it.

use unicode_bidi::{BidiInfo, Level};

use super::{AtomicUnitOwner, Cell, GeometryOwner, visual_order};
use crate::GlyphTransform;
use jlreq_core::{BlockOffset, InlineExtent, InlineOffset};

/// The vectors, as the oracle wrote them: a line naming the columns, then one line of cells and what the models answer for it to a line.
const VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/visual_order.tsv");

/// The columns the oracle writes, in its order.
const COLUMNS: &str = "cells\tunit_levels\tunit_order\torder\treversed";
const MIN_VECTOR_ROWS_EXCLUSIVE: usize = 3_800;

/// One row of the vectors.
struct Row {
    /// Each cell's level and the construct it carries, if any, in logical order.
    cells: Vec<(u8, Option<usize>)>,
    /// The level the model gives each unit, in logical order.
    unit_levels: Vec<u8>,
    /// The units in the order rule L2 puts them in at those levels, by index.
    unit_order: Vec<usize>,
    /// The cells in the order the model draws them in, by index.
    order: Vec<usize>,
    /// The cells as the model's units lay them out when the units come in the reverse of their logical order, by index.
    reversed: Vec<usize>,
}

/// The items of one field: none where it is `none`, and otherwise the ones its commas separate.
fn items(field: &str) -> Vec<&str> {
    if field == "none" {
        Vec::new()
    } else {
        field.split(',').collect()
    }
}

/// A level of one field, which a `u8` holds as a cell's level does.
fn level(text: &str) -> u8 {
    text.parse().expect("a level of the vectors is a u8")
}

/// An index of one field, of a cell or of a unit of a line.
fn index(text: &str) -> usize {
    text.parse().expect("an index of the vectors is a usize")
}

/// One cell of a row, written as its level and then `@` and the ordinal of the construct it carries where it carries one, or none where that ordinal is larger than this target's `usize`.
fn cell(text: &str) -> Option<(u8, Option<usize>)> {
    let Some((at, ordinal)) = text.split_once('@') else {
        return Some((level(text), None));
    };
    let wide: u64 = ordinal
        .parse()
        .expect("a construct ordinal of the vectors is a u64");
    let Ok(construct) = usize::try_from(wide) else {
        return None;
    };
    Some((level(at), Some(construct)))
}

/// One row of the vectors, read, or none where it names a construct ordinal larger than this target's `usize`.
fn row(line: &str) -> Option<Row> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [cells, unit_levels, unit_order, order, reversed] = fields.as_slice() else {
        panic!("a row holds five fields: {line}");
    };
    Some(Row {
        cells: items(cells)
            .into_iter()
            .map(cell)
            .collect::<Option<Vec<_>>>()?,
        unit_levels: items(unit_levels).into_iter().map(level).collect(),
        unit_order: items(unit_order).into_iter().map(index).collect(),
        order: items(order).into_iter().map(index).collect(),
        reversed: items(reversed).into_iter().map(index).collect(),
    })
}

/// Every row of the vectors, after the line naming the columns.
fn rows() -> Vec<Row> {
    let mut lines = VECTORS.lines();
    assert_eq!(
        lines.next(),
        Some(COLUMNS),
        "the vectors open with the columns these tests read"
    );
    let rows: Vec<Row> = lines.filter_map(row).collect();
    assert!(
        rows.len() > MIN_VECTOR_ROWS_EXCLUSIVE,
        "the vectors hold {} row(s), which is not the file the oracle writes",
        rows.len()
    );
    rows
}

/// The line `cells` describes, each cell at its level and carrying its construct, and nothing else `visual_order` could read.
fn line(cells: &[(u8, Option<usize>)]) -> Vec<Cell> {
    cells
        .iter()
        .map(|&(level, construct)| Cell {
            clusters: Vec::new(),
            source_range: 0..0,
            inline: InlineOffset::zero(),
            block: BlockOffset::zero(),
            advance: InlineExtent::zero(),
            level: match Level::new(level) {
                Ok(accepted) => accepted,
                Err(unicode_bidi::level::Error::OutOfRangeNumber) => Level::ltr(),
            },
            transform: GlyphTransform::Identity,
            construct,
            geometry_owner: construct.map(GeometryOwner),
            atomic_owner: construct.map(|owner| AtomicUnitOwner {
                start: owner,
                end: owner,
            }),
            trailing_gap: InlineExtent::zero(),
        })
        .collect()
}

#[test]
fn visual_order_draws_every_line_in_the_order_the_lean_model_does() {
    for Row { cells, order, .. } in rows() {
        assert_eq!(
            visual_order(&line(&cells)).unwrap(),
            order,
            "visual_order draws the cells {cells:?} otherwise than the Lean model"
        );
    }
}

#[test]
fn unicode_bidi_puts_units_in_the_order_rule_l2_does_in_the_lean_model() {
    for Row {
        unit_levels,
        unit_order,
        ..
    } in rows()
    {
        let levels: Vec<Level> = unit_levels
            .iter()
            .map(|level| {
                Level::new(*level).expect("the model gives a unit a level unicode-bidi takes")
            })
            .collect();
        assert_eq!(
            BidiInfo::reorder_visual(&levels),
            unit_order,
            "unicode-bidi reorders units at the levels {unit_levels:?} otherwise than rule L2 in the Lean model"
        );
    }
}

#[test]
fn visual_order_expands_every_unit_the_lean_model_forms_as_the_model_does() {
    for Row {
        cells, reversed, ..
    } in rows()
    {
        let flat: Vec<(u8, Option<usize>)> =
            cells.iter().map(|&(_, construct)| (1, construct)).collect();
        assert_eq!(
            visual_order(&line(&flat)).unwrap(),
            reversed,
            "visual_order draws the cells {cells:?}, every one at level 1, otherwise than the Lean model lays out its units reversed"
        );
    }
}
