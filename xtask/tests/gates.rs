// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The gate table, read from outside the crate the way the command line reads it.
//!
//! The binary does nothing but look a name up in `xtask::GATES` and report what the gate found.
//! So a test that looks the same name up and runs the same function has run the gate the recipe runs, with nothing between them that a test could miss.

use std::collections::BTreeSet;
use std::io;

/// Every gate answers to its own name and to no other, so the table routes each name to one check.
#[test]
fn every_gate_is_found_by_its_own_name_and_only_by_it() {
    let mut names = BTreeSet::new();
    for gate in xtask::GATES {
        assert!(names.insert(gate.name), "`{}` names two gates", gate.name);
        let found = xtask::gate(gate.name).map(|found| found.name);
        assert_eq!(found, Some(gate.name));
    }
    assert!(xtask::gate("no-such-gate").is_none());
    assert!(xtask::gate("").is_none());
}

/// A gate that states nothing, or points nowhere when it fails, is not one a reader can act on.
#[test]
fn every_gate_states_what_it_holds_and_where_to_read_about_it() {
    for gate in xtask::GATES {
        assert!(
            !gate.purpose.trim().is_empty(),
            "`{}` has no purpose",
            gate.name
        );
        assert!(
            !gate.reference.trim().is_empty(),
            "`{}` has no reference",
            gate.name
        );
    }
}

/// The usage message is the table, in the table's order, after the one line saying how to call it.
#[test]
fn the_usage_message_lists_every_gate_in_table_order() {
    let usage = xtask::usage();
    let mut lines = usage.lines();
    assert_eq!(lines.next(), Some("usage: cargo run -p xtask -- <task>"));
    for gate in xtask::GATES {
        let line = lines.next().unwrap_or_default();
        assert_eq!(line.split_whitespace().next(), Some(gate.name), "{usage}");
        assert!(line.ends_with(gate.purpose), "{line}");
    }
    assert_eq!(lines.next(), None, "{usage}");
    assert!(usage.ends_with('\n'));
}

/// The crate graph holds over this tree, `xtask`'s own row and the published table included, when the gate is run through the table.
#[test]
fn the_purity_gate_holds_over_this_tree() -> io::Result<()> {
    let purity = xtask::gate("purity").ok_or_else(|| io::Error::other("no purity gate"))?;
    let violations = (purity.run)(&[])?;
    if !violations.is_empty() {
        return Err(io::Error::other(format!("{violations:#?}")));
    }
    Ok(())
}

#[test]
fn the_text_libraries_declare_compatible_lower_bounds() -> io::Result<()> {
    let violations = xtask::gate("dependency-versions")
        .map(|gate| (gate.run)(&["--requirements".to_owned()]))
        .transpose()?;
    if violations != Some(Vec::new()) {
        return Err(io::Error::other(format!(
            "expected the dependency gate to accept the declared versions, got {violations:?}"
        )));
    }
    Ok(())
}
