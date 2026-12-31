// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Match each answer stream to the generated request IDs before comparing layouts.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufRead as _, BufReader, BufWriter, Seek as _, SeekFrom, Write as _};
use std::path::Path;

use super::{Json, PROTOCOL, SPECIFICATION, difference};
use crate::{Gate, write};

mod engines;
mod groups;
mod report;
mod revision;
pub(crate) mod selected;

use engines::parse as engines;
use groups::{capture, kinds};
use report::render;
use revision::revision;

pub(crate) const ALL: Gate = Gate {
    name: "census-all",
    purpose: "all engine pairs agree on every census request and match the published counts",
    reference: "docs/design/conformance.md",
    run: run_all,
};

pub(crate) const GATE: Gate = Gate {
    name: "census",
    purpose: "both engines returned the same answer exactly once per request ID",
    reference: "docs/design/conformance.md",
    run,
};

pub(crate) const IDS: Gate = Gate {
    name: "census-ids",
    purpose: "the engine returned exactly one answer for each request ID",
    reference: "docs/design/conformance.md",
    run: validate_ids,
};

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn next_line(reader: &mut BufReader<File>, byte: &mut u64) -> io::Result<Option<(String, bool)>> {
    let mut line = String::new();
    let read = reader.read_line(&mut line)?;
    if read == 0 {
        return Ok(None);
    }
    *byte = byte
        .checked_add(u64::try_from(read).map_err(io::Error::other)?)
        .ok_or_else(|| invalid("byte position overflow".to_owned()))?;
    let terminated = line.ends_with('\n');
    if terminated {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    Ok(Some((line, terminated)))
}

fn records(
    path: &str,
    key: &str,
    mut accept: impl FnMut(&str, String, &Json, u64) -> io::Result<()>,
) -> io::Result<(BTreeSet<String>, BufReader<File>)> {
    let mut ids = BTreeSet::new();
    let input = File::open(path)
        .map_err(|error| io::Error::new(error.kind(), format!("{path}: {error}")))?;
    let mut reader = BufReader::new(input);
    let mut number = 0_usize;
    let mut position = 0;
    loop {
        let start = position;
        let Some((line, terminated)) = next_line(&mut reader, &mut position)? else {
            break;
        };
        number = number
            .checked_add(1)
            .ok_or_else(|| invalid(format!("{path}: line number overflow")))?;
        let at = format!("{path}:{number}");
        if !terminated && key == "response" {
            return Err(invalid(format!("{at}: missing line feed after response")));
        }
        let value = Json::parse(&line)
            .map_err(|error| invalid(format!("{at}: invalid JSON: {}", error.message())))?;
        let id = value
            .get("id")
            .and_then(Json::as_text)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| invalid(format!("{at}: absent or empty {key} ID")))?;
        if value.get("protocol").and_then(Json::as_text) != Some(PROTOCOL)
            || value.get("spec").and_then(Json::as_text) != Some(SPECIFICATION)
            || value.get(key).and_then(Json::as_object).is_none()
            || value.as_object().is_none_or(|fields| fields.len() != 4)
        {
            return Err(invalid(format!("{at}: invalid {key} envelope for {id}")));
        }
        if !ids.insert(id.to_owned()) {
            return Err(invalid(format!("{at}: duplicate {key} ID {id}")));
        }
        accept(id, line, &value, start)?;
    }
    Ok((ids, reader))
}

fn answers(
    path: &str,
    requests: &BTreeSet<String>,
    mut accept: impl FnMut(&str, String, &Json, u64) -> io::Result<()>,
) -> io::Result<BufReader<File>> {
    let (seen, reader) = records(path, "response", |id, line, value, start| {
        if !requests.contains(id) {
            return Err(invalid(format!("{path}: unexpected response ID {id}")));
        }
        accept(id, line, value, start)
    })?;
    if let Some(id) = requests.difference(&seen).next() {
        return Err(invalid(format!("{path}: missing response ID {id}")));
    }
    Ok(reader)
}

fn request_ids(path: &str) -> io::Result<BTreeSet<String>> {
    let (requests, _) = records(path, "request", |_, _, _, _| Ok(()))?;
    if requests.is_empty() {
        return Err(invalid("empty request stream".to_owned()));
    }
    Ok(requests)
}

fn validate_ids(arguments: &[String]) -> io::Result<Vec<String>> {
    let [requests, stream] = arguments else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: census-ids REQUESTS RESPONSES",
        ));
    };
    let requests = request_ids(requests)?;
    answers(stream, &requests, |_, _, _, _| Ok(()))?;
    println!("{stream}: {} request IDs", requests.len());
    Ok(Vec::new())
}

/// Keep the open file and index the original byte positions, including both bytes of each CRLF.
fn response_offsets(
    path: &str,
    requests: &BTreeSet<String>,
) -> io::Result<(BTreeMap<String, u64>, BufReader<File>)> {
    let mut offsets = BTreeMap::new();
    let mut reader = answers(path, requests, |id, _, _, start| {
        offsets.insert(id.to_owned(), start);
        Ok(())
    })?;
    reader.rewind()?;
    Ok((offsets, reader))
}

fn compare(
    requests: &BTreeSet<String>,
    left: &str,
    right: &str,
    report: &Path,
) -> io::Result<usize> {
    let (mut offsets, mut reference) = response_offsets(left, requests)?;
    let mut position = 0;
    let mut output = BufWriter::new(write::new_file(report)?);
    let mut mismatches = 0_usize;
    answers(right, requests, |id, line, value, _| {
        let start = offsets
            .remove(id)
            .ok_or_else(|| invalid(format!("{left}: missing response ID {id}")))?;
        if position != start {
            position = reference.seek(SeekFrom::Start(start))?;
        }
        let Some((expected, true)) = next_line(&mut reference, &mut position)? else {
            return Err(invalid(format!("{left}: incomplete response for {id}")));
        };
        let parsed = Json::parse(&expected).map_err(|error| invalid(error.message()))?;
        if parsed.get("id").and_then(Json::as_text) != Some(id) {
            return Err(invalid(format!("{left}: ID changed at byte {start}")));
        }
        if let Some(field) = difference(&parsed, value, &[], "$") {
            writeln!(output, "{id} {field}\n< {expected}\n> {line}")?;
            mismatches = mismatches
                .checked_add(1)
                .ok_or_else(|| invalid("mismatch count overflow".to_owned()))?;
        }
        Ok(())
    })?;
    output.flush()?;
    Ok(mismatches)
}

fn pairs<'a>(mut columns: &[engines::Engine<'a>]) -> Vec<(&'a str, &'a str)> {
    let mut pairs = Vec::new();
    while let Some((first, remaining)) = columns.split_first() {
        pairs.extend(remaining.iter().map(|second| (first.0, second.0)));
        columns = remaining;
    }
    pairs
}

fn census_path(root: &Path, kind: &str, suffix: &str) -> io::Result<String> {
    root.join(format!("{kind}.{suffix}"))
        .into_os_string()
        .into_string()
        .map_err(|path| {
            invalid(format!(
                "{}: invalid UTF-8 in census path",
                Path::new(&path).display()
            ))
        })
}

fn measure(
    root: &str,
    kind: &str,
    columns: &[engines::Engine<'_>],
) -> io::Result<(usize, Vec<usize>)> {
    let path = |suffix: &str| census_path(Path::new(root), kind, suffix);
    let source = path("requests.ndjson")?;
    let requests = request_ids(&source)?;
    let mut counts = Vec::new();
    for (first, second) in pairs(columns) {
        let left = first.to_ascii_lowercase();
        let right = second.to_ascii_lowercase();
        let report = path(&format!("{left}-{right}.diff"))?;
        let left_file = path(&format!("{left}.raw"))?;
        let right_file = path(&format!("{right}.raw"))?;
        let count = write::comparison(
            Path::new(&report),
            [&source, &left_file, &right_file],
            |pending| compare(&requests, &left_file, &right_file, pending),
        )?;
        if count > 0 {
            eprintln!(
                "census {kind} differs between {first} and {second} for {} in {report}",
                report::requests(count)
            );
        }
        counts.push(count);
    }
    Ok((requests.len(), counts))
}

const OUTPUT: &str = "target/census";

fn collect(
    probe: &str,
    columns: &[engines::Engine<'_>],
    reservation: &write::Reservation,
) -> io::Result<(String, Vec<String>)> {
    reservation.check()?;
    let registry = Path::new(OUTPUT).join("kinds");
    capture(probe, &["kinds"], None, &registry)?;
    let names = std::fs::read_to_string(registry)?;
    let mut rows = Vec::new();
    for kind in kinds(&names)? {
        reservation.check()?;
        let requests = Path::new(OUTPUT).join(format!("{kind}.requests.ndjson"));
        capture(probe, &["generate", kind], None, &requests)?;
        for &(label, executable) in columns {
            reservation.check()?;
            let name = label.to_ascii_lowercase();
            let raw = Path::new(OUTPUT).join(format!("{kind}.{name}.raw"));
            capture(executable, &[], Some(&requests), &raw)?;
        }
        reservation.check()?;
        let (cases, counts) = measure(OUTPUT, kind, columns)?;
        println!("census {kind}: {}", report::requests(cases));
        rows.push((kind, cases, counts));
    }
    render(columns, &rows)
}

const RUN_REPORT: &str = "conformance-run.md";
const SUMMARY: &str = "conformance-summary.md";

fn record_run(
    output: &Path,
    published: &str,
    heading: &str,
    measure: impl FnOnce() -> io::Result<(String, Vec<String>)>,
) -> io::Result<Vec<String>> {
    let (summary, mut findings) = measure()?;
    let notes = findings.join("\n");
    let measured = format!("{heading}\n\n{notes}\n\n{summary}");
    write::file(&output.join(RUN_REPORT), measured.as_bytes())?;
    println!("{measured}");
    if findings.is_empty() {
        let generated = output.join(SUMMARY);
        let expected = std::fs::read(published);
        write::file(&generated, summary.as_bytes())?;
        if expected? != summary.as_bytes() {
            let refresh = write::exclusive_directory(&output.join("refresh"), || Ok(()))?;
            let candidate = refresh.join(SUMMARY);
            write::file(&refresh.join(RUN_REPORT), measured.as_bytes())?;
            write::file(&candidate, summary.as_bytes())?;
            findings.push(format!(
                "{published} is stale, compare it with {}",
                candidate.display()
            ));
        }
    }
    Ok(findings)
}

fn check_source(source: &str) -> io::Result<()> {
    if revision(Path::new("."))? == source {
        return Ok(());
    }
    Err(invalid(format!(
        "the source changed during the census of {source}"
    )))
}

fn build(source: &str) -> io::Result<Vec<String>> {
    let status = crate::command(std::ffi::OsStr::new("just"), &[])
        .arg("_build-census")
        .status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "just _build-census failed with {status}"
        )));
    }
    check_source(source)?;
    engines::selection(&format!("{OUTPUT}/engines.txt"))
}

fn reserve(output: &Path) -> io::Result<write::Reservation> {
    let reservation = write::Reservation::acquire(output.join("running"))?;
    let recovery = output.join("recovering");
    if recovery.try_exists()? {
        return Err(io::Error::other(format!(
            "census recovery in progress at {}",
            recovery.display()
        )));
    }
    Ok(reservation)
}

fn run_all(arguments: &[String]) -> io::Result<Vec<String>> {
    let [probe, published, arguments @ ..] = arguments else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: census-all PROBE SUMMARY (--build | --engines FILE | LABEL=EXECUTABLE LABEL=EXECUTABLE ...)",
        ));
    };
    let output = Path::new(OUTPUT);
    let reservation = reserve(output)?;
    write::file(&output.join(RUN_REPORT), b"Census incomplete.\n")?;
    write::file(&output.join(SUMMARY), b"")?;
    let source = revision(Path::new("."))?;
    let mut heading = format!("Source revision `{source}`.");
    let selection = match arguments {
        [flag] if flag == "--build" => build(&source)?,
        supplied => {
            heading.push_str("\nThe revision identifies the checkout that ran the comparison.\nThe probe and the engines came from a separate build.");
            match supplied {
                [flag, file] if flag == "--engines" => engines::selection(file)?,
                _ => supplied.to_vec(),
            }
        },
    };
    record_run(output, published, &heading, || {
        let columns = engines(&selection)?;
        let measured = collect(probe, &columns, &reservation)?;
        check_source(&source)?;
        reservation.check()?;
        Ok(measured)
    })
}

fn run(arguments: &[String]) -> io::Result<Vec<String>> {
    let [requests, left, right, report] = arguments else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: census REQUESTS LEFT RIGHT DIFF",
        ));
    };
    let ids = request_ids(requests)?;
    let mismatches = write::comparison(Path::new(report), [requests, left, right], |pending| {
        compare(&ids, left, right, pending)
    })?;
    let count = ids.len();
    let suffix = if mismatches == 1 { "" } else { "s" };
    let summary = format!(
        "{}, {mismatches} differing response{suffix} in {report}",
        report::requests(count)
    );
    if mismatches == 0 {
        println!("{summary}");
        Ok(Vec::new())
    } else {
        Ok(vec![summary])
    }
}

#[cfg(test)]
mod tests {
    use super::{BTreeSet, PROTOCOL, SPECIFICATION, compare, io, write};

    #[test]
    fn single_comparisons_reject_unknown_engines_before_starting_a_probe() {
        let gate = crate::gate("census-engine");
        assert_eq!(gate.map(|g| g.name), Some("census-engine"));
        let run = gate.expect("census comparison").run;
        let args = ["unknown-engine", "simple", "unavailable-probe"].map(str::to_owned);
        let error = run(&args).expect_err("engine without a manifest");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("unknown-engine"));
    }

    fn answer(id: &str, advances: [u32; 2]) -> String {
        format!(
            "{{\"id\":\"{id}\",\"protocol\":\"{PROTOCOL}\",\"spec\":\"{SPECIFICATION}\",\"response\":{{\"advances\":{advances:?}}}}}\n"
        )
    }

    #[test]
    fn index_answers_by_byte_position_across_crlf_and_utf8() {
        let first = answer("日", [1, 5]).replace('\n', "\r\n");
        let second = answer("月", [2, 4]);
        let left = format!("{first}{second}");
        let right = format!("{second}{}", answer("日", [2, 5]));
        let work = write::Scratch::new("positions", &[("left", &left), ("right", &right)])
            .expect("responses");
        let path = |name: &str| work.path().join(name).display().to_string();
        let requests = BTreeSet::from(["日".to_owned(), "月".to_owned()]);
        let (offsets, _) = super::response_offsets(&path("left"), &requests).expect("index");
        assert_eq!(offsets.get("日"), Some(&0));
        let next = u64::try_from(first.len()).expect("byte position");
        assert_eq!(offsets.get("月"), Some(&next));

        let diff = work.path().join("changes");
        let count = compare(&requests, &path("left"), &path("right"), &diff).expect("pair count");
        assert_eq!(count, 1);
        let report = std::fs::read_to_string(diff).expect("report");
        assert!(report.ends_with(&format!(
            "< {}\n> {}",
            first.trim_end(),
            answer("日", [2, 5])
        )));
    }

    #[test]
    fn count_each_differing_answer_once_even_when_several_fields_change() {
        let left = [
            answer("a", [1, 5]),
            answer("b", [2, 4]),
            answer("c", [3, 7]),
        ]
        .concat();
        let right = [
            answer("c", [7, 3]),
            answer("b", [2, 4]),
            answer("a", [5, 1]),
        ]
        .concat();
        let work = write::Scratch::new("count-census", &[("left", &left), ("right", &right)])
            .expect("answer files");
        let requests = BTreeSet::from(["a".to_owned(), "b".to_owned(), "c".to_owned()]);
        let path = |name: &str| work.path().join(name).display().to_string();
        let diff = work.path().join("changes");
        let changed = compare(&requests, &path("left"), &path("right"), &diff).expect("pair count");
        assert_eq!(changed, 2);
        let details = std::fs::read_to_string(diff).expect("differing fields");
        assert_eq!(details.matches("$.response.advances[0]").count(), 2);
        assert!(!details.contains("\"id\":\"b\""));
    }

    #[test]
    fn keep_manifest_order_and_reject_duplicate_executables() {
        let work = write::Scratch::new(
            "engines",
            &[("a", "1"), ("b", "2"), ("c", "3"), ("copy", "1")],
        )
        .expect("three distinct executables and a copy");
        let engine =
            |label: &str, file: &str| format!("{label}={}", work.path().join(file).display());
        let inputs = [engine("One", "a"), engine("Two", "b"), engine("Three", "c")];
        let engines = super::engines(&inputs).expect("manifest");
        assert_eq!(
            engines.first().map(|(_, executable)| *executable),
            work.path().join("a").to_str()
        );
        let labels: Vec<_> = engines.iter().map(|(label, _)| *label).collect();
        assert_eq!(labels, ["One", "Two", "Three"]);
        for other in [
            engine("ONE", "b"),
            engine("Two", "a"),
            engine("Two", "copy"),
            engine("../bad", "b"),
            "Bad=".to_owned(),
        ] {
            let input = [engine("One", "a"), other];
            assert!(
                matches!(super::engines(&input), Err(error) if error.kind() == io::ErrorKind::InvalidData)
            );
        }
        assert!(
            matches!(super::engines(&[engine("One", "a")]), Err(error) if error.kind() == io::ErrorKind::InvalidData)
        );
    }

    #[test]
    fn detect_empty_and_unreadable_engines_before_running_the_probe() {
        let work = write::Scratch::new("check-labels", &[("first", "1"), ("empty", "")])
            .expect("empty executable");
        let engine = |name: &str| format!("{name}={}", work.path().join(name).display());
        for (name, reason) in [
            ("empty", io::ErrorKind::InvalidData),
            ("absent", io::ErrorKind::NotFound),
        ] {
            let inputs = [engine("first"), engine(name)];
            let result = super::engines(&inputs);
            assert!(
                matches!(result, Err(error) if error.kind() == reason && error.to_string().contains(name))
            );
        }
    }

    #[test]
    fn measure_each_pair_by_id_in_manifest_order() {
        let first = answer("one", [3, 5]);
        let second = answer("two", [4, 6]);
        let same = format!("{first}{second}");
        let requests = same.replace("\"response\"", "\"request\"");
        let different = format!("{}{}", answer("one", [5, 3]), answer("two", [6, 4]));
        let work = write::Scratch::new(
            "census-pairs",
            &[
                ("ruby.requests.ndjson", &requests),
                ("ruby.a.raw", &same),
                ("ruby.b.raw", &different),
                ("ruby.c.raw", &format!("{second}{first}")),
                ("ruby.d.raw", &format!("{first}{}", answer("two", [6, 4]))),
            ],
        )
        .expect("raw answers");
        let columns = [
            ("A", "first"),
            ("B", "second"),
            ("C", "third"),
            ("D", "fourth"),
        ];
        let (cases, counts) = super::measure(&work.path().display().to_string(), "ruby", &columns)
            .expect("census row");
        assert_eq!(cases, 2);
        assert_eq!(counts, [2, 0, 1, 2, 1, 1]);
        let diff = std::fs::read_to_string(work.path().join("ruby.b-c.diff"))
            .expect("differences between B and C");
        assert!(diff.contains("one $.response") && diff.contains("two $.response"));
    }

    #[test]
    fn publish_per_pair_counts_and_their_measured_totals() {
        let columns = [("A", "first"), ("B", "second"), ("C", "third")];
        let rows = [("ruby", 2, vec![2, 0, 2]), ("tabs", 328_011, vec![3, 3, 0])];
        let (summary, findings) = super::render(&columns, &rows).expect("measured totals");
        assert!(summary.contains("| Census | Cases | A ↔ B | A ↔ C | B ↔ C |"));
        assert!(summary.contains("| `ruby` | 2 | 2 | 0 | 2 |"));
        assert!(summary.contains("| `tabs` | 328011 | 3 | 3 | 0 |"));
        assert!(summary.ends_with("| **Total** | **328013** | **5** | **3** | **2** |\n"));
        assert_eq!(findings.len(), 3);
        let (_, incomplete) =
            super::render(&columns, &[("ruby", 2, vec![0, 0, 0])]).expect("short census");
        assert!(incomplete.iter().any(|message| message.contains("328013")));
    }

    #[test]
    fn identify_one_differing_request_at_the_census_minimum() {
        let columns = [("A", "first"), ("B", "second")];
        let measured = |differences| {
            super::render(&columns, &[("tabs", 328_013, vec![differences])])
                .expect("measured total")
                .1
        };
        assert_eq!(measured(0), Vec::<String>::new());
        assert_eq!(measured(1), ["A and B differ on 1 request"]);
        assert_eq!(measured(2), ["A and B differ on 2 requests"]);
    }

    #[test]
    fn require_fourteen_distinct_file_safe_census_groups() {
        let names = (1..=14).map(|i| format!("group-{i}")).collect::<Vec<_>>();
        let registry = names.join("\n");
        assert_eq!(super::kinds(&registry).expect("group registry"), names);
        for broken in [
            registry.replace("group-14", "group-1"),
            registry.replace("group-14", "../escape"),
            registry.replace("group-14", "Bad Name"),
            registry.replace("group-14", ""),
            format!("{registry}\nextra"),
        ] {
            assert!(
                matches!(super::kinds(&broken), Err(error) if error.kind() == io::ErrorKind::InvalidData)
            );
        }
    }

    #[test]
    fn record_the_git_revision_and_mark_a_dirty_checkout() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let head = crate::process::git(root, &["log", "-1", "--format=%H"]).expect("git log");
        let dirty = crate::process::git(root, &["status", "--porcelain"]).expect("git status");
        assert!(head.succeeded() && dirty.succeeded());
        let expected = head.stdout_text().expect("commit ID").trim();
        let suffix = if dirty.stdout.is_empty() {
            ""
        } else {
            "-dirty"
        };
        assert_eq!(
            super::revision(root).expect("checkout revision"),
            format!("{expected}{suffix}")
        );
        assert!(
            matches!(super::revision(&root.join("Cargo.toml")), Err(error) if error.to_string().contains("git"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn preserve_the_engine_failure_even_if_it_prints_an_answer() {
        let work = write::Scratch::new("census-captures", &[("requests", "one\ntwo\n")])
            .expect("request file");
        let source = work.path().join("requests");
        let target = work.path().join("answers");
        let result = super::capture(
            "sh",
            &["-c", "read -r first; echo \"$first\"; exit 7"],
            Some(&source),
            &target,
        );
        assert!(matches!(result, Err(error) if error.to_string().contains('7')));
        assert_eq!(
            std::fs::read_to_string(&target).expect("partial output"),
            "one\n"
        );
        super::capture("sh", &["-c", "echo done"], None, &target).expect("second command");
        assert_eq!(
            std::fs::read_to_string(target).expect("second output"),
            "done\n"
        );
    }

    #[test]
    fn require_a_probe_and_published_figures_for_the_full_census() {
        let result = crate::gate("census-all").map(|gate| (gate.run)(&[]));
        assert!(
            matches!(result, Some(Err(error)) if error.kind() == io::ErrorKind::InvalidInput && error.to_string().contains("PROBE SUMMARY"))
        );
    }

    #[test]
    fn compare_the_published_summary_at_the_end_of_collection() {
        let scratch = write::Scratch::new("late-summary", &[("published", "measured")])
            .expect("initial summary");
        let output = scratch.path();
        let published = output.join("published");
        let path = published.to_str().expect("published path");
        let collect = |replacement: &[u8]| {
            super::record_run(output, path, "worktree-dirty", || {
                write::file(&published, replacement)?;
                Ok(("measured".to_owned(), Vec::new()))
            })
            .expect("comparison")
        };

        let stale = collect(b"changed");
        assert!(matches!(stale.as_slice(), [reason] if reason.contains("is stale")));
        assert_eq!(collect(b"measured"), Vec::<String>::new());
        let generated = output.join("conformance-summary.md");
        assert_eq!(
            std::fs::read(generated).expect("measured summary"),
            b"measured"
        );
    }

    #[test]
    fn keep_each_stale_summary_beside_its_own_report() {
        let work =
            write::Scratch::new("refresh", &[("published", "current")]).expect("published summary");
        let output = work.path();
        let published = output.join("published");
        let path = published.to_str().expect("published path");
        let collect = |heading: &str, text: &str| {
            super::record_run(output, path, heading, || Ok((text.to_owned(), Vec::new())))
                .expect("comparison")
        };
        let candidate = |heading: &str, text: &str| {
            let errors = collect(heading, text);
            assert_eq!(errors.len(), 1);
            let (_, file) = errors
                .first()
                .and_then(|reason| reason.split_once("is stale, compare it with "))
                .expect("path to the measured summary");
            std::path::PathBuf::from(file)
        };
        let first = candidate("first", "one");
        let second = candidate("second", "two");
        assert_ne!(first, second);
        assert_eq!(collect("third", "current"), Vec::<String>::new());
        write::file(&output.join(super::SUMMARY), b"").expect("start a fourth run");
        for (file, heading, text) in [(first, "first", "one"), (second, "second", "two")] {
            assert_eq!(std::fs::read_to_string(&file).expect("candidate"), text);
            let report = std::fs::read_to_string(file.with_file_name(super::RUN_REPORT))
                .expect("report for the same run");
            assert!(report.starts_with(heading));
            assert!(report.ends_with(text));
        }
    }

    #[test]
    fn show_readers_how_to_reproduce_the_census() {
        let columns = [("First", "first"), ("Second", "second")];
        let (summary, _) = super::render(&columns, &[("ruby", 1, vec![0])]).expect("summary");
        assert!(
            summary
                .lines()
                .any(|line| line == "Run `just census-all` to check the figures.")
        );
        assert_eq!(
            summary
                .lines()
                .filter(|line| line.starts_with("<!--"))
                .count(),
            1
        );
    }

    #[test]
    fn use_native_components_for_a_census_directory_with_a_separator() {
        let work = write::Scratch::empty("census-paths").expect("census directory");
        let prefix = format!("{}{}", work.path().display(), std::path::MAIN_SEPARATOR);
        let error = super::measure(prefix.as_ref(), "missing", &[]).expect_err("no requests");
        let expected = work.path().join("missing.requests.ndjson");
        let message = error.to_string();
        let (path, _) = message.split_once(": ").expect("reported path");
        assert_eq!(path, expected.display().to_string());
    }

    #[cfg(unix)]
    #[test]
    fn report_the_native_census_path_when_it_cannot_be_text() {
        use std::os::unix::ffi::OsStrExt as _;
        let root = std::path::Path::new(std::ffi::OsStr::from_bytes(b"cases-\xff"));
        let error = super::census_path(root, "ruby", "requests.ndjson").expect_err("not UTF-8");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        let path = root.join("ruby.requests.ndjson");
        assert_eq!(
            error.to_string(),
            format!("{}: invalid UTF-8 in census path", path.display())
        );
    }
}
