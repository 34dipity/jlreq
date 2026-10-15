// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::Duration;

use super::{Completion, completion, operation_budget, remaining_budget};

const NANOS_PER_SECOND: u32 = 1_000_000_000;
const EXPECTED_JOB_SECONDS: u64 = 180;
const EXPECTED_WORK_SECONDS: u64 = 170;
const EXPECTED_OPERATION_SECONDS: u64 = 30;
const EXPECTED_CLEANUP_SECONDS: u64 = 2;
const EXPECTED_RESERVE_SECONDS: u64 = 10;
const LAST_WORK_SECOND: u64 = EXPECTED_WORK_SECONDS - 1;
const LAST_JOB_SECOND: u64 = EXPECTED_JOB_SECONDS - 1;
const LAST_NORMALIZED_NANOSECOND: u32 = NANOS_PER_SECOND - 1;

fn expected_remaining(elapsed: Duration, cleanup: bool) -> Option<u128> {
    let seconds = if cleanup {
        EXPECTED_JOB_SECONDS
    } else {
        EXPECTED_WORK_SECONDS
    };
    (u128::from(seconds) * u128::from(NANOS_PER_SECOND))
        .checked_sub(elapsed.as_nanos())
        .filter(|remaining| *remaining > 0)
}

fn operation_cap(cleanup: bool) -> u128 {
    let seconds = if cleanup {
        EXPECTED_CLEANUP_SECONDS
    } else {
        EXPECTED_OPERATION_SECONDS
    };
    u128::from(seconds) * u128::from(NANOS_PER_SECOND)
}

#[kani::proof]
fn normalized_durations_keep_exact_deadlines_operation_caps_and_cleanup_reserve() {
    let seconds = kani::any::<u64>();
    let nanos = kani::any::<u32>();
    let cleanup = kani::any::<bool>();
    kani::assume(nanos < NANOS_PER_SECOND);
    let elapsed = Duration::new(seconds, nanos);
    let expected = expected_remaining(elapsed, cleanup);
    let remaining = remaining_budget(elapsed, cleanup);
    let operation = operation_budget(elapsed, cleanup);
    kani::assert(
        remaining.map(|value| value.as_nanos()) == expected,
        "jlreq-law-assertion:remaining-is-exact-and-refuses-zero-or-expired-budgets",
    );
    kani::assert(
        operation.map(|value| value.as_nanos())
            == expected.map(|value| value.min(operation_cap(cleanup))),
        "jlreq-law-assertion:operation-is-the-exact-positive-minimum",
    );
    kani::assert(
        operation
            .is_none_or(|value| !value.is_zero() && value.as_nanos() <= operation_cap(cleanup)),
        "jlreq-law-assertion:admitted-operation-never-exceeds-its-phase-cap",
    );
    let work = remaining_budget(elapsed, false);
    let final_cleanup = remaining_budget(elapsed, true);
    let reserve = Duration::from_secs(EXPECTED_RESERVE_SECONDS);
    kani::assert(
        match (work, final_cleanup) {
            (Some(work_left), Some(cleanup_left)) => {
                work_left.checked_add(reserve) == Some(cleanup_left)
            },
            (None, _) => true,
            (Some(_), None) => false,
        },
        "jlreq-law-assertion:work-always-preserves-the-complete-cleanup-reserve",
    );
    kani::cover!(
        !cleanup && remaining.is_some(),
        "jlreq-law-branch:work-admitted"
    );
    kani::cover!(
        cleanup && remaining.is_some(),
        "jlreq-law-branch:cleanup-admitted"
    );
    kani::cover!(
        seconds == EXPECTED_WORK_SECONDS && nanos == 0,
        "jlreq-law-branch:exact-work-deadline"
    );
    kani::cover!(
        seconds == EXPECTED_JOB_SECONDS && nanos == 0,
        "jlreq-law-branch:exact-total-deadline"
    );
    kani::cover!(
        !cleanup && seconds == LAST_WORK_SECOND && nanos == LAST_NORMALIZED_NANOSECOND,
        "jlreq-law-branch:one-nanosecond-before-work-deadline"
    );
    kani::cover!(
        cleanup && seconds == LAST_JOB_SECOND && nanos == LAST_NORMALIZED_NANOSECOND,
        "jlreq-law-branch:one-nanosecond-before-total-deadline"
    );
    kani::cover!(
        work.is_none() && final_cleanup.is_some(),
        "jlreq-law-branch:cleanup-reserve-only"
    );
    kani::cover!(
        operation.is_some_and(|value| value.subsec_nanos() > 0),
        "jlreq-law-branch:fractional-positive-operation"
    );
    kani::cover!(
        operation.is_some_and(|value| value.as_nanos() == operation_cap(cleanup)),
        "jlreq-law-branch:full-phase-cap"
    );
    kani::cover!(
        seconds == u64::MAX && nanos > 0,
        "jlreq-law-branch:maximum-seconds-with-fraction-refused"
    );
    kani::cover!(true, "jlreq-law-reached");
}

#[kani::proof]
fn completion_keeps_all_four_result_states_and_exact_payloads() {
    let primary_failed = kani::any::<bool>();
    let cleanup_failed = kani::any::<bool>();
    let value = kani::any::<u128>();
    let primary_error = kani::any::<u128>();
    let cleanup_error = kani::any::<u128>();
    let primary = if primary_failed {
        Err(primary_error)
    } else {
        Ok(value)
    };
    let cleanup = if cleanup_failed {
        Err(cleanup_error)
    } else {
        Ok(())
    };
    let actual = completion(primary, cleanup);
    kani::assert(
        matches!(actual, Completion::Passed(found) if found == value)
            == (!primary_failed && !cleanup_failed),
        "jlreq-law-assertion:success-only-when-both-results-pass-with-the-original-value",
    );
    kani::assert(
        !primary_failed || cleanup_failed || actual == Completion::Failed(primary_error),
        "jlreq-law-assertion:primary-only-failure-keeps-the-original-error",
    );
    kani::assert(
        primary_failed || !cleanup_failed || actual == Completion::Failed(cleanup_error),
        "jlreq-law-assertion:cleanup-only-failure-keeps-the-original-error",
    );
    kani::assert(
        !primary_failed
            || !cleanup_failed
            || actual
                == Completion::BothFailed {
                    primary: primary_error,
                    cleanup: cleanup_error,
                },
        "jlreq-law-assertion:combined-failure-keeps-both-errors-in-their-original-roles",
    );
    kani::cover!(
        !primary_failed && !cleanup_failed,
        "jlreq-law-branch:both-results-pass"
    );
    kani::cover!(
        primary_failed && !cleanup_failed,
        "jlreq-law-branch:primary-only-failure"
    );
    kani::cover!(
        !primary_failed && cleanup_failed,
        "jlreq-law-branch:cleanup-only-failure"
    );
    kani::cover!(
        primary_failed && cleanup_failed && primary_error != cleanup_error,
        "jlreq-law-branch:distinct-combined-errors"
    );
    kani::cover!(true, "jlreq-law-reached");
}
