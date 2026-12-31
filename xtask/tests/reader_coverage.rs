// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the reader tests that contribute to the coverage report.

#[test]
fn the_reader_gate_refuses_an_invalid_partition_before_building() {
    assert!(xtask::gate("reader-coverage").is_some());
    let gate = xtask::gate("reader-coverage").expect("the reader coverage gate");
    for args in [
        vec![],
        vec!["run", "1"],
        vec!["run", "bad", "4"],
        vec!["run", "1", "0"],
        vec!["run", "0", "4"],
        vec!["run", "5", "4"],
        vec!["run", "1", "4", "extra"],
    ] {
        let values = args.into_iter().map(str::to_owned).collect::<Vec<_>>();
        let error = (gate.run)(&values).expect_err("invalid partition");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    }
}
