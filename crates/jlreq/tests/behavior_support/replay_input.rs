// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Replay input and the predicate that a smaller bundle must satisfy.

use jlreq::{LayoutError, replay};

pub(crate) fn read(data: &[u8]) -> Result<replay::Bundle, LayoutError> {
    replay::read(&super::byte_text(data))
}

pub(crate) fn wanted(bundle: &replay::Bundle) -> bool {
    !bundle.document().text().is_empty()
}

pub(crate) fn shrink(bundle: &replay::Bundle) -> replay::Shrunk {
    replay::shrink_within(bundle, 64, wanted)
}
