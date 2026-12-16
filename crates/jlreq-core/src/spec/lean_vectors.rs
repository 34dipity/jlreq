// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the generated lookups on every pair in the Lean appendix model.
//! Distinct odd sizes expose a swapped referent or a change to rounding.

use super::{
    CLASS_COUNT, ClassPair, RawRangedCell, ReductionTable, Size, SolidSides, TableOneBoundary,
    expansion_cell, reduction_cell, table_one_space_components, table_two_cell,
};
use crate::generated::RawHang;

const TABLES: &str = include_str!("../../../../proofs/lean/vectors/appendix_tables.tsv");

#[derive(Debug, PartialEq, Eq)]
enum Difference {
    MissingCell,
    MalformedVector,
    Spacing,
    RubyOrProhibition,
    Break,
    Adjustment,
}

#[test]
fn table_one_space_components_keeps_the_quarter_on_the_following_dot() {
    const DOTS: &str = include_str!("../../../../proofs/lean/vectors/dot_spacing.tsv");
    let mut rows = DOTS.lines();
    assert_eq!(
        rows.next(),
        Some("table\tclass\tleft\tright\tbefore\tafter\tstages\tweights\tcapacities")
    );
    assert_eq!(rows.clone().count(), 45);
    for row in rows {
        let [order, class, left, right, before, after, _, _, _]: [&str; 9] = row
            .split('\t')
            .collect::<alloc::vec::Vec<_>>()
            .try_into()
            .expect("nine fields");
        let order = match order {
            "3" => ReductionTable::Table3,
            "4" => ReductionTable::Table4,
            "5" => ReductionTable::Table5,
            _ => panic!("unexpected reduction table in {row}"),
        };
        let right = right.parse::<i32>().expect("following em");
        let components = table_one_space_components(TableOneBoundary {
            order,
            classes: ClassPair::new(class.parse().expect("preceding class"), super::MIDDLE_DOT),
            before_size: Size::square(left.parse().expect("preceding em")).expect("size"),
            after_size: Size::square(right).expect("size"),
            solid: SolidSides {
                before: false,
                after: false,
            },
        });
        assert_eq!(
            components,
            [
                before.parse().expect("preceding space"),
                after.parse().expect("following space")
            ],
            "{row}"
        );
    }
}

fn spacing(before: u8, after: u8, field: &str, rule: &str) -> Result<(), Difference> {
    let cell = crate::generated::table1::cell(before, after).ok_or(Difference::MissingCell)?;
    let (token, distances) = field.split_once(':').ok_or(Difference::MalformedVector)?;
    let (left, right) = distances
        .split_once(',')
        .ok_or(Difference::MalformedVector)?;
    let left = left
        .parse::<i32>()
        .map_err(|_| Difference::MalformedVector)?;
    let right = right
        .parse::<i32>()
        .map_err(|_| Difference::MalformedVector)?;
    let hang = match token {
        "ruby hang" => RawHang::OverCharacter,
        _ if token.ends_with(" hang") => RawHang::OverSpace,
        _ => RawHang::None,
    };
    if (cell.prohibited, cell.hang, cell.rule) != (token == "×", hang, rule) {
        return Err(Difference::RubyOrProhibition);
    }
    for preceding in [false, true] {
        for following in [false, true] {
            let actual = table_one_space_components(TableOneBoundary {
                order: ReductionTable::Table3,
                classes: ClassPair::new(before, after),
                before_size: Size::square(1001).map_err(|_| Difference::MalformedVector)?,
                after_size: Size::square(503).map_err(|_| Difference::MalformedVector)?,
                solid: SolidSides {
                    before: preceding,
                    after: following,
                },
            });
            let expected: [i32; 2] = [
                if preceding { 0 } else { left },
                if following { 0 } else { right },
            ];
            if actual != expected {
                return Err(Difference::Spacing);
            }
        }
    }
    Ok(())
}

fn movement(table: u8, before: u8, after: u8) -> Option<&'static RawRangedCell> {
    let order = match table {
        3 => ReductionTable::Table3,
        4 => ReductionTable::Table4,
        5 => ReductionTable::Table5,
        6 => return expansion_cell(before, after),
        _ => return None,
    };
    reduction_cell(order, before, after)
}

fn check_cell(table: u8, before: u8, after: u8, field: &str) -> Result<(), Difference> {
    let legend = match table {
        1 => "B.1",
        2 => "C",
        3..=5 => "D.1",
        6 => "E",
        _ => return Err(Difference::MalformedVector),
    };
    let (token, rule) = field.split_once('@').unwrap_or((field, legend));
    if table == 1 {
        return spacing(before, after, token, rule);
    }
    if table == 2 {
        let cell = table_two_cell(before, after).ok_or(Difference::MissingCell)?;
        let levels = match token {
            "blank" => 0,
            "×" | "not" => 0b1111,
            _ => return Err(Difference::MalformedVector),
        };
        if (cell.prohibited, cell.levels, cell.rule) != (token == "×", levels, rule) {
            return Err(Difference::Break);
        }
        return Ok(());
    }
    let cell = movement(table, before, after).ok_or(Difference::MissingCell)?;
    let (amount, stage) = token.split_once(" stage ").unwrap_or((token, "0"));
    let stage = stage
        .parse::<u8>()
        .map_err(|_| Difference::MalformedVector)?;
    let limit: Option<i32> = match amount.split_once(['-', '=']).map(|(_, floor)| floor) {
        None => None,
        Some("0") => Some(0_i32),
        Some("1/8") => Some(90_i32),
        Some("1/4") => Some(180_i32),
        Some("1/2") => Some(360_i32),
        _ => return Err(Difference::MalformedVector),
    };
    let expected = (
        limit,
        amount.contains('='),
        amount == "residual",
        stage,
        rule,
    );
    if (
        cell.limit,
        cell.two_valued,
        cell.residual,
        cell.stage,
        cell.rule,
    ) != expected
    {
        return Err(Difference::Adjustment);
    }
    Ok(())
}

fn absent(table: u8, before: u8, after: u8) -> bool {
    match table {
        1 => crate::generated::table1::cell(before, after).is_none(),
        2 => table_two_cell(before, after).is_none(),
        _ => movement(table, before, after).is_none(),
    }
}

#[test]
fn malformed_vector_numbers_distinguish_bad_digits_from_overflow() {
    for (bad_digit, overflow) in [
        (
            spacing(5, 5, "pair:x,0", "B.2#3"),
            spacing(5, 5, "pair:2147483648,0", "B.2#3"),
        ),
        (
            spacing(5, 5, "pair:0,x", "B.2#3"),
            spacing(5, 5, "pair:0,2147483648", "B.2#3"),
        ),
        (
            check_cell(6, 8, 8, "0-1/4 stage x"),
            check_cell(6, 8, 8, "0-1/4 stage 256"),
        ),
    ] {
        let first = bad_digit.expect_err("invalid digit");
        let second = overflow.expect_err("overflow");
        assert_ne!(first, second);
        assert_ne!(first, Difference::MalformedVector);
    }
}

#[test]
fn lean_appendix_covers_every_table_coordinate() {
    let mut rows = TABLES.lines();
    assert_eq!(
        rows.next(),
        Some(
            "table\tbefore\t0\t1\t2\t3\t4\t5\t6\t7\t8\t9\t10\t11\t12\t13\t14\t15\t16\t17\t18\t19\t20\t21\t22\t23\t24\t25\t26\t27\t28\t29\t30"
        )
    );
    for table in 1..=6 {
        let present = |c| !matches!(c, 17 | 18) && (c != 0 || !matches!(table, 2 | 6));
        for before in 0..=CLASS_COUNT {
            let mut cells = if present(before) {
                let mut row = rows.next().unwrap_or_default().split('\t');
                assert_eq!(row.next().map(str::parse::<u8>), Some(Ok(table)));
                assert_eq!(row.next().map(str::parse::<u8>), Some(Ok(before)));
                Some(row)
            } else {
                None
            };
            for after in 0..=CLASS_COUNT {
                let field = match &mut cells {
                    Some(fields) => fields.next().unwrap_or_default(),
                    None => "-",
                };
                if present(before) && present(after) {
                    assert_eq!(
                        check_cell(table, before, after, field),
                        Ok(()),
                        "Table {table} {before} × {after} at {field}"
                    );
                } else {
                    assert_eq!(field, "-");
                    assert!(
                        absent(table, before, after),
                        "extra Table {table} cell at {before} × {after}"
                    );
                }
            }
            assert!(
                cells.and_then(|mut row| row.next()).is_none(),
                "extra column"
            );
        }
    }
    assert!(rows.next().is_none(), "extra row");
}
