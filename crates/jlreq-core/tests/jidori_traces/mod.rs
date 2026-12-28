// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    Alignment, Construct, Frame, Paragraph, Style, TabAlignment, WritingMode, jidori_tab_paragraph,
    ruby_kind_fixtures, shaped,
};
use jlreq_core::trace::{Categories, Event, Fact, Trace};

#[test]
fn jidori_trace_omits_unplaced_nested_runs() {
    for nested in [0..3, 3..6] {
        let text = shaped("日本語", Frame::FullEm, 1_000).expect("three full cells");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(12_000))
            .constructs([Construct::jidori(0..6, 4), Construct::jidori(nested, 8)])
            .alignment(Alignment::Start)
            .build()
            .expect("the ranges may nest");
        assert_eq!(
            jidori_facts(&paragraph),
            [Fact::Jidori {
                construct: 0,
                cells: 4,
                natural: 2_000,
                target: 4_000,
                surplus: 2_000,
                sites: 1,
            }]
        );
    }
}

#[test]
fn jidori_trace_distinguishes_coincident_declarations() {
    for (first, second, target) in [(4, 6, 4_000), (6, 4, 6_000), (4, 4, 4_000)] {
        let text = shaped("日本", Frame::FullEm, 1_000).expect("two full cells");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(12_000))
            .constructs([
                Construct::jidori(0..6, first),
                Construct::jidori(0..6, second),
            ])
            .alignment(Alignment::Start)
            .build()
            .expect("the ranges may coincide");
        assert_eq!(
            jidori_facts(&paragraph),
            [Fact::Jidori {
                construct: 0,
                cells: first,
                natural: 2_000,
                target,
                surplus: target - 2_000,
                sites: 1,
            }]
        );
    }
}

#[test]
fn jidori_trace_keeps_the_callers_declaration_order() {
    for mode in WritingMode::ALL {
        let text = shaped("日本語文", Frame::FullEm, 1_000).expect("four full cells");
        let plain = Paragraph::builder(text.clone(), jlreq_core::InlineExtent::from_units(12_000))
            .writing_mode(mode)
            .build()
            .expect("valid plain line");
        assert_eq!(jidori_facts(&plain), []);
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(12_000))
            .constructs([Construct::jidori(6..12, 5), Construct::jidori(0..6, 3)])
            .writing_mode(mode)
            .alignment(Alignment::Start)
            .build()
            .expect("disjoint runs in reverse order");
        assert_eq!(
            jidori_facts(&paragraph),
            [
                Fact::Jidori {
                    construct: 0,
                    cells: 5,
                    natural: 2_000,
                    target: 5_000,
                    surplus: 3_000,
                    sites: 1,
                },
                Fact::Jidori {
                    construct: 1,
                    cells: 3,
                    natural: 2_000,
                    target: 3_000,
                    surplus: 1_000,
                    sites: 1,
                },
            ]
        );
    }
}

#[test]
fn jidori_trace_preserves_a_group_ruby_base() {
    for mode in WritingMode::ALL {
        let [_, _, group] = ruby_kind_fixtures().expect("valid group ruby");
        let text = shaped("日本", Frame::FullEm, 1_000).expect("two full cells");
        let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(6_000))
            .constructs([Construct::ruby(group), Construct::jidori(0..6, 3)])
            .writing_mode(mode)
            .alignment(Alignment::Start)
            .build()
            .expect("a group ruby on a single run");
        assert_eq!(
            jidori_facts(&paragraph),
            [Fact::Jidori {
                construct: 1,
                cells: 3,
                natural: 2_000,
                target: 3_000,
                surplus: 1_000,
                sites: 0,
            }]
        );
    }
}

#[test]
fn jidori_trace_reports_the_resolved_tab_measure() {
    for raw in [0, 10, 9_000] {
        for (stop, natural, surplus) in [(3_000, 4_000, 2_000), (5_500, 6_500, 0)] {
            let paragraph = jidori_tab_paragraph(
                "a\tb",
                &[1_000, raw, 1_000],
                (0..3, 6),
                &[(stop, TabAlignment::Start)],
            )
            .expect("one tab inside the run");
            assert_eq!(
                jidori_facts(&paragraph),
                [Fact::Jidori {
                    construct: 0,
                    cells: 6,
                    natural,
                    target: 6_000,
                    surplus,
                    sites: 0,
                }]
            );
        }
    }
}

fn jidori_facts(paragraph: &Paragraph) -> Vec<Fact> {
    let style = Style::default();
    let mut trace = Trace::with_categories(Categories::JIDORI);
    let traced = jlreq_core::compose_traced(paragraph, &style, &mut trace);
    assert!(traced.is_ok(), "{traced:?}");
    assert_eq!(traced, jlreq_core::compose(paragraph, &style));
    trace.events().iter().map(Event::fact).cloned().collect()
}

#[test]
fn jidori_trace_keeps_nested_runs_selected_at_different_starts() {
    let text = shaped("日本語", Frame::FullEm, 1_000).expect("three full cells");
    let paragraph = Paragraph::builder(text, jlreq_core::InlineExtent::from_units(16_000))
        .constructs([Construct::jidori(3..6, 8), Construct::jidori(0..6, 4)])
        .alignment(Alignment::Start)
        .build()
        .expect("two selected ranges");
    assert_eq!(
        jidori_facts(&paragraph),
        [
            Fact::Jidori {
                construct: 0,
                cells: 8,
                natural: 1_000,
                target: 8_000,
                surplus: 7_000,
                sites: 0,
            },
            Fact::Jidori {
                construct: 1,
                cells: 4,
                natural: 2_000,
                target: 4_000,
                surplus: 2_000,
                sites: 1,
            },
        ]
    );
}
