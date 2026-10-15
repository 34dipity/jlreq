// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Exercise the pinned runner's actual inherited-handle verdict and profile inheritance.

mod nextest_leaks_support;

use nextest_leaks_support as support;

use std::io;

use support::{Fixture, Session};

#[test]
fn inherited_output_must_fail_in_both_required_profiles() -> io::Result<()> {
    let session = Session::new("required-profiles")?;
    for profile in ["default", "ci"] {
        let clean = session.run(profile, Fixture::Clean, session.configuration())?;
        clean.require_pass()?;
        clean.reject_multiple_fixture_count()?;
        let leaked = session.run(profile, Fixture::Leak, session.configuration())?;
        leaked.require_leak_failure()?;
    }
    Ok(())
}

#[test]
fn passing_leak_configuration_is_detected_and_restored() -> io::Result<()> {
    let session = Session::new("passing-control")?;
    let permissive = session.permissive_configuration()?;
    for profile in ["default", "ci"] {
        let defective = session.run(profile, Fixture::Leak, &permissive)?;
        defective.require_passing_leak()?;
        match defective.require_leak_failure() {
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {},
            Err(error) => return Err(error),
            Ok(()) => {
                return Err(support::invalid(
                    "passing leak escaped the native verdict check",
                ));
            },
        }
        session
            .run(profile, Fixture::Leak, session.configuration())?
            .require_leak_failure()?;
    }
    session.require_unchanged_configuration()
}

#[test]
#[ignore = "selected only by the native Nextest leak supervisor"]
fn fixture_clean_output() -> io::Result<()> {
    support::produce(Fixture::Clean)
}

#[test]
#[ignore = "selected only by the native Nextest leak supervisor"]
fn fixture_retained_stderr() -> io::Result<()> {
    support::produce(Fixture::Leak)
}

#[test]
#[ignore = "lease-controlled subprocess selected only by the native fixture"]
fn fixture_pipe_holder() -> io::Result<()> {
    support::hold_stderr()
}
