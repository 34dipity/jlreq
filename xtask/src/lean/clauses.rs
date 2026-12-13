// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keep the premises of the line composition proofs attached to the dated Note.
//! A changed passage requires interpretation before the proof can count for it.

pub(crate) const LINE_START: [u8; 10] = [2, 3, 4, 5, 6, 7, 9, 10, 11, 29];
pub(crate) const LINE_END: [u8; 2] = [1, 28];
