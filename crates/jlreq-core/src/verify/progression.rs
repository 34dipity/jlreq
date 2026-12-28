// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{BlockOffset, Fault, Report};

/// The writing mode and coordinate convention determine the initial direction.
/// A repeated origin keeps the current direction, and a reversal establishes the direction of the next step.
pub(super) fn check_origins(origins: impl Iterator<Item = BlockOffset>, report: &mut Report) {
    let mut previous: Option<BlockOffset> = None;
    let mut established = 0_i32;
    for (line, origin) in origins.enumerate() {
        let Some(last) = previous.replace(origin) else {
            continue;
        };
        let step = last.extent_to(origin);
        let sign = step.signum();
        if sign == 0_i32 {
            continue;
        }
        if established != 0_i32 && sign != established {
            report.note(Fault::BlockProgressionReverses {
                line,
                established,
                observed: step,
            });
        }
        established = sign;
    }
}
