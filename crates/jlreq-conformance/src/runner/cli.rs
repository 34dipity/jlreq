// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The command line: its options and their limits, the command it names, and the exit status each outcome maps to.

use std::{process::ExitCode, time::Duration};

use crate::runner::{
    RunnerError,
    process::run_engine,
    suite::{Envelope, read_cases, read_messages},
};
use crate::{
    DEFAULT_MAX_CASES, DEFAULT_MAX_MESSAGE_BYTES, DEFAULT_MAX_SUITE_BYTES, DEFAULT_TIMEOUT_SECONDS,
};

#[derive(Debug, Clone)]
pub(crate) struct Options {
    pub(crate) verbose: bool,
    pub(crate) timeout: Duration,
    pub(crate) max_message_bytes: usize,
    pub(crate) max_suite_bytes: usize,
    pub(crate) max_cases: usize,
}

impl Options {
    pub(crate) const fn standard() -> Self {
        Self {
            verbose: false,
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECONDS),
            max_message_bytes: DEFAULT_MAX_MESSAGE_BYTES,
            max_suite_bytes: DEFAULT_MAX_SUITE_BYTES,
            max_cases: DEFAULT_MAX_CASES,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum CliCommand {
    Validate {
        suite: Option<String>,
    },
    List {
        suite: Option<String>,
    },
    Run {
        engine: String,
        suite: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub(crate) enum Invocation {
    Help,
    Version,
    Command(Options, CliCommand),
}

pub(crate) fn parse_invocation(
    arguments: impl IntoIterator<Item = String>,
) -> Result<Invocation, RunnerError> {
    let mut options = Options::standard();
    let mut positional = Vec::new();
    let mut arguments = arguments.into_iter();
    let mut parse_options = true;
    while let Some(argument) = arguments.next() {
        if parse_options && argument == "--" {
            parse_options = false;
        } else if parse_options && matches!(argument.as_str(), "-h" | "--help") {
            return Ok(Invocation::Help);
        } else if parse_options && matches!(argument.as_str(), "-V" | "--version") {
            return Ok(Invocation::Version);
        } else if parse_options && argument == "--verbose" {
            options.verbose = true;
        } else if parse_options && argument.starts_with("--") {
            let (name, inline) = argument
                .split_once('=')
                .map_or((argument.as_str(), None), |(name, value)| {
                    (name, Some(value))
                });
            let value = match name {
                "--timeout-seconds"
                | "--max-message-bytes"
                | "--max-suite-bytes"
                | "--max-cases" => inline.map(str::to_owned).or_else(|| arguments.next()),
                _ => return Err(format!("unknown option {argument:?}").into()),
            }
            .ok_or_else(|| format!("{name} needs a positive integer"))?;
            match name {
                "--timeout-seconds" => {
                    let seconds = positive_u64(&value, name)?;
                    options.timeout = Duration::from_secs(seconds);
                },
                "--max-message-bytes" => {
                    options.max_message_bytes = positive_usize(&value, name)?;
                },
                "--max-suite-bytes" => {
                    options.max_suite_bytes = positive_usize(&value, name)?;
                },
                "--max-cases" => options.max_cases = positive_usize(&value, name)?,
                _ => return Err(format!("unknown option {argument:?}").into()),
            }
        } else {
            positional.push(argument);
        }
    }

    let Some(command) = positional.first().map(String::as_str) else {
        return Err("a command is required".into());
    };
    let command = match command {
        "validate" if positional.len() <= 2 => CliCommand::Validate {
            suite: positional.get(1).cloned(),
        },
        "list" if positional.len() <= 2 => CliCommand::List {
            suite: positional.get(1).cloned(),
        },
        "run" if (2..=3).contains(&positional.len()) => CliCommand::Run {
            engine: positional.get(1).ok_or("missing engine path")?.clone(),
            suite: positional.get(2).cloned(),
        },
        "validate" => return Err("usage: jlreq-conformance validate [SUITE.ndjson|-]".into()),
        "list" => return Err("usage: jlreq-conformance list [SUITE.ndjson]".into()),
        "run" => {
            return Err("usage: jlreq-conformance run ENGINE [SUITE.ndjson]".into());
        },
        other => return Err(format!("unknown command {other:?}").into()),
    };
    Ok(Invocation::Command(options, command))
}

pub(crate) fn positive_u64(value: &str, option: &str) -> Result<u64, RunnerError> {
    match value.parse::<u64>() {
        Ok(parsed) if parsed > 0 => Ok(parsed),
        _ => Err(format!("{option} needs a positive integer").into()),
    }
}

pub(crate) fn positive_usize(value: &str, option: &str) -> Result<usize, RunnerError> {
    match value.parse::<usize>() {
        Ok(parsed) if parsed > 0 => Ok(parsed),
        _ => Err(format!("{option} needs a positive integer").into()),
    }
}

pub(crate) fn print_help() {
    println!(
        "jlreq-conformance {}\n\
         \n\
         Usage:\n\
           jlreq-conformance [OPTIONS] validate [SUITE.ndjson|-]\n\
           jlreq-conformance [OPTIONS] list [SUITE.ndjson]\n\
           jlreq-conformance [OPTIONS] run ENGINE [SUITE.ndjson]\n\
         \n\
         Options:\n\
           -h, --help                    Show this help\n\
           -V, --version                 Show the package version\n\
               --verbose                 Show bounded JSON differences\n\
               --timeout-seconds N       No-I/O timeout (default: 30)\n\
               --max-message-bytes N     Per-line limit (default: 1048576)\n\
               --max-suite-bytes N       Stream limit (default: 268435456)\n\
               --max-cases N             Message/case limit (default: 200000)",
        env!("CARGO_PKG_VERSION")
    );
}

pub(crate) fn run_command(options: &Options, command: CliCommand) -> ExitCode {
    match command {
        CliCommand::Validate { suite } => {
            match read_messages(suite.as_deref(), false, Envelope::ProtocolMessage, options) {
                Ok(messages) => {
                    eprintln!("validated {} message(s)", messages.len());
                    ExitCode::SUCCESS
                },
                Err(error) => protocol_exit(&error),
            }
        },
        CliCommand::List { suite } => match read_cases(suite.as_deref(), true, options) {
            Ok(cases) => {
                for case in cases {
                    println!("{}", case.id);
                }
                ExitCode::SUCCESS
            },
            Err(error) => protocol_exit(&error),
        },
        CliCommand::Run { engine, suite } => {
            let cases = match read_cases(suite.as_deref(), true, options) {
                Ok(cases) => cases,
                Err(error) => return protocol_exit(&error),
            };
            match run_engine(&engine, &cases, options) {
                Ok(0) => ExitCode::SUCCESS,
                Ok(differences) => {
                    eprintln!("{differences} conformance case(s) differed");
                    ExitCode::from(1)
                },
                Err(error) => protocol_exit(&error),
            }
        },
    }
}

fn protocol_exit(error: &RunnerError) -> ExitCode {
    eprintln!("jlreq-conformance: {error}");
    ExitCode::from(2)
}
