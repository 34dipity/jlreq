// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Checks actual failure propagation for empty, singleton and pair term inputs.
//! The writer rejects an arbitrary formatting call without interpreting its payload.
//! Standard formatting bytes and unbounded term traversal are outside this harness.

use super::write_terms;
use crate::specification::SpecificationError;

struct Writer {
    fail_at: usize,
    writes: usize,
}

impl std::fmt::Write for Writer {
    fn write_str(&mut self, _: &str) -> std::fmt::Result {
        self.writes += 1;
        if self.writes == self.fail_at {
            Err(std::fmt::Error)
        } else {
            Ok(())
        }
    }

    fn write_fmt(&mut self, _: std::fmt::Arguments<'_>) -> std::fmt::Result {
        self.write_str("")
    }
}

#[kani::proof]
#[kani::unwind(64)]
fn spacing_terms_keep_first_writer_rejection() {
    const INLINE_CALLS: usize = 1;
    const PAIR_CALLS: usize = 4;
    const PAIR_FIRST_TERM_CALL: usize = 2;
    const PAIR_SECOND_TERM_CALL: usize = 3;
    let fail_at = kani::any::<usize>();
    let shape = kani::any::<u8>();
    let first = (kani::any::<bool>(), kani::any::<i32>());
    let second = (kani::any::<bool>(), kani::any::<i32>());
    let mut output = Writer { fail_at, writes: 0 };
    let result = match shape {
        0 => write_terms(&mut output, &[]),
        1 => write_terms(&mut output, &[first]),
        _ => write_terms(&mut output, &[first, second]),
    };
    let calls = if shape <= 1 { INLINE_CALLS } else { PAIR_CALLS };
    let reject = fail_at != 0 && fail_at <= calls;
    kani::assert(
        result.is_err() == reject,
        "jlreq-law-assertion:spacing-terms-preserve-writer-rejection",
    );
    kani::assert(
        output.writes == if reject { fail_at } else { calls },
        "jlreq-law-assertion:spacing-terms-stop-at-first-rejection",
    );
    let contextual = match &result {
        Ok(_) => true,
        Err(SpecificationError::Formatting {
            context,
            line,
            source,
        }) => *context == "spacing terms" && line.is_none() && *source == std::fmt::Error,
        Err(SpecificationError::InvalidInput(_)) => false,
    };
    kani::assert(
        contextual,
        "jlreq-law-assertion:spacing-terms-report-formatting-context",
    );
    let row = kani::any::<usize>();
    let row_error = SpecificationError::formatting_at("spacing cell", row, std::fmt::Error);
    let row_contextual = match row_error {
        SpecificationError::Formatting {
            context,
            line,
            source,
        } => context == "spacing cell" && line == Some(row) && source == std::fmt::Error,
        SpecificationError::InvalidInput(_) => false,
    };
    kani::assert(
        row_contextual,
        "jlreq-law-assertion:spacing-formatting-keeps-any-source-row",
    );
    kani::cover!(
        row == usize::MAX,
        "jlreq-law-branch:spacing-formatting-largest-row"
    );
    kani::cover!(
        !reject && shape == 0,
        "jlreq-law-branch:spacing-empty-success"
    );
    kani::cover!(
        reject && shape == 0,
        "jlreq-law-branch:spacing-empty-rejection"
    );
    kani::cover!(
        !reject && shape == 1,
        "jlreq-law-branch:spacing-single-success"
    );
    kani::cover!(
        reject && shape == 1,
        "jlreq-law-branch:spacing-single-rejection"
    );
    kani::cover!(
        !reject && shape > 1,
        "jlreq-law-branch:spacing-pair-success"
    );
    kani::cover!(
        reject && shape > 1,
        "jlreq-law-branch:spacing-pair-rejection"
    );
    kani::cover!(
        shape > 1 && fail_at == PAIR_FIRST_TERM_CALL,
        "jlreq-law-branch:spacing-pair-first-term-rejection"
    );
    kani::cover!(
        shape > 1 && fail_at == PAIR_SECOND_TERM_CALL,
        "jlreq-law-branch:spacing-pair-second-term-rejection"
    );
    kani::cover!(
        shape > 1 && fail_at == PAIR_CALLS,
        "jlreq-law-branch:spacing-pair-close-rejection"
    );
    kani::cover!(true, "jlreq-law-reached");
}
