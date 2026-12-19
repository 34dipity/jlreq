// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Look up each independently transcribed cell by its two class labels.

extern crate std;

use crate::generated::{RawHang, table1};
use crate::spec::{
    ClassPair, SolidSides, TableOneBoundary, expansion_cell, reduction_cell,
    table_one_space_components, table_two_cell,
};
use crate::style::ReductionTable;
use crate::tests::FixtureError;
use alloc::collections::BTreeSet;
use alloc::{format, vec::Vec};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Key {
    table: u8,
    before: u8,
    after: u8,
}

fn required() -> BTreeSet<Key> {
    let mut keys = BTreeSet::new();
    for table in 1..=6 {
        let first = u8::from(matches!(table, 2 | 6));
        let axis = (first..=16).chain(19..=30);
        for before in axis.clone() {
            for after in axis.clone() {
                keys.insert(Key {
                    table,
                    before,
                    after,
                });
            }
        }
    }
    keys
}

fn coordinate(label: &str, edge: &str) -> Option<u8> {
    if label == edge {
        return Some(0);
    }
    let Ok(number) = label.strip_prefix("cl-")?.parse::<u8>() else {
        return None;
    };
    (number > 0 && label == format!("cl-{number:02}")).then_some(number)
}

fn spacing(key: Key, token: &str, note: &str) -> Result<(), FixtureError> {
    check_spacing(
        key,
        (token, note),
        measurements(),
        table_one_space_components,
    )
}

fn check_spacing(
    key: Key,
    (token, note): (&str, &str),
    inputs: impl Iterator<Item = Measurement>,
    mut measure: impl FnMut(TableOneBoundary) -> [i32; 2],
) -> Result<(), FixtureError> {
    let cell = table1::cell(key.before, key.after).ok_or("missing Table 1 cell")?;
    let rule = if note.is_empty() { "B.1" } else { note };
    let terms: &[(bool, i32)] = match token {
        "×" | "blank" | "ruby hang" => &[],
        "1/2 be" | "1/2 be hang" => &[(false, 360)],
        "1/4 be" | "1/4 be hang" => &[(false, 180)],
        "1/2 af" | "1/2 af hang" => &[(true, 360)],
        "1/4 af" | "1/4 af hang" => &[(true, 180)],
        "1/2 be + 1/4 af" => &[(false, 360), (true, 180)],
        "1/4 be + 1/4 af" => &[(false, 180), (true, 180)],
        _ => return Err(FixtureError::Difference(format!("unknown spacing {token}"))),
    };
    let hanging = match token {
        "ruby hang" => RawHang::OverCharacter,
        other if other.ends_with(" hang") => RawHang::OverSpace,
        _ => RawHang::None,
    };
    if cell.rule != rule
        || cell.prohibited != (token == "×")
        || cell.hang != hanging
        || !cell
            .terms
            .iter()
            .map(|term| (term.trailing, term.amount))
            .eq(terms.iter().copied())
    {
        return Err(FixtureError::Difference(format!(
            "expected {rule} {token}, got {cell:?}"
        )));
    }
    let mut measured = 0_usize;
    for (ordinal, input) in inputs.enumerate() {
        if input.rank() != Some(ordinal) {
            return Err(FixtureError::Difference(format!(
                "{rule} {key:?}: expected measurement #{ordinal}, got {input:?}, rerun just conform-tables"
            )));
        }
        let Measurement {
            order,
            left,
            right,
            before,
            after,
        } = input;
        let omit = before || (order == ReductionTable::Table4 && (key.before, key.after) == (7, 5));
        let expected = [
            component(terms, false, if omit { 0 } else { left })?,
            component(terms, true, if after { 0 } else { right })?,
        ];
        let actual = measure(input.boundary(key)?);
        if actual != expected {
            return Err(FixtureError::Difference(format!(
                "{rule} {key:?} #{ordinal} {input:?}: expected {expected:?}, got {actual:?}, rerun just conform-tables"
            )));
        }
        measured = ordinal.checked_add(1).ok_or("spacing count overflow")?;
    }
    if measured != 3_468 {
        return Err("missing spacing measurement".into());
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
struct Measurement {
    order: ReductionTable,
    left: i32,
    right: i32,
    before: bool,
    after: bool,
}

impl Measurement {
    fn rank(self) -> Option<usize> {
        let (Ok(left), Ok(right)) = (
            SIZES.binary_search(&self.left),
            SIZES.binary_search(&self.right),
        ) else {
            return None;
        };
        let table = match self.order {
            ReductionTable::Table3 => 0,
            ReductionTable::Table4 => 1,
            ReductionTable::Table5 => 2,
        };
        [
            (SIZES.len(), right),
            (3, table),
            (2, usize::from(self.before)),
            (2, usize::from(self.after)),
        ]
        .into_iter()
        .try_fold(left, |rank, (radix, digit)| {
            rank.checked_mul(radix)?.checked_add(digit)
        })
    }

    fn boundary(self, key: Key) -> Result<TableOneBoundary, FixtureError> {
        Ok(TableOneBoundary {
            order: self.order,
            classes: ClassPair::new(key.before, key.after),
            before_size: crate::Size::square(self.left)?,
            after_size: crate::Size::square(self.right)?,
            solid: SolidSides {
                before: self.before,
                after: self.after,
            },
        })
    }
}

fn measurements() -> impl Iterator<Item = Measurement> {
    use ReductionTable::{Table3, Table4, Table5};
    SIZES.into_iter().flat_map(|left| {
        SIZES.into_iter().flat_map(move |right| {
            [Table3, Table4, Table5].into_iter().flat_map(move |order| {
                [(false, false), (false, true), (true, false), (true, true)]
                    .into_iter()
                    .map(move |(before, after)| Measurement {
                        order,
                        left,
                        right,
                        before,
                        after,
                    })
            })
        })
    })
}

const SIZES: [i32; 17] = [
    1,
    2,
    3,
    4,
    5,
    7,
    8,
    9,
    503,
    719,
    720,
    721,
    999,
    1000,
    1001,
    2_147_483_646,
    i32::MAX,
];

fn component(terms: &[(bool, i32)], following: bool, size: i32) -> Result<i32, FixtureError> {
    let Some((_, units)) = terms.iter().find(|(trailing, _)| *trailing == following) else {
        return Ok(0);
    };
    let divisor = match units {
        360_i32 => 2_u32,
        180_i32 => 4_u32,
        _ => return Err("unknown fraction".into()),
    };
    let em = u32::try_from(size).map_err(|error| FixtureError::Difference(format!("{error}")))?;
    i32::try_from(em.div_ceil(divisor))
        .map_err(|error| FixtureError::Difference(format!("{error}")))
}

fn breaks(key: Key, token: &str, note: &str) -> Result<(), FixtureError> {
    let cell = table_two_cell(key.before, key.after).ok_or("missing Table 2 cell")?;
    let rule = if note.is_empty() { "C" } else { note };
    let levels = match token {
        "blank" => 0,
        "not" | "×" => 15,
        _ => return Err(FixtureError::Difference(format!("unknown break {token}"))),
    };
    if (cell.rule, cell.prohibited, cell.levels) != (rule, token == "×", levels) {
        return Err(FixtureError::Difference(format!(
            "expected {rule} {token}, got {cell:?}"
        )));
    }
    Ok(())
}

fn adjustment(key: Key, token: &str, note: &str) -> Result<(), FixtureError> {
    let reduction = |order| reduction_cell(order, key.before, key.after);
    let cell = match key.table {
        3 => reduction(ReductionTable::Table3),
        4 => reduction(ReductionTable::Table4),
        5 => reduction(ReductionTable::Table5),
        6 => expansion_cell(key.before, key.after),
        _ => None,
    }
    .ok_or("missing adjustment cell")?;
    let rule = match (note, key.table) {
        ("", 6) => "E",
        ("", _) => "D.1",
        _ => note,
    };
    let (stage, limit): (u8, Option<i32>) = match token {
        "×" | "blank" | "residual" | "1/2" | "1/4" => (0, None),
        "1/2-0 stage 2" | "1/2=0 stage 2" | "1/4-0 stage 2" => (2, Some(0_i32)),
        "1/2-0 stage 3" | "1/4=0 stage 3" => (3, Some(0_i32)),
        "1/2-0 stage 4" | "1/4-0 stage 4" => (4, Some(0_i32)),
        "1/2-0 stage 5" | "3/4-0 stage 5" => (5, Some(0_i32)),
        "3/4-1/2 stage 2" | "1/4-1/2 stage 2" => (2, Some(360_i32)),
        "3/4-1/2 stage 4" => (4, Some(360_i32)),
        "0-1/4 stage 3" | "1/2-1/4 stage 3" => (3, Some(180_i32)),
        "1/4-1/8 stage 4" => (4, Some(90_i32)),
        "1/4-1/8 stage 6" => (6, Some(90_i32)),
        _ => {
            return Err(FixtureError::Difference(format!(
                "unknown adjustment {token}"
            )));
        },
    };
    if (
        cell.rule,
        cell.stage,
        cell.limit,
        cell.two_valued,
        cell.residual,
    ) != (rule, stage, limit, token.contains('='), token == "residual")
    {
        return Err(FixtureError::Difference(format!(
            "expected {rule} {token}, got {cell:?}"
        )));
    }
    Ok(())
}

fn examine(
    pending: &mut BTreeSet<Key>,
    table: u8,
    language: &str,
    line: &str,
) -> Result<(), FixtureError> {
    let fields: Vec<_> = line.split('\t').collect();
    let &[source, number, left, right, token, note] = fields.as_slice() else {
        return Err(FixtureError::Difference(format!(
            "expected six columns in {line}"
        )));
    };
    let file = table.checked_add(1).ok_or("table number overflow")?;
    if number != format!("{table}") || source != format!("table_{language}{file}.pdf") {
        return Err(FixtureError::Difference(format!(
            "expected {language} Table {table}, got {line}"
        )));
    }
    let key = Key {
        table,
        before: coordinate(left, "line-head").ok_or("invalid preceding class")?,
        after: coordinate(right, "line-end").ok_or("invalid following class")?,
    };
    key.compare(token, note)?;
    if !pending.remove(&key) {
        return Err(FixtureError::Difference(format!(
            "duplicate or unknown {key:?}"
        )));
    }
    Ok(())
}

impl Key {
    fn compare(self, token: &str, note: &str) -> Result<(), FixtureError> {
        match self.table {
            1 => spacing(self, token, note),
            2 => breaks(self, token, note),
            _ => adjustment(self, token, note),
        }
    }
}

#[test]
fn a_duplicate_size_cannot_cover_an_omitted_size_with_the_same_spacing() {
    let key = Key {
        table: 1,
        before: 7,
        after: 5,
    };
    let duplicated = measurements().map(|mut input| {
        if input.right == 7_i32 {
            input.right = 8_i32;
        }
        input
    });
    let result = check_spacing(
        key,
        ("1/2 be + 1/4 af", "B.2#5"),
        duplicated,
        table_one_space_components,
    );
    assert!(result.is_err(), "3,468 checks omitted every 7-unit dot");
}

#[test]
fn an_unequal_em_pair_must_test_the_visible_side_after_suppression() {
    let key = Key {
        table: 1,
        before: 7,
        after: 5,
    };
    let mut visited = false;
    let outcome = check_spacing(
        key,
        ("1/2 be + 1/4 af", "B.2#5"),
        measurements(),
        |boundary| {
            if boundary.order == ReductionTable::Table5
                && boundary.before_size == crate::Size::square(7).expect("preceding size")
                && boundary.after_size == crate::Size::square(9).expect("following size")
                && boundary.solid.before
                && !boundary.solid.after
            {
                visited = true;
                return [0, 2];
            }
            table_one_space_components(boundary)
        },
    );
    assert!(
        visited,
        "B.2#5 omitted a 7-unit comma followed by a 9-unit middle dot"
    );
    assert!(outcome.is_err(), "the visible quarter rounds up to 3");
}

#[test]
fn the_same_value_from_another_table_is_not_an_independent_check() {
    let mut pending = required();
    let wrong = "table_en3.pdf\t1\tcl-01\tcl-01\tblank\t";
    assert!(
        examine(&mut pending, 1, "en", wrong).is_err(),
        "accepted {wrong}"
    );
    let translated = "table_ja2.pdf\t1\tcl-01\tcl-01\tblank\t";
    assert!(
        examine(&mut pending, 1, "en", translated).is_err(),
        "accepted {translated}"
    );
    assert_eq!(pending.len(), 4_932);
}

#[test]
fn equal_cell_counts_cannot_conceal_a_swapped_spacing_rule() {
    let mut pending = required();
    let wrong = "table_en2.pdf\t1\tcl-01\tcl-01\t1/4 af\t";
    assert!(
        examine(&mut pending, 1, "en", wrong).is_err(),
        "accepted {wrong}"
    );
}

#[test]
#[ignore = "just conform-tables reads both transcriptions from the repository"]
fn every_lookup_matches_both_transcriptions() {
    for language in ["en", "ja"] {
        let mut pending = required();
        assert_eq!(pending.len(), 4_932);
        for table in 1..=6 {
            let path = format!("../../spec/captured/table{table}.{language}.tsv");
            let capture = std::fs::read_to_string(&path).expect("published table");
            for (line, row) in (1_usize..).zip(capture.lines()) {
                if !row.starts_with('#') && !row.starts_with("source\t") {
                    examine(&mut pending, table, language, row).unwrap_or_else(|error| {
                        panic!("{path}:{line} {row}: {error}, rerun just conform-tables")
                    });
                }
            }
        }
        assert!(
            pending.is_empty(),
            "missing {language} cell {:?}",
            pending.first()
        );
    }
}
