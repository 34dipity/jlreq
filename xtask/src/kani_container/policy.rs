// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::Duration;

pub(crate) const JOB_SECONDS: u64 = 180;
pub(crate) const WORK_SECONDS: u64 = 170;
pub(crate) const OPERATION_SECONDS: u64 = 30;
pub(crate) const CLEANUP_OPERATION_SECONDS: u64 = 2;

pub(crate) fn remaining_budget(elapsed: Duration, cleanup: bool) -> Option<Duration> {
    let seconds = if cleanup { JOB_SECONDS } else { WORK_SECONDS };
    Duration::from_secs(seconds)
        .checked_sub(elapsed)
        .filter(|remaining| !remaining.is_zero())
}

pub(crate) fn operation_budget(elapsed: Duration, cleanup: bool) -> Option<Duration> {
    let seconds = if cleanup {
        CLEANUP_OPERATION_SECONDS
    } else {
        OPERATION_SECONDS
    };
    remaining_budget(elapsed, cleanup).map(|remaining| remaining.min(Duration::from_secs(seconds)))
}

#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub(crate) enum Completion<T, E> {
    Passed(T),
    Failed(E),
    BothFailed { primary: E, cleanup: E },
}

pub(crate) fn completion<T, E>(primary: Result<T, E>, cleanup: Result<(), E>) -> Completion<T, E> {
    match (primary, cleanup) {
        (Ok(value), Ok(())) => Completion::Passed(value),
        (Ok(_), Err(error)) | (Err(error), Ok(())) => Completion::Failed(error),
        (Err(primary), Err(cleanup)) => Completion::BothFailed { primary, cleanup },
    }
}

#[cfg(kani)]
mod kani_laws;
