// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check membership and effective metrics for equal, nested and crossing ranges.

mod composition_support;
mod text_support;

use composition_support::FixtureError;
use jlreq_core::{
    Cluster, ClusterRole, Construct, Frame, InlineExtent, InputErrorCode, Paragraph, ShapedText,
    Size, Style, WritingMode, compose,
};
use std::{collections::BTreeSet, ops::Range};

type Member = (Range<usize>, i32);

fn same_members(expected: &[Member], actual: &[Member]) -> bool {
    expected == actual
}

#[test]
fn duplicate_members_cannot_hide_omissions_at_equal_width() {
    let expected = [(0..1, 8), (1..2, 8)];
    let repeated = [(0..1, 8), (0..1, 8)];
    assert!(!same_members(&expected, &repeated), "duplicated 0..1");
    assert!(!same_members(&[(0..1, 8)], &[(0..1, 17)]), "lost formula");
    assert!(
        !same_members(&[(0..1, 17)], &[(0..1, 8)]),
        "invented formula"
    );
}

#[derive(Debug, Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    Warichu,
    Formula,
}

impl Kind {
    const ALL: [Self; 2] = {
        match Self::Warichu {
            Self::Warichu | Self::Formula => {},
        }
        [Self::Warichu, Self::Formula]
    };
}

#[derive(Debug, Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Span {
    kind: Kind,
    start: usize,
    end: usize,
}

impl Span {
    const fn construct(self) -> Construct {
        match self.kind {
            Kind::Warichu => Construct::warichu(self.start..self.end),
            Kind::Formula => Construct::formula(self.start..self.end),
        }
    }

    const fn crosses(self, other: Self) -> bool {
        let overlaps = other.start < self.end;
        overlaps && self.start < other.start && self.end < other.end
    }
}

#[derive(Clone, Copy, Debug)]
struct Input {
    mode: WritingMode,
    role: Option<ClusterRole>,
    measured: i32,
    em: Option<i32>,
}

impl Input {
    fn check(self, source: &str, spans: [Span; 2]) -> Result<(), FixtureError> {
        let size = self.em.map(Size::square).transpose()?;
        let clusters = text_support::characters(source).map(|(range, _)| {
            let cluster = Cluster::new(range, InlineExtent::from_units(self.measured));
            let cluster = if let Some(em) = size {
                cluster.with_size(em)
            } else {
                cluster
            };
            if let Some(role) = self.role {
                cluster.with_role(role)
            } else {
                cluster
            }
        });
        let text = ShapedText::new(source, Size::square(8)?, Frame::Proportional, clusters)?;
        let result = Paragraph::builder(text, InlineExtent::from_units(128))
            .writing_mode(self.mode)
            .constructs(spans.map(Span::construct))
            .build();
        let [left, right] = spans;
        if left.crosses(right) || right.crosses(left) {
            let expected = left.start.min(right.start)..left.end.max(right.end);
            let Err(error) = result else {
                return Err(FixtureError::Difference("accepted a crossing pair".into()));
            };
            if error.code() != InputErrorCode::CrossingConstructs
                || error.range() != Some(expected.clone())
            {
                return Err(format!("expected crossing {expected:?}, got {error:?}").into());
            }
            return Ok(());
        }
        let paragraph = result?;
        let layout = compose(&paragraph, &Style::default())?;
        let expected: Vec<_> = text_support::characters(source)
            .map(|(range, token)| {
                let math = token == '='
                    && spans.iter().any(|s| {
                        s.kind == Kind::Formula && s.start <= range.start && range.end <= s.end
                    });
                let width = if math {
                    self.em.unwrap_or(8)
                } else {
                    self.measured
                };
                (range, width)
            })
            .collect();
        let actual: Vec<_> = layout
            .lines()
            .iter()
            .flat_map(jlreq_core::Line::clusters)
            .map(|member| (member.range(), member.advance().units()))
            .collect();
        if !same_members(&expected, &actual) {
            return Err(format!("expected {expected:?}, got {actual:?}").into());
        }
        Ok(())
    }
}

fn metrics() -> impl Iterator<Item = Input> {
    [WritingMode::HorizontalTb, WritingMode::VerticalRl]
        .into_iter()
        .flat_map(|mode| {
            [None, Some(ClusterRole::Formula)]
                .into_iter()
                .flat_map(move |role| {
                    [7, 8, 9, 17].into_iter().flat_map(move |measured| {
                        [None, Some(6), Some(10)].into_iter().map(move |em| Input {
                            mode,
                            role,
                            measured,
                            em,
                        })
                    })
                })
        })
}

#[test]
fn formula_membership_and_warichu_coverage_survive_both_orders() {
    for length in 1..=4_usize {
        let mut declarations = Vec::new();
        for width in 1..=length {
            for start in 0..=length.checked_sub(width).expect("bounded width") {
                let end = start.checked_add(width).expect("bounded end");
                for kind in Kind::ALL {
                    declarations.push(Span { kind, start, end });
                }
            }
        }
        let mut seen = BTreeSet::new();
        for &left in &declarations {
            for &right in &declarations {
                let spans = [left, right];
                assert!(seen.insert(spans), "duplicate {spans:?}");
                let mut checked = BTreeSet::new();
                for input in metrics() {
                    for token in ["=", "x"] {
                        let source = token.repeat(length);
                        input.check(&source, spans).unwrap_or_else(|error| {
                            panic!("JLReq 3.4 and 3.7.4 {spans:?} {source} {input:?} {error}, rerun cargo test -p jlreq-core --test construct_ranges")
                        });
                        assert!(checked.insert((
                            source,
                            input.mode == WritingMode::VerticalRl,
                            input.role == Some(ClusterRole::Formula),
                            input.measured,
                            input.em
                        )));
                    }
                }
                assert_eq!(checked.len(), 96);
            }
        }
        let distinct = length
            .checked_mul(length.checked_add(1).expect("short"))
            .expect("short");
        assert_eq!(seen.len(), distinct.checked_pow(2).expect("short"));
    }
}
