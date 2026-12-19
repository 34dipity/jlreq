// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The reusable [`LayoutEngine`], with each phase of a call in a module of its own.
//!
//! `layout` is the engine itself: it drives a call from a document to its lines, shapes through the caches it keeps between calls, and lowers each construct with its annotation text.
//! `preparation` holds what a call carries on its way to the core: its state and limits, the styles it resolves, and the clusters it prepares.
//! `shaping` turns one shaped run into clusters and says what each of them is.
//! `lowering` restates a paragraph in the core's terms: where it begins and ends, where it may break, its tab stops, and its ruby runs.
//! `result` maps the core's lines back to the physical lines and glyphs a caller receives.

mod bidi;
mod layout;
mod lowering;
mod preparation;
mod result;
mod shaping;

pub use layout::{LayoutContext, LayoutEngine};
pub(crate) use lowering::document_bytes;

/// The fonts, glyph and cluster the phases' own tests build on.
#[cfg(test)]
mod fixtures {
    use std::ops::Range;
    use std::sync::Arc;

    use super::preparation::{PreparedCluster, RawGlyph};
    use crate::{FontId, FontLibrary, FontStyle};

    pub(super) fn fixture_fonts() -> (FontLibrary, FontId, FontId) {
        let mut fonts = FontLibrary::new();
        let first = fonts
            .register_face(
                Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
                crate::FontFaceOptions::new("Primary", FontStyle::NORMAL).with_index(0),
            )
            .unwrap();
        let second = fonts
            .register_face(
                Arc::<[u8]>::from(font_test_data::TINOS_SUBSET),
                crate::FontFaceOptions::new("Secondary", FontStyle::NORMAL).with_index(0),
            )
            .unwrap();
        (fonts, first, second)
    }

    pub(super) fn raw(font_id: &FontId) -> RawGlyph {
        RawGlyph {
            font_id: font_id.clone(),
            glyph_id: 37,
            cluster: 0,
            x_advance: -256,
            y_advance: -384,
            x_offset: 64,
            y_offset: -128,
        }
    }

    pub(super) fn cluster(range: Range<usize>, font_id: &FontId) -> PreparedCluster {
        PreparedCluster {
            range,
            advance: jlreq_core::InlineExtent::from_units(256),
            size: jlreq_core::BlockExtent::from_units(192),
            inline_size: jlreq_core::InlineExtent::from_units(192),
            frame: jlreq_core::Frame::Proportional,
            role: None,
            variations: Arc::from([]),
            glyphs: vec![raw(font_id)],
        }
    }
}
