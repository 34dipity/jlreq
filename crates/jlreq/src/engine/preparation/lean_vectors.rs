// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Draw each B.2 note 14 case with a font that distinguishes the prior character from the mark.

use crate::style::IterationMarkAtLineHead::{Permitted, Prohibited, Replaced};
use crate::{DocumentBuilder, FontLibrary, LayoutOptions, Style};

const VECTORS: &str = include_str!("../../../../../proofs/lean/vectors/iteration_source.tsv");

#[test]
fn repeat_line_heads_changes_only_the_drawn_character() {
    let mut fonts = FontLibrary::new();
    fonts
        .register_font(font_test_data::varc::CJK_6868)
        .expect("ideograph");
    fonts
        .register_font(font_test_data::NOTO_SANS_JP_CFF)
        .expect("Latin A");
    let mut rows = VECTORS.lines();
    assert_eq!(
        rows.next(),
        Some("position\tpolicy\tideograph\tmark\tdraw\tedit")
    );
    assert_eq!(rows.clone().count(), 36);
    for row in rows {
        let [position, answer, ideograph, mark, draw, edit]: [&str; 6] = row
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .expect("six fields");
        let base = if ideograph.parse::<bool>().expect("ideograph") {
            "桨"
        } else {
            "A"
        };
        let second = if mark.parse::<bool>().expect("mark") {
            "々"
        } else {
            "、"
        };
        let source = format!("{base}{second}");
        let mut builder = DocumentBuilder::new(&source);
        match position {
            "inside" => (),
            "note" => {
                builder.warichu(0..source.len()).expect("warichu");
            },
            "line" => {
                builder.mandatory_break(base.len()).expect("line head");
            },
            _ => panic!("unknown position in {row}"),
        }
        let policy = match answer {
            "prohibited" => Prohibited,
            "permitted" => Permitted,
            "replaced" => Replaced,
            _ => panic!("unknown iteration policy in {row}"),
        };
        let options = LayoutOptions::try_new(100.0, 16.0)
            .expect("options")
            .with_style(
                Style::builder()
                    .iteration_mark_at_line_head(policy)
                    .build()
                    .expect("policy"),
            );
        let layout = crate::layout_document(&builder.build().expect("document"), &fonts, options)
            .expect("two clusters");
        let glyphs: Vec<_> = layout.glyphs().collect();
        let [first, last] = glyphs.as_slice() else {
            panic!("unexpected glyph count for {row}");
        };
        assert_ne!(first.glyph_id(), 0_u32, "{row}");
        let expected = if draw == "0" {
            first.glyph_id()
        } else {
            assert_eq!(
                draw.parse::<usize>().expect("draw offset"),
                base.len(),
                "{row}"
            );
            0_u32
        };
        assert_eq!(last.glyph_id(), expected, "{row}");
        assert_eq!(
            last.source_range(),
            edit.parse::<usize>().expect("edit offset")..source.len(),
            "{row}"
        );
    }
}
