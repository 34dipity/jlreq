// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Alignment, Construct, Fact, Frame, Paragraph, jidori_facts, shaped};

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
