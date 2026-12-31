// SPDX-FileCopyrightText: 2026 jlreq contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the catalog that each full mutation run writes.

#[test]
fn a_full_run_needs_candidates_for_the_selected_package() {
    let scratch = xtask::write::Scratch::empty("mutation-catalog").expect("scratch directory");
    let path = scratch.path().join("catalog-v1.json");
    let arguments = ["jlreq".to_owned(), path.display().to_string()];
    let check = |catalog: &str| {
        xtask::write::file(&path, catalog.as_bytes()).expect("write catalog");
        xtask::gate("mutation-catalog")
            .map(|gate| (gate.run)(&arguments))
            .transpose()
    };
    let valid = r#"{
        "document_type": "rust-mutants/catalog", "schema_version": 1,
        "selection": {"packages": ["jlreq"]},
        "mutants": [{"package": "jlreq"}]
    }"#;
    assert_eq!(
        check(valid).expect("valid catalog"),
        Some(Vec::<String>::new())
    );
    for (original, changed, reason) in [
        ("/catalog", "/report", "format"),
        ("version\": 1", "version\": 2", "format"),
        ("[\"jlreq\"]", "[\"jlreq-core\"]", "selection"),
        ("[\"jlreq\"]", "[\"jlreq\", \"jlreq-core\"]", "selection"),
        ("[{\"package\": \"jlreq\"}]", "[]", "no candidates"),
        ("\"mutants\"", "\"missing\"", "no candidates"),
        ("[{", "[{\"package\":\"jlreq-core\"},{", "candidate package"),
        ("\"jlreq\"}]", "\"jlreq\"},{}]", "candidate package"),
        ("[{\"package\": \"jlreq\"}]", "null", "no candidates"),
    ] {
        let problems = check(&valid.replace(original, changed))
            .expect("read catalog")
            .expect("the mutation catalog gate");
        assert!(
            matches!(problems.as_slice(), [message]
            if message.contains(reason) && message.contains("catalog-v1.json")),
            "{problems:?}"
        );
    }
    let error = check("{").expect_err("broken JSON");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    assert!(error.to_string().contains("catalog-v1.json"));
}
