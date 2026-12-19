// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What more than one harness needs.
//!
//! This is a module and not a harness: no `[[bin]]` builds it, and each harness that uses it declares it with `mod support;`.

use core::fmt::Debug;

#[path = "../../../crates/jlreq/tests/behavior_support/bytes.rs"]
mod bytes;

pub(crate) use bytes::byte_text;

/// The value of an answer that must be `Ok`, once it has been asserted to be.
///
/// A harness uses this where it hands a constructor arguments the constructor must accept, or reads back what the library itself wrote, so an `Err` is a defect of the library.
/// It is reported the way every other finding of a harness is, by a failed assertion, which libFuzzer records as a crash together with the input that reached it.
/// The message names the claim and then the refusal, as `Result::expect` would.
///
/// No `Err` ever reaches the `None`, because the assertion has failed first.
/// The `Option` is there because a function that may not use `unwrap`, `expect`, `panic!` or `unreachable!` has no other way to stand in for a value the answer did not carry.
pub(crate) fn assert_ok<T, E: Debug>(answer: Result<T, E>, claim: &str) -> Option<T> {
    assert!(answer.is_ok(), "{claim}: {:?}", answer.as_ref().map(|_| ()));
    let Ok(value) = answer else {
        return None;
    };
    Some(value)
}
