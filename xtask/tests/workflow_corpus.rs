// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Required replay of the reviewed, fixed-shape workflow reader corpus.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use xtask::workflow::Workflow;

const CORPUS: &str = "../fuzz/corpus/workflow";
const JOBS_HEADER: &str = "jobs:\n";

#[test]
fn reviewed_workflows_preserve_declarations_and_round_trip_their_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(CORPUS);
    let expectations = [
        ("jobs.yml.in", &["build", "inspect"][..]),
        ("boundaries.yml.in", &["first", "second"][..]),
        ("quoted.yml.in", &["unicode", "inline"][..]),
        ("no-jobs.yml.in", &[][..]),
    ];
    let expected: BTreeSet<&str> = expectations.iter().map(|(name, _)| *name).collect();
    let present: BTreeSet<String> = fs::read_dir(&root)
        .expect("the reviewed corpus directory is readable")
        .map(|entry| {
            entry
                .expect("a corpus entry is readable")
                .file_name()
                .into_string()
                .expect("a reviewed corpus name is UTF-8")
        })
        .collect();
    assert_eq!(
        present.iter().map(String::as_str).collect::<BTreeSet<_>>(),
        expected
    );
    for (name, expected_jobs) in expectations {
        let source = fs::read_to_string(root.join(name)).expect("the reviewed source is readable");
        let workflow = Workflow::parse(&source);
        assert_eq!(
            workflow
                .jobs()
                .iter()
                .map(xtask::workflow::Job::name)
                .collect::<Vec<_>>(),
            expected_jobs,
            "{name}: the independently reviewed declarations changed"
        );
        for job in workflow.jobs() {
            assert_job_projection(job, &source);
        }
    }
}

fn assert_job_projection(job: &xtask::workflow::Job<'_>, source: &str) {
    assert_ne!(job.line(), 0, "a job must have a source line");
    let Some(start) = job.line().checked_sub(1) else {
        return;
    };
    assert_eq!(
        source.lines().nth(start).map(str::trim),
        Some(format!("{}:", job.name()).as_str()),
        "a job must be at its declared source line"
    );
    let mut projected = JOBS_HEADER.to_owned();
    for line in source.lines().skip(start) {
        projected.push_str(line);
        projected.push('\n');
    }
    let round_trip = Workflow::parse(&projected);
    assert!(
        !round_trip.jobs().is_empty(),
        "the projected job must be retained"
    );
    let Some(first) = round_trip.jobs().first() else {
        return;
    };
    assert_eq!(first.name(), job.name());
    assert_eq!(first.condition(), job.condition());
    assert_eq!(first.needs(), job.needs());
    assert_eq!(
        first.scripts().collect::<Vec<_>>(),
        job.scripts().collect::<Vec<_>>()
    );
    assert_eq!(first.steps().len(), job.steps().len());
    for (original, replayed) in job.steps().iter().zip(first.steps()) {
        for key in [
            "name",
            "uses",
            "run",
            "persist-credentials",
            "working-directory",
        ] {
            assert_eq!(original.value(key), replayed.value(key));
            assert_eq!(original.annotated_value(key), replayed.annotated_value(key));
        }
    }
}

#[test]
fn the_corpus_retains_multiline_scripts_annotations_and_dependencies() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(CORPUS);
    let source =
        fs::read_to_string(root.join("jobs.yml.in")).expect("the jobs fixture is readable");
    let workflow = Workflow::parse(&source);
    let build = workflow.jobs().first().expect("the build job is retained");
    assert_eq!(
        build.scripts().collect::<Vec<_>>(),
        ["cargo check --locked\ncargo test --locked"]
    );
    let checkout = build
        .steps()
        .first()
        .expect("the checkout step is retained");
    assert_eq!(
        checkout.annotated_value("uses"),
        Some((
            "actions/checkout@0123456789012345678901234567890123456789",
            Some("reviewed")
        ))
    );
    assert!(checkout.discards_checkout_credentials());
    let inspect = workflow.jobs().get(1).expect("the inspect job is retained");
    assert_eq!(inspect.condition().as_deref(), Some("always()"));
    assert_eq!(inspect.needs(), ["build"]);
    let boundary_source = fs::read_to_string(root.join("boundaries.yml.in"))
        .expect("the boundary fixture is readable");
    let boundary_workflow = Workflow::parse(&boundary_source);
    assert_eq!(
        boundary_workflow
            .jobs()
            .iter()
            .flat_map(xtask::workflow::Job::scripts)
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
}
