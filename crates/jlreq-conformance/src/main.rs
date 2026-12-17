// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Versioned NDJSON black-box conformance runner.

mod strict_json;
/// The runner and sample engine share the bounded line reader.
mod transport;
mod validation;

mod runner;

use std::{env, process::ExitCode, time::Duration};

use runner::cli::{Invocation, parse_invocation, print_help, run_command};
#[cfg(test)]
use validation::PROTOCOL;
use validation::SPEC;

const BUILTIN_SUITE: &str = include_str!("../suite.ndjson");
#[cfg(test)]
const PROTOCOL_SCHEMA: &str = include_str!("../protocol.schema.json");

const DEFAULT_TIMEOUT_SECONDS: u64 = 30;
const DEFAULT_MAX_MESSAGE_BYTES: usize = 1024 * 1024;
const DEFAULT_MAX_SUITE_BYTES: usize = 256 * 1024 * 1024;
const DEFAULT_MAX_CASES: usize = 200_000;
const STDERR_RETAIN_BYTES: usize = 1024 * 1024;
const WATCHDOG_TICK: Duration = Duration::from_millis(100);
const USAGE_ERROR_STATUS: u8 = 2;

fn main() -> ExitCode {
    #[expect(
        clippy::disallowed_methods,
        reason = "The entry point supplies the command line to the invocation parser."
    )]
    let arguments = env::args().skip(1);
    match parse_invocation(arguments) {
        Ok(Invocation::Help) => {
            print_help();
            ExitCode::SUCCESS
        },
        Ok(Invocation::Version) => {
            println!("jlreq-conformance {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        },
        Ok(Invocation::Command(options, command)) => run_command(&options, command),
        Err(error) => {
            eprintln!("jlreq-conformance: {error}");
            eprintln!("try 'jlreq-conformance --help' for usage");
            ExitCode::from(USAGE_ERROR_STATUS)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{BUILTIN_SUITE, PROTOCOL_SCHEMA, STDERR_RETAIN_BYTES, WATCHDOG_TICK};
    use crate::runner::{
        RunnerError,
        cli::{CliCommand, Invocation, Options, parse_invocation, positive_u64, positive_usize},
        compare::{bounded, first_difference},
        process::{
            ActivityPoisoned, StderrCapture, WatchdogStop, activity_elapsed, engine_work_pending,
            mark_activity, watchdog_wait, with_stderr,
        },
        suite::{parse_cases, parse_messages, required_string, validate_envelope, validate_rules},
    };
    use crate::strict_json::parse_json;
    use crate::transport::{LineBuffer, LineLimits, read_limited_line};
    use serde_json::json;
    use std::{
        io::Cursor,
        panic,
        sync::Mutex,
        time::{Duration, Instant},
    };

    #[test]
    fn builtin_suite_is_a_valid_versioned_case_stream() {
        let cases = parse_cases(BUILTIN_SUITE).expect("built-in suite");
        assert!(!cases.is_empty());
    }

    fn field_pointers(value: &serde_json::Value, path: &str, paths: &mut Vec<String>) {
        paths.push(path.to_owned());
        if let Some(members) = value.as_object() {
            for (key, child) in members {
                let key = key.replace('~', "~0").replace('/', "~1");
                field_pointers(child, &format!("{path}/{key}"), paths);
            }
        }
        if let Some(items) = value.as_array() {
            for (index, child) in items.iter().enumerate() {
                field_pointers(child, &format!("{path}/{index}"), paths);
            }
        }
    }

    #[test]
    fn each_suite_field_rejects_a_wrong_json_type() {
        let mut checked = 0_usize;
        for line in BUILTIN_SUITE.lines() {
            let original = parse_json(line).expect("suite JSON");
            validate_envelope(&original, true).expect("valid case");
            let id = original["id"].as_str().expect("case ID");
            let mut case = original.clone();
            let mut seen = std::collections::BTreeSet::new();
            let mut pointers = Vec::new();
            field_pointers(&original, "", &mut pointers);
            for path in pointers {
                let field = case.pointer_mut(&path).expect("original field");
                assert!(!field.is_boolean(), "unexpected boolean at {id} {path}");
                let saved = std::mem::replace(field, json!(false));
                assert!(
                    validate_envelope(&case, true).is_err(),
                    "{id} {path} accepted false in place of {saved}, rerun just conform"
                );
                *case.pointer_mut(&path).expect("changed field") = saved;
                assert!(seen.insert(path), "duplicate field in {id}");
            }
            assert_eq!(case, original, "restored fields of {id}");
            checked = checked.checked_add(seen.len()).expect("field count");
        }
        assert_eq!(checked, 27_843);
    }

    #[test]
    fn suite_rule_metadata_is_required_and_never_sent_on_the_wire() {
        let case: serde_json::Value = BUILTIN_SUITE
            .lines()
            .map(|line| parse_json(line).expect("case JSON"))
            .find(|case: &serde_json::Value| case["id"] == "quick-start/two-lines")
            .expect("quick-start case");
        assert_eq!(case["rules"], json!(["3.1.10"]));

        let mut missing = case.clone();
        missing
            .as_object_mut()
            .expect("case object")
            .remove("rules");
        parse_messages(&missing.to_string(), true).unwrap_err();

        let mut wire_request = case;
        wire_request
            .as_object_mut()
            .expect("case object")
            .remove("expected");
        parse_messages(&wire_request.to_string(), false).unwrap_err();
    }

    #[test]
    fn wrong_protocol_is_an_input_error() {
        let message =
            r#"{"protocol":"old","spec":"jlreq-2020-08-11+unicode-17.0.0","id":"x","request":{}}"#;
        parse_messages(message, false).unwrap_err();
    }

    #[test]
    fn protocol_body_keys_are_exclusive_regardless_of_the_response_type() -> Result<(), RunnerError>
    {
        let first = BUILTIN_SUITE
            .lines()
            .next()
            .ok_or("the bundled suite has no first case")?;
        let baseline = parse_json(first).map_err(|error| error.to_string())?;
        for suite in [false, true] {
            let mut request = baseline.clone();
            if !suite {
                let envelope = request.as_object_mut().ok_or("the case is not an object")?;
                envelope.remove("expected");
                envelope.remove("rules");
            }
            parse_messages(&request.to_string(), suite)?;
            for response in [
                serde_json::Value::Null,
                json!(false),
                json!(i32::MAX),
                json!("response"),
                json!([]),
                json!({"lines": [], "diagnostics": []}),
            ] {
                let mut message = request.clone();
                message["response"] = response;
                if parse_messages(&message.to_string(), suite).is_ok() {
                    return Err(format!("accepted both body keys: {message}").into());
                }
            }
        }
        Ok(())
    }

    #[test]
    fn compliant_optional_request_fields_and_suite_metadata_remain_valid() -> Result<(), RunnerError>
    {
        let first = BUILTIN_SUITE
            .lines()
            .next()
            .ok_or("the bundled suite has no first case")?;
        let mut message = parse_json(first).map_err(|error| error.to_string())?;
        message["request"]["writing_mode"] = json!("horizontal-tb");
        message["request"]["first_line_indent"] = json!(0);
        message["request"]["alignment"] = json!("start");
        message["request"]["widow_minimum_clusters"] = json!(1);
        message["request"]["breaks"] = json!([]);
        message["request"]["constructs"] = json!([]);
        message["request"]["tab_stops"] = json!([]);
        parse_messages(&message.to_string(), false)?;
        parse_cases(&message.to_string())?;
        let envelope = message.as_object_mut().ok_or("the case is not an object")?;
        envelope.remove("expected");
        envelope.remove("rules");
        parse_messages(&message.to_string(), false)?;
        let response = json!({
            "protocol": super::PROTOCOL,
            "spec": super::SPEC,
            "id": "response-envelope",
            "response": {"lines": [], "diagnostics": []}
        });
        parse_messages(&response.to_string(), false)?;
        Ok(())
    }

    #[test]
    fn request_body_is_validated_instead_of_treated_as_an_opaque_object() {
        let message = json!({
            "protocol": "jlreq.conformance/1",
            "spec": "jlreq-2020-08-11+unicode-17.0.0",
            "id": "missing-input",
            "request": {}
        });
        parse_messages(&message.to_string(), false).unwrap_err();
    }

    #[test]
    fn response_body_is_validated_instead_of_treated_as_an_opaque_object() {
        let message = json!({
            "protocol": "jlreq.conformance/1",
            "spec": "jlreq-2020-08-11+unicode-17.0.0",
            "id": "bad-output",
            "response": {"lines": "not-an-array", "diagnostics": []}
        });
        parse_messages(&message.to_string(), false).unwrap_err();
    }

    #[test]
    fn all_style_settings_belong_to_the_closed_typed_vocabulary() {
        let mut case: serde_json::Value =
            parse_json(BUILTIN_SUITE.lines().next().expect("built-in case"))
                .expect("built-in case JSON");
        case["request"]["style"] = json!({"made.up.setting": "anything"});
        parse_messages(&case.to_string(), true).unwrap_err();
    }

    #[test]
    fn committed_schema_describes_bodies_and_every_style_setting() {
        let schema: serde_json::Value = parse_json(PROTOCOL_SCHEMA).expect("protocol schema JSON");
        assert!(schema["$defs"]["request"].is_object());
        assert!(schema["$defs"]["response"].is_object());
        assert!(schema["properties"]["rules"].is_object());
        assert_eq!(
            schema["$defs"]["styleSettings"]["properties"]
                .as_object()
                .expect("style properties")
                .len(),
            24,
            "profile plus 23 typed settings"
        );
    }

    #[test]
    fn committed_schemas_constrain_each_paragraph_limit() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("document.schema.json");
        let source = std::fs::read_to_string(path).expect("published document schema");
        let guard = json!({
            "if":{"properties":{"code":{"enum":["compose.construct-limit","compose.tab-stop-limit","compose.transition-limit"]}}},
            "then":{"properties":{"range":{"prefixItems":[{"const":0}]}}}
        });
        for raw in [PROTOCOL_SCHEMA, source.as_str()] {
            let schema = parse_json(raw).expect("protocol schema JSON");
            let body = &schema["$defs"]["refusal"]["properties"]["refusal"];
            let codes = body["properties"]["code"]["enum"]
                .as_array()
                .expect("closed refusal codes");
            for code in [
                "compose.construct-limit",
                "compose.tab-stop-limit",
                "compose.transition-limit",
            ] {
                assert!(codes.contains(&json!(code)), "{code}");
            }
            assert!(
                body["allOf"]
                    .as_array()
                    .expect("range constraints")
                    .contains(&guard)
            );
        }
    }

    #[test]
    fn committed_schema_preserves_measured_text_and_separates_document_geometry() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("document.schema.json");
        let source = std::fs::read_to_string(path).expect("published document schema");
        let document = parse_json(&source).expect("document schema JSON");
        let legacy = parse_json(PROTOCOL_SCHEMA).expect("protocol schema JSON");
        let header = &document["properties"];
        assert_eq!(
            header["protocol"]["const"],
            crate::validation::DOCUMENT_PROTOCOL
        );
        assert_eq!(header["spec"]["const"], crate::SPEC);
        for field in ["request", "response", "expected", "id", "rules"] {
            assert_eq!(header[field], legacy["properties"][field]);
        }
        let defs = &document["$defs"];
        assert_eq!(
            defs["request"]["oneOf"],
            json!([
                {"$ref":"#/$defs/continuous"}, {"$ref":"#/$defs/paginated"}
            ])
        );
        assert_eq!(
            defs["response"]["oneOf"],
            json!([
                {"$ref":"#/$defs/flow"}, {"$ref":"#/$defs/pages"}, {"$ref":"#/$defs/refusal"}
            ])
        );
        let referenced =
            parse_json(&PROTOCOL_SCHEMA.replace("#/$defs/", "protocol.schema.json#/$defs/"))
                .expect("references to the paragraph schema");
        let mut text = referenced["$defs"]["request"].clone();
        let fields = text["properties"].as_object_mut().expect("request fields");
        fields.remove("writing_mode").expect("writing mode");
        fields.remove("line_extent").expect("line extent");
        let items = &mut fields.get_mut("constructs").expect("constructs")["items"];
        *items = json!({"oneOf":[items.clone(), {"$ref":"#/$defs/positionedScript"}]});
        assert_eq!(
            defs["positionedScript"],
            json!({
                "type":"object",
                "additionalProperties":false,
                "required":["kind","range","annotation","position"],
                "properties":{
                    "kind":{"const":"script"},
                    "range":{"$ref":"protocol.schema.json#/$defs/range"},
                    "annotation":{"$ref":"protocol.schema.json#/$defs/shapedText"},
                    "position":{"enum":["superscript","subscript"]}
                }
            })
        );
        text["required"]
            .as_array_mut()
            .expect("required fields")
            .retain(|v| v != "line_extent");
        assert_eq!(defs["measuredText"], text);
        assert!(include_str!("../Cargo.toml").contains("\"document.schema.json\""));
    }

    #[test]
    fn repeated_symbol_attachment_has_no_shaped_range() {
        let response = json!({
            "protocol": "jlreq.conformance/1",
            "spec": "jlreq-2020-08-11+unicode-17.0.0",
            "id": "emphasis",
            "response": {
                "lines": [{
                    "range": [0, 3],
                    "inline_origin": 0,
                    "block_origin": 0,
                    "inline_extent": 1000,
                    "block_extent": 1000,
                    "clusters": [],
                    "attachments": [{
                        "construct": 0,
                        "range": [0, 0],
                        "inline": 0,
                        "block": -1000,
                        "advance": 0,
                        "size": {"inline": 1000, "block": 1000},
                        "writing_mode": "horizontal-tb",
                        "transform": "identity",
                        "symbol": "・"
                    }],
                    "trims": []
                }],
                "diagnostics": []
            }
        });
        parse_messages(&response.to_string(), false).unwrap();
    }

    #[test]
    fn envelope_vocabulary_and_message_roles_are_closed() {
        let mut unknown: serde_json::Value =
            parse_json(BUILTIN_SUITE.lines().next().expect("built-in case"))
                .expect("built-in case JSON");
        unknown["extension"] = json!(true);
        parse_messages(&unknown.to_string(), false).unwrap_err();

        let mixed_output = json!({
            "protocol": "jlreq.conformance/1",
            "spec": "jlreq-2020-08-11+unicode-17.0.0",
            "id": "mixed",
            "response": {"lines": [], "diagnostics": []},
            "expected": {"lines": [], "diagnostics": []}
        });
        parse_messages(&mixed_output.to_string(), false).unwrap_err();
    }

    #[test]
    fn duplicate_suite_ids_are_rejected() {
        let case = BUILTIN_SUITE.lines().next().expect("built-in case");
        parse_cases(&format!("{case}\n{case}\n")).unwrap_err();
    }

    #[test]
    fn json_has_one_value_and_unique_keys() {
        parse_json(r#"{"a":1,"a":2}"#).unwrap_err();
        parse_json(r#"{"a":{"b":1,"b":2}}"#).unwrap_err();
        parse_json(r#"{"a":1} {"b":2}"#).unwrap_err();
        assert_eq!(
            parse_json(r#"{"a":[true,null,1]}"#).expect("valid JSON"),
            json!({"a": [true, null, 1]})
        );

        let case = BUILTIN_SUITE
            .lines()
            .next()
            .expect("built-in case")
            .replacen(r#""source":"#, r#""source":"duplicate","source":"#, 1);
        parse_cases(&case).unwrap_err();
    }

    #[test]
    fn json_syntax_has_one_diagnostic_before_keys_and_integers() {
        let inside = format!("{}1{}", "[".repeat(127), "]".repeat(127));
        let overflow = format!("[{inside}]");
        parse_json(&inside).expect("127 open arrays");
        for source in [
            "",
            "true false",
            "false,",
            "n",
            "[",
            "{",
            "[1,]",
            "{null:0}",
            r#"{"a":1,"a":2.5}!"#,
            r#"{"a":0,"a":1e+}"#,
            r#""\uD800""#,
            r#""\udbff\u0000""#,
            r#""\udc00""#,
            r#""\u+041""#,
            r#""\z""#,
            "\"\u{1f}\"",
            &overflow,
        ] {
            let error = parse_json(source).expect_err("incomplete or invalid text");
            assert_eq!(
                error.to_string(),
                "expected one complete JSON value",
                "{source}"
            );
        }
        let escaped =
            r#"{"a":"\ud800\udc00\uDBFF\uDFFF\"\\\/\b\f\n\r\t","b":[-0,true,false,null]}"#;
        let decoded = parse_json(escaped).expect("paired escapes and signed zero");
        assert_eq!(
            decoded,
            json!({"a":"\u{10000}\u{10ffff}\"\\/\u{8}\u{c}\n\r\t","b":[0,true,false,null]})
        );
    }

    #[test]
    fn cli_options_have_documented_defaults_and_accept_equals_syntax() {
        let invocation = parse_invocation([
            "--verbose".to_owned(),
            "--timeout-seconds=7".to_owned(),
            "run".to_owned(),
            "engine".to_owned(),
        ])
        .expect("valid invocation");
        let Invocation::Command(options, _) = invocation else {
            panic!("expected command");
        };
        assert!(options.verbose);
        assert_eq!(options.timeout.as_secs(), 7);
        let defaults = Options::standard();
        assert!(!defaults.verbose);
        assert_eq!(defaults.timeout, Duration::from_secs(30));
        assert_eq!(defaults.max_message_bytes, 1_048_576);
        assert_eq!(defaults.max_suite_bytes, 268_435_456);
        assert_eq!(defaults.max_cases, 200_000);
        assert_eq!(STDERR_RETAIN_BYTES, 1_048_576);
    }

    #[test]
    fn cli_parses_every_limit_and_each_command_shape() {
        let invocation = parse_invocation([
            "--max-message-bytes".to_owned(),
            "11".to_owned(),
            "--max-suite-bytes=22".to_owned(),
            "--max-cases".to_owned(),
            "33".to_owned(),
            "list".to_owned(),
            "suite.ndjson".to_owned(),
        ])
        .expect("all limits are accepted");
        let Invocation::Command(options, CliCommand::List { suite }) = invocation else {
            panic!("expected list command");
        };
        assert_eq!(options.max_message_bytes, 11);
        assert_eq!(options.max_suite_bytes, 22);
        assert_eq!(options.max_cases, 33);
        assert_eq!(suite.as_deref(), Some("suite.ndjson"));

        let Invocation::Command(
            _,
            CliCommand::Validate {
                suite: validate_suite,
            },
        ) = parse_invocation(["validate".to_owned(), "-".to_owned()]).expect("validate command")
        else {
            panic!("expected validate command");
        };
        assert_eq!(validate_suite.as_deref(), Some("-"));

        let Invocation::Command(
            _,
            CliCommand::Run {
                engine,
                suite: run_suite,
            },
        ) = parse_invocation([
            "run".to_owned(),
            "engine".to_owned(),
            "suite.ndjson".to_owned(),
        ])
        .expect("run command")
        else {
            panic!("expected run command");
        };
        assert_eq!(engine, "engine");
        assert_eq!(run_suite.as_deref(), Some("suite.ndjson"));
    }

    #[test]
    fn suite_limits_never_turn_a_prefix_into_a_complete_run() {
        use crate::runner::{cli::run_command, suite::read_cases};
        use std::process::ExitCode;

        for option in [
            "--timeout-seconds",
            "--max-message-bytes",
            "--max-suite-bytes",
            "--max-cases",
        ] {
            for missing in [option.to_owned(), format!("{option}=")] {
                assert_eq!(
                    parse_invocation(["list".to_owned(), missing]).expect_err("missing value"),
                    RunnerError::Message(format!("{option} needs a positive integer"))
                );
            }
        }

        let count = BUILTIN_SUITE.lines().count();
        let longest = BUILTIN_SUITE.lines().map(str::len).max().expect("suite");
        let total = BUILTIN_SUITE.len();
        let options = Options {
            max_cases: count,
            max_message_bytes: longest,
            max_suite_bytes: total,
            ..Options::standard()
        };
        let list = CliCommand::List { suite: None };
        let cases = read_cases(None, true, &options).expect("inclusive limits");
        assert_eq!(cases.len(), count);
        for (case, row) in cases.iter().zip(BUILTIN_SUITE.lines()) {
            let original = parse_json(row).expect("suite case");
            assert_eq!(
                original.get("id").and_then(serde_json::Value::as_str),
                Some(case.id.as_str())
            );
        }
        assert_eq!(run_command(&options, list.clone()), ExitCode::SUCCESS);

        let fewer = count.checked_sub(1).expect("multiple cases");
        let shorter = longest.checked_sub(1).expect("nonempty case");
        let smaller = total.checked_sub(1).expect("nonempty stream");
        for (limit, expected) in [
            (
                Options {
                    max_cases: fewer,
                    ..options.clone()
                },
                format!("suite exceeds the {fewer} message limit"),
            ),
            (
                Options {
                    max_message_bytes: shorter,
                    ..options.clone()
                },
                format!("suite message exceeds the {shorter} byte line limit"),
            ),
            (
                Options {
                    max_suite_bytes: smaller,
                    ..options
                },
                format!("suite exceeds the {smaller} byte total limit"),
            ),
        ] {
            let refused = read_cases(None, true, &limit).expect_err("incomplete suite");
            assert_eq!(refused.to_string(), expected);
            assert_eq!(run_command(&limit, list.clone()), ExitCode::from(2));
        }
    }

    #[test]
    fn cli_rejects_zero_limits_and_wrong_positional_counts() {
        for option in [
            "--timeout-seconds",
            "--max-message-bytes",
            "--max-suite-bytes",
            "--max-cases",
        ] {
            assert!(
                parse_invocation([option.to_owned(), "0".to_owned(), "list".to_owned()]).is_err(),
                "{option}"
            );
        }
        assert_eq!(positive_u64("9", "option"), Ok(9));
        assert_eq!(
            positive_u64("0", "option"),
            Err("option needs a positive integer".into())
        );
        assert_eq!(positive_usize("9", "option"), Ok(9));
        assert_eq!(
            positive_usize("0", "option"),
            Err("option needs a positive integer".into())
        );

        for arguments in [
            vec!["validate", "one", "two"],
            vec!["list", "one", "two"],
            vec!["run"],
            vec!["run", "engine", "suite", "extra"],
        ] {
            assert!(
                parse_invocation(arguments.into_iter().map(str::to_owned)).is_err(),
                "invalid positional shape"
            );
        }
    }

    #[test]
    fn line_and_total_limits_are_inclusive() {
        {
            let mut total = 0;
            let mut line = Vec::new();
            let mut reader = Cursor::new(b"abc\nx\n".as_slice());
            assert_eq!(
                read_limited_line(
                    &mut reader,
                    LineBuffer {
                        line: &mut line,
                        total: &mut total
                    },
                    LineLimits {
                        message_bytes: 3,
                        total_bytes: 4
                    },
                    "test"
                ),
                Ok(true)
            );
            assert_eq!(line, b"abc");
            assert_eq!(total, 4);
            let retained_capacity = line.capacity();
            assert_eq!(
                read_limited_line(
                    &mut reader,
                    LineBuffer {
                        line: &mut line,
                        total: &mut total
                    },
                    LineLimits {
                        message_bytes: 3,
                        total_bytes: 6
                    },
                    "test"
                ),
                Ok(true)
            );
            assert_eq!(line, b"x");
            assert_eq!(line.capacity(), retained_capacity);
            assert_eq!(total, 6);
        }
    }

    #[test]
    fn line_and_total_limits_reject_bytes_above_the_limit() {
        {
            let mut total = 0;
            let mut line = Vec::new();
            let mut reader = Cursor::new(b"abc\n".as_slice());
            assert_eq!(
                read_limited_line(
                    &mut reader,
                    LineBuffer {
                        line: &mut line,
                        total: &mut total
                    },
                    LineLimits {
                        message_bytes: 2,
                        total_bytes: 4
                    },
                    "test"
                ),
                Err("test message exceeds the 2 byte line limit"
                    .to_owned()
                    .into())
            );
        }

        {
            let mut total = 0;
            let mut line = Vec::new();
            let mut reader = Cursor::new(b"abc\n".as_slice());
            assert_eq!(
                read_limited_line(
                    &mut reader,
                    LineBuffer {
                        line: &mut line,
                        total: &mut total
                    },
                    LineLimits {
                        message_bytes: 3,
                        total_bytes: 3
                    },
                    "test"
                ),
                Err("test exceeds the 3 byte total limit".to_owned().into())
            );
        }
    }

    #[test]
    fn suite_case_shape_and_rules_fail_at_the_envelope_boundary() {
        {
            let mut case: serde_json::Value = parse_json(
                BUILTIN_SUITE
                    .lines()
                    .next()
                    .expect("built-in suite has a case"),
            )
            .expect("built-in case JSON");
            case.as_object_mut().expect("case object").remove("request");
            assert_eq!(
                validate_envelope(&case, true),
                Err("expected is valid only beside a suite request".into())
            );
        }

        {
            let mut case: serde_json::Value = parse_json(
                BUILTIN_SUITE
                    .lines()
                    .next()
                    .expect("built-in suite has a case"),
            )
            .expect("built-in case JSON");
            case["expected"] = json!(false);
            assert_eq!(
                validate_envelope(&case, true),
                Err("a suite case needs object-valued request and expected fields".into())
            );
        }

        assert!(validate_rules(&json!([])).is_err());
        assert!(validate_rules(&json!(["3.1", "3.1"])).is_err());
        let object = json!({"protocol": "wrong"});
        assert!(
            required_string(
                object.as_object().expect("envelope object"),
                "protocol",
                "right"
            )
            .is_err()
        );
    }

    /// An activity mark last moved five seconds ago.
    fn stale_mark() -> Mutex<Instant> {
        Mutex::new(
            crate::runner::process::clock()
                .checked_sub(Duration::from_secs(5))
                .expect("five seconds before now is representable"),
        )
    }

    #[test]
    fn watchdog_helpers_observe_activity_and_worker_failure() {
        let activity = stale_mark();
        assert!(
            activity_elapsed(&activity).expect("unpoisoned activity") >= Duration::from_secs(4)
        );
        let stalled = watchdog_wait(&activity, Duration::from_secs(4))
            .expect_err("a mark older than the timeout stops the watchdog");
        assert_eq!(stalled, WatchdogStop::NoProgress(Duration::from_secs(4)));
        assert_eq!(
            stalled.to_string(),
            "engine made no stdin/stdout progress for 4 second(s)"
        );
        assert_eq!(
            watchdog_wait(&activity, Duration::from_secs(3600)),
            Ok(WATCHDOG_TICK)
        );
        assert_eq!(mark_activity(&activity), Ok(()));
        assert!(activity_elapsed(&activity).expect("unpoisoned activity") < Duration::from_secs(1));
    }

    #[test]
    fn a_poisoned_activity_mark_stops_the_run_as_a_runner_fault() {
        let activity = stale_mark();
        panic::catch_unwind(|| {
            activity.lock().map(|held| {
                panic!(
                    "intentional panic while holding a mark set {:?} ago",
                    held.elapsed()
                )
            })
        })
        .expect_err("the holder panicked");
        assert!(
            activity.is_poisoned(),
            "unwinding past the guard poisons the lock"
        );

        assert_eq!(mark_activity(&activity), Err(ActivityPoisoned));
        assert_eq!(activity_elapsed(&activity), Err(ActivityPoisoned));
        for timeout in [Duration::from_secs(1), Duration::from_secs(3600)] {
            let stop = watchdog_wait(&activity, timeout)
                .expect_err("a poisoned mark stops the watchdog whatever its age");
            assert_eq!(stop, WatchdogStop::Poisoned(ActivityPoisoned));
            assert_eq!(
                stop.to_string(),
                "runner fault: a runner thread panicked while holding the watchdog's activity \
                 mark, so the engine's progress can no longer be judged"
            );
        }
    }

    #[test]
    fn engine_completion_predicates_cover_every_partial_state() {
        assert!(engine_work_pending(false, (false, false, false)));
        assert!(engine_work_pending(false, (true, false, true)));
        assert!(engine_work_pending(false, (false, true, true)));
        assert!(engine_work_pending(false, (true, true, false)));
        assert!(!engine_work_pending(false, (true, true, true)));
        assert!(!engine_work_pending(true, (false, false, false)));
    }

    #[test]
    fn stderr_and_json_rendering_are_bounded_at_exact_edges() {
        let empty = StderrCapture {
            retained: Vec::new(),
            discarded: 0,
        };
        assert_eq!(with_stderr("failure".to_owned(), Some(&empty)), "failure");

        let retained = StderrCapture {
            retained: b"details\n".to_vec(),
            discarded: 0,
        };
        assert_eq!(
            with_stderr("failure".to_owned(), Some(&retained)),
            "failure; engine stderr: details"
        );
        let discarded = StderrCapture {
            retained: Vec::new(),
            discarded: 7,
        };
        assert_eq!(
            with_stderr("failure".to_owned(), Some(&discarded)),
            "failure; engine stderr:  [discarded 7 byte(s)]"
        );
        let invalid = StderrCapture {
            retained: vec![b'x', 0xff],
            discarded: 0,
        };
        assert_eq!(
            with_stderr("failure".to_owned(), Some(&invalid)),
            r"failure; engine stderr: x\xff"
        );

        assert_eq!(bounded("ab", 2), "ab");
        assert_eq!(bounded("abc", 2), "ab…");
        assert_eq!(bounded("abcd", 2), "ab…");
    }

    #[test]
    fn verbose_difference_finds_a_bounded_leaf_path() {
        let difference = first_difference(
            &json!({"lines": [{"clusters": [1, 2, 3]}]}),
            &json!({"lines": [{"clusters": [1, 9, 3]}]}),
        );
        assert_eq!(difference.path, "$[\"lines\"][0][\"clusters\"][1]");
        assert_eq!(difference.expected, "2");
        assert_eq!(difference.actual, "9");
    }
}
