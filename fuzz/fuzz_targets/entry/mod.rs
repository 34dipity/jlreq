// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Bind the target to libFuzzer and keep its debug file outside the checked callback.

#[expect(
    clippy::disallowed_methods,
    reason = "The libfuzzer_sys entry writes a debug file when cargo fuzz requests an input dump."
)]
const _: () = {
    libfuzzer_sys::fuzz_target!(|data: &[u8]| super::exercise(data));
};
