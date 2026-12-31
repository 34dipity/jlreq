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

#[test]
fn the_reader_gate_describes_how_to_combine_the_profiles() {
    let gate = xtask::gate("reader-coverage").expect("reader coverage");
    for total in ["0", "nothing"] {
        let error = (gate.run)(&["merge".to_owned(), total.to_owned()])
            .expect_err("invalid number of profiles");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("reader-coverage merge TOTAL"));
    }
}

#[test]
fn the_reader_gate_identifies_the_invalid_number() {
    let gate = xtask::gate("reader-coverage").expect("reader coverage");
    for arguments in [
        vec!["run", "bad", "3"],
        vec!["run", "1", "bad"],
        vec!["merge", "bad"],
    ] {
        let args = arguments.into_iter().map(str::to_owned).collect::<Vec<_>>();
        let error = (gate.run)(&args).expect_err("invalid number");
        let cause = "bad"
            .parse::<usize>()
            .expect_err("invalid integer")
            .to_string();
        assert!(error.to_string().contains(&cause));
        assert!(error.to_string().contains("bad"));
    }
}
