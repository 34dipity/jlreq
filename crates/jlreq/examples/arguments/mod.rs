// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Command line input shared by the examples.

#[expect(
    clippy::disallowed_methods,
    reason = "Each example reads its arguments once in main and skips the executable name."
)]
pub(super) fn read() -> impl Iterator<Item = String> {
    std::env::args().skip(1)
}
