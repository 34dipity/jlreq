// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{
    Affinity, BIDI_LEVEL_PARITY, Fixed26_6, FlowRect, Rect, TextLine, VisualEdge, WritingMode,
};

pub(super) const fn visual_edge(affinity: Affinity, bidi_level: u8) -> VisualEdge {
    match (affinity, bidi_level % BIDI_LEVEL_PARITY) {
        (Affinity::Upstream, 1) | (Affinity::Downstream, 0) => VisualEdge::End,
        _ => VisualEdge::Start,
    }
}

pub(super) const fn caret_for_bounds(bounds: Rect, edge: VisualEdge, mode: WritingMode) -> Rect {
    let flow = FlowRect::from_physical(bounds, mode);
    FlowRect {
        inline_start: match edge {
            VisualEdge::Start => flow.inline_start,
            VisualEdge::End => flow.inline_end(),
        },
        inline_extent: Fixed26_6::ONE,
        ..flow
    }
    .physical(mode)
}

pub(super) fn empty_line_caret(line: &TextLine) -> Rect {
    let bounds = line.bounds();
    match line.writing_mode {
        WritingMode::HorizontalTb => {
            Rect::from_components(line.origin.x, bounds.y, Fixed26_6::ONE, bounds.height)
        },
        WritingMode::VerticalRl => {
            Rect::from_components(bounds.x, line.origin.y, bounds.width, Fixed26_6::ONE)
        },
    }
}
