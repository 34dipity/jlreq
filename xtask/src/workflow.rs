// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! GitHub Actions workflow structure.

use std::fs;
use std::io;
use std::path::Path;

const JOB_INDENT: usize = 2;
const JOB_FIELD_INDENT: usize = 4;
const STEP_INDENT: usize = 6;

/// A workflow's jobs.
#[derive(Debug)]
pub struct Workflow<'source> {
    jobs: Vec<Job<'source>>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Section {
    Head,
    Needs,
    Steps,
}

struct Parser<'source> {
    jobs: Vec<Job<'source>>,
    section: Option<Section>,
}

impl<'source> Parser<'source> {
    const fn new() -> Self {
        Self {
            jobs: Vec::new(),
            section: None,
        }
    }

    fn push(&mut self, number: usize, line: &'source str) -> bool {
        let text = line.trim();
        if text.is_empty() || text.starts_with('#') {
            return true;
        }
        let depth = indentation(line);
        if depth == 0 {
            return false;
        }
        if depth == JOB_INDENT {
            self.start_job(number, text);
        } else if self.section.is_some() {
            self.extend_job(depth, text, line);
        }
        true
    }

    fn start_job(&mut self, number: usize, text: &'source str) {
        match text.strip_suffix(':').filter(|name| !name.starts_with('-')) {
            Some(name) => {
                self.jobs.push(Job {
                    name,
                    line: number,
                    head: Vec::new(),
                    needs: Vec::new(),
                    steps: Vec::new(),
                });
                self.section = Some(Section::Head);
            },
            None => self.section = None,
        }
    }

    fn extend_job(&mut self, depth: usize, text: &str, line: &'source str) {
        let Some(job) = self.jobs.last_mut() else {
            return;
        };
        if depth == JOB_FIELD_INDENT {
            self.section = Some(match text {
                "steps:" => Section::Steps,
                "needs:" => Section::Needs,
                _ => Section::Head,
            });
            job.head.push(line);
        } else if self.section == Some(Section::Steps)
            && depth == STEP_INDENT
            && line.trim_start().starts_with("- ")
        {
            job.steps.push(Step { lines: vec![line] });
        } else if let Some(step) = job
            .steps
            .last_mut()
            .filter(|_| self.section == Some(Section::Steps))
        {
            step.lines.push(line);
        } else if self.section == Some(Section::Needs) {
            if let Some(need) = line.trim().strip_prefix("- ") {
                job.needs.push(need.trim());
            }
        } else {
            job.head.push(line);
        }
    }
}

impl<'source> Workflow<'source> {
    /// Parse the repository's fixed workflow shape.
    #[must_use]
    pub fn parse(source: &'source str) -> Self {
        let mut lines = (1_usize..).zip(source.lines());
        if !lines.any(|(_, line)| indentation(line) == 0 && line.trim() == "jobs:") {
            return Self { jobs: Vec::new() };
        }
        let mut parser = Parser::new();
        for (number, line) in lines {
            if !parser.push(number, line) {
                break;
            }
        }
        Self { jobs: parser.jobs }
    }

    /// The jobs in source order.
    #[must_use]
    pub fn jobs(&self) -> &[Job<'source>] {
        &self.jobs
    }
}

/// One workflow job.
#[derive(Debug)]
pub struct Job<'source> {
    name: &'source str,
    line: usize,
    head: Vec<&'source str>,
    needs: Vec<&'source str>,
    steps: Vec<Step<'source>>,
}

impl<'source> Job<'source> {
    /// The job key.
    #[must_use]
    pub const fn name(&self) -> &'source str {
        self.name
    }

    /// The job key's one-based line number.
    #[must_use]
    pub const fn line(&self) -> usize {
        self.line
    }

    /// The jobs named by `needs`.
    #[must_use]
    pub fn needs(&self) -> &[&'source str] {
        &self.needs
    }

    /// The job-level condition.
    #[must_use]
    pub fn condition(&self) -> Option<String> {
        self.field("if").map(str::to_owned)
    }

    /// Read a direct job field without matching nested matrix or step values.
    pub(crate) fn field(&self, key: &str) -> Option<&'source str> {
        self.head
            .iter()
            .filter(|line| indentation(line) == JOB_FIELD_INDENT)
            .filter_map(|line| line.trim().split_once(':'))
            .find_map(|(name, value)| (name == key).then(|| value.trim()))
    }

    /// The job's steps.
    #[must_use]
    pub fn steps(&self) -> &[Step<'source>] {
        &self.steps
    }

    /// Steps using an action whose reference starts with `action`.
    pub fn using<'job>(
        &'job self,
        action: &'job str,
    ) -> impl Iterator<Item = &'job Step<'source>> + 'job {
        self.steps.iter().filter(move |step| {
            step.value("uses")
                .is_some_and(|uses| uses.starts_with(action))
        })
    }

    /// Step scripts in source order.
    pub fn scripts(&self) -> impl Iterator<Item = String> + '_ {
        self.steps.iter().filter_map(|step| step.value("run"))
    }
}

/// One workflow step.
#[derive(Debug)]
pub struct Step<'source> {
    lines: Vec<&'source str>,
}

impl Step<'_> {
    /// A scalar or block input.
    #[must_use]
    pub fn value(&self, key: &str) -> Option<String> {
        value(&self.lines, key)
    }

    /// A scalar input and its trailing comment.
    #[must_use]
    pub fn annotated_value<'step>(
        &'step self,
        key: &str,
    ) -> Option<(&'step str, Option<&'step str>)> {
        let label = format!("{key}:");
        let raw = self.lines.iter().find_map(|line| {
            let text = keyed(line).1;
            let rest = text.strip_prefix(&label)?;
            (rest.starts_with(' ')).then(|| rest.trim())
        })?;
        let (bare, comment) = raw
            .split_once(" #")
            .map_or((raw, None), |(bare, comment)| (bare, Some(comment.trim())));
        let unquoted = bare
            .trim()
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap_or_else(|| bare.trim());
        Some((unquoted, comment))
    }

    /// Whether checkout credentials are unavailable to later steps.
    #[must_use]
    pub fn discards_checkout_credentials(&self) -> bool {
        self.value("persist-credentials").as_deref() == Some("false")
    }
}

/// A line's key column and text.
#[must_use]
pub fn keyed(line: &str) -> (usize, &str) {
    let text = line.trim_start_matches(' ');
    match text.strip_prefix("- ") {
        Some(rest) => (line.strip_suffix(rest).map_or(0, str::len), rest),
        None => (indentation(line), text),
    }
}

/// Read every `.yml` workflow in name order.
///
/// # Errors
///
/// Returns the filesystem error.
pub fn sources(root: &Path) -> io::Result<Vec<(String, String)>> {
    let directory = root.join(".github").join("workflows");
    let entries = fs::read_dir(&directory)?.map(|entry| entry.map(|entry| entry.path()));
    sources_from(entries)
}

fn sources_from(
    entries: impl IntoIterator<Item = io::Result<std::path::PathBuf>>,
) -> io::Result<Vec<(String, String)>> {
    let mut found = Vec::new();
    for path in entries {
        let path = path?;
        if path.extension().is_none_or(|extension| extension != "yml") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, path.display().to_string()))?
            .to_owned();
        found.push((name, fs::read_to_string(&path)?));
    }
    found.sort();
    Ok(found)
}

fn indentation(line: &str) -> usize {
    line.bytes().take_while(|byte| *byte == b' ').count()
}

fn value(lines: &[&str], key: &str) -> Option<String> {
    let label = format!("{key}:");
    let (at, depth, inline) = lines.iter().enumerate().find_map(|(at, line)| {
        let (depth, text) = keyed(line);
        let rest = text.strip_prefix(&label)?;
        rest.starts_with(' ').then(|| (at, depth, rest.trim()))
    })?;
    if !matches!(inline, "|" | "|-" | ">" | ">-") {
        let bare = inline
            .split_once(" #")
            .map_or(inline, |(bare, _)| bare)
            .trim();
        return Some(
            bare.strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
                .unwrap_or(bare)
                .to_owned(),
        );
    }
    let block: Vec<&str> = lines
        .iter()
        .skip(at)
        .skip(1)
        .take_while(|line| indentation(line) > depth)
        .map(|line| line.trim())
        .collect();
    Some(block.join("\n").trim().to_owned())
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::PathBuf;

    use super::{Step, Workflow, sources, sources_from};
    use crate::write::{self, Scratch};

    #[test]
    fn parsing_keeps_job_step_and_block_boundaries() {
        let source = "name: CI\non:\n  pull_request:\n    types:\n      - opened\njobs:\n  first:\n    strategy:\n      matrix:\n        os:\n          - linux\n    if: always()\n    needs:\n      - before\n    steps:\n      - uses: action/one@commit # v1\n        with:\n          input: \"value\" # release\n      - run: |-\n          first\n          second\n        shell: bash\n  - ignored\n    steps:\n      - run: leaked\n  second:\n    steps:\n      - run: last\ndefaults:\n  run:\n    shell: bash\n";
        let workflow = Workflow::parse(source);
        assert_eq!(workflow.jobs().len(), 2);
        assert_eq!(workflow.jobs()[0].name(), "first");
        assert_eq!(workflow.jobs()[0].line(), 7);
        assert_eq!(workflow.jobs()[0].condition().as_deref(), Some("always()"));
        assert_eq!(workflow.jobs()[0].needs(), ["before"]);
        assert_eq!(
            workflow.jobs()[0].steps()[0].annotated_value("uses"),
            Some(("action/one@commit", Some("v1")))
        );
        assert_eq!(
            workflow.jobs()[0].steps()[0].value("input").as_deref(),
            Some("value")
        );
        assert_eq!(
            workflow.jobs()[0].scripts().collect::<Vec<_>>(),
            ["first\nsecond"]
        );
        assert_eq!(workflow.jobs()[1].scripts().collect::<Vec<_>>(), ["last"]);
        assert!(
            Workflow::parse("name: no jobs\non:\n  push:\n")
                .jobs()
                .is_empty()
        );
    }

    #[test]
    fn checkout_credentials_belong_to_their_step() {
        let source = "jobs:\n  inspect:\n    steps:\n      - uses: actions/checkout@first\n        with:\n          persist-credentials: false\n      - uses: actions/checkout@second\n      - run: true\n        with:\n          persist-credentials: false\n      - uses: actions/checkout@third\n        with:\n          persist-credentials: true\n";
        let workflow = Workflow::parse(source);
        let decisions: Vec<bool> = workflow.jobs()[0]
            .using("actions/checkout@")
            .map(Step::discards_checkout_credentials)
            .collect();
        assert_eq!(decisions, [true, false, false]);
    }

    #[test]
    fn sources_are_sorted_filtered_and_fallible() {
        let scratch = Scratch::empty("workflow-sources").expect("scratch directory");
        let directory = scratch.path().join(".github").join("workflows");
        write::directory(&directory).expect("workflow directory");
        write::file(&directory.join("b.yml"), b"b").expect("b workflow");
        write::file(&directory.join("a.yml"), b"a").expect("a workflow");
        write::file(&directory.join("ignored.yaml"), b"ignored").expect("ignored file");
        assert_eq!(
            sources(scratch.path()).expect("workflow sources"),
            [
                ("a.yml".to_owned(), "a".to_owned()),
                ("b.yml".to_owned(), "b".to_owned())
            ]
        );
        assert_eq!(
            sources_from([
                Ok(directory.join("ignored.yaml")),
                Ok(directory.join("a.yml"))
            ])
            .expect("filtered sources"),
            [("a.yml".to_owned(), "a".to_owned())]
        );

        let file = scratch.path().join("not-a-root");
        write::file(&file, b"").expect("plain file");
        sources(&file).expect_err("a file is not a repository root");

        let denied = sources_from([Err::<PathBuf, _>(io::Error::from(
            io::ErrorKind::PermissionDenied,
        ))])
        .expect_err("entry error");
        assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);

        let missing = directory.join("missing.yml");
        let missing_error = sources_from([Ok(missing)]).expect_err("missing workflow");
        assert_eq!(missing_error.kind(), io::ErrorKind::NotFound);

        #[cfg(unix)]
        {
            use std::ffi::OsString;
            use std::os::unix::ffi::OsStringExt as _;

            let invalid = directory.join(OsString::from_vec(vec![0xff, b'.', b'y', b'm', b'l']));
            let error = sources_from([Ok(invalid)]).expect_err("non-UTF-8 name");
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }
    }
}
