// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Owned asynchronous process I/O, cancelled before the engine is stopped and reaped.

mod pipes;

#[cfg(kani)]
mod kani_laws;

use std::{
    borrow::Cow,
    fmt,
    future::Future,
    io::{self, Cursor},
    process::ExitStatus,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    process::{Child, Command},
};

use crate::runner::{
    RunnerError,
    cli::Options,
    compare::Responses,
    suite::{Case, validate_envelope},
};
use crate::strict_json::parse_json;
use crate::transport::{LineBuffer, LineLimits, append_limited_line, decode_line};
use crate::{SPEC, STDERR_RETAIN_BYTES, WATCHDOG_TICK};

#[derive(Debug)]
pub(crate) struct StderrCapture {
    pub(crate) retained: Vec<u8>,
    pub(crate) discarded: usize,
}

pub(crate) fn run_engine(
    engine: &str,
    cases: &[Case],
    options: &Options,
) -> Result<usize, RunnerError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start engine I/O runtime: {error}"))?;
    runtime.block_on(async {
        let (mut child, pipes) =
            tokio::time::timeout(options.timeout, spawn_owned(Command::new(engine)))
                .await
                .map_err(|error| {
                    format!(
                        "engine pipe setup exceeded {} second(s): {error}",
                        options.timeout.as_secs()
                    )
                })?
                .map_err(|error| format!("could not start engine {engine:?}: {error}"))?;
        run_process(&mut child, pipes, cases, options).await
    })
}

async fn spawn_owned(command: Command) -> io::Result<(Child, pipes::Pipes)> {
    let mut prepared = pipes::prepare(command).await?;
    let child = prepared.command.spawn()?;
    prepared.finish(child).await
}

async fn run_process(
    child: &mut Child,
    pipes: pipes::Pipes,
    cases: &[Case],
    options: &Options,
) -> Result<usize, RunnerError> {
    let activity = Mutex::new(clock());
    let mut responses = Responses::new(cases);
    let mut captured = StderrCapture {
        retained: Vec::new(),
        discarded: 0,
    };
    let outcome = {
        let workers = Workers {
            writer: write_requests(pipes.stdin, cases, &activity),
            reader: read_responses(pipes.stdout, options, &mut responses, &activity),
            stderr: drain_stderr(pipes.stderr, &mut captured),
            child: child.wait(),
        };
        drive_io(workers, &activity, options.timeout).await
    };
    let status = match outcome {
        Ok(status) => status,
        Err(error) => {
            let message = with_cleanup(error.to_string(), stop_child(child).await);
            return Err(with_stderr(message, Some(&captured)).into());
        },
    };
    if !status.success() {
        return Err(with_stderr(format!("engine exited with {status}"), Some(&captured)).into());
    }
    if let Some(missing) = responses.missing() {
        return Err(with_stderr(missing, Some(&captured)).into());
    }
    Ok(responses.differences())
}

fn with_cleanup(failure: String, cleanup: io::Result<()>) -> String {
    match cleanup {
        Ok(()) => failure,
        Err(error) => format!("{failure}; could not stop engine: {error}"),
    }
}

struct Workers<W, R, E, C> {
    writer: W,
    reader: R,
    stderr: E,
    child: C,
}

async fn drive_io<W, R, E, C>(
    workers: Workers<W, R, E, C>,
    activity: &Mutex<Instant>,
    timeout: Duration,
) -> Result<ExitStatus, RunnerError>
where
    W: Future<Output = Result<(), RunnerError>>,
    R: Future<Output = Result<(), RunnerError>>,
    E: Future<Output = Result<(), RunnerError>>,
    C: Future<Output = io::Result<ExitStatus>>,
{
    let Workers {
        writer,
        reader,
        stderr,
        child,
    } = workers;
    tokio::pin!(writer, reader, stderr, child);
    let mut writer_done = false;
    let mut reader_done = false;
    let mut stderr_done = false;
    let mut status = None;
    while engine_work_pending(
        false,
        (writer_done, reader_done && stderr_done, status.is_some()),
    ) {
        let wait = watchdog_wait(activity, timeout).map_err(|stop| stop.to_string())?;
        tokio::select! {
            biased;
            result = &mut stderr, if !stderr_done => {
                result?;
                stderr_done = true;
            },
            result = &mut reader, if !reader_done => {
                result?;
                reader_done = true;
            },
            result = &mut writer, if !writer_done => {
                result?;
                writer_done = true;
            },
            result = &mut child, if status.is_none() => {
                status = Some(result.map_err(|error| format!("could not inspect engine status: {error}"))?);
            },
            () = tokio::time::sleep(wait) => {},
        }
    }
    status.ok_or_else(|| "engine completed without an exit status".into())
}

pub(crate) const fn engine_work_pending(failed: bool, progress: (bool, bool, bool)) -> bool {
    let (writer_done, reader_done, status_seen) = progress;
    !(failed || (writer_done && reader_done && status_seen))
}

async fn stop_child(child: &mut Child) -> io::Result<()> {
    let stopped = child.start_kill();
    let waited = child.wait().await;
    stopped?;
    waited.map(|_| ())
}

async fn write_requests(
    mut stdin: impl AsyncWrite + Unpin,
    cases: &[Case],
    activity: &Mutex<Instant>,
) -> Result<(), RunnerError> {
    for case in cases {
        let message = serde_json::json!({
            "protocol": case.protocol,
            "spec": SPEC,
            "id": case.id,
            "request": case.request,
        });
        let mut encoded = serde_json::to_vec(&message).map_err(|error| {
            format!(
                "engine stdin could not encode request {:?}: {error}",
                case.id
            )
        })?;
        encoded.push(b'\n');
        write_message(&mut stdin, &encoded).await.map_err(|error| {
            format!(
                "engine stdin could not write request {:?}: {error}",
                case.id
            )
        })?;
        stdin.flush().await.map_err(|error| {
            format!(
                "engine stdin could not flush request {:?}: {error}",
                case.id
            )
        })?;
        mark_activity(activity).map_err(|poisoned| poisoned.to_string())?;
        tokio::task::yield_now().await;
    }
    stdin
        .shutdown()
        .await
        .map_err(|error| format!("engine stdin could not finish requests: {error}"))?;
    Ok(())
}

async fn write_message(stdin: &mut (impl AsyncWrite + Unpin), mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        let written = stdin.write(bytes).await?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        bytes = bytes
            .get(written..)
            .ok_or_else(|| io::Error::other("engine stdin reported an invalid write length"))?;
        tokio::task::yield_now().await;
    }
    Ok(())
}

async fn read_responses(
    stdout: impl AsyncRead + Unpin,
    options: &Options,
    responses: &mut Responses<'_>,
    activity: &Mutex<Instant>,
) -> Result<(), RunnerError> {
    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();
    let mut total = 0_usize;
    let mut line_number = 0_usize;
    let mut response_count = 0_usize;
    let mut previous_total = 0_usize;
    let mut read_next = true;
    while read_next && read_line(&mut reader, &mut line, options, &mut total).await? {
        if total == previous_total {
            return Err("engine stdout reader made no progress".into());
        }
        read_next = crate::transport::has_line_feed(&line, previous_total, total);
        previous_total = total;
        line_number = line_number
            .checked_add(1)
            .ok_or("engine line count overflow")?;
        let Some(line) = decode_line(&line)
            .map_err(|error| format!("engine line {line_number} is not UTF-8: {error}"))?
        else {
            continue;
        };
        response_count = response_count
            .checked_add(1)
            .ok_or("engine response count overflow")?;
        if response_count > options.max_cases {
            return Err(format!(
                "engine stdout exceeds the {} response limit",
                options.max_cases
            )
            .into());
        }
        let value = parse_json(line)
            .map_err(|error| format!("engine line {line_number}: invalid JSON: {error}"))?;
        validate_envelope(&value, false)
            .map_err(|error| format!("engine line {line_number}: {error}"))?;
        mark_activity(activity).map_err(|poisoned| poisoned.to_string())?;
        responses.accept(&value, options.verbose)?;
    }
    Ok(())
}

async fn read_line<R: AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    line: &mut Vec<u8>,
    options: &Options,
    total: &mut usize,
) -> Result<bool, RunnerError> {
    line.clear();
    loop {
        let available = reader
            .fill_buf()
            .await
            .map_err(|error| format!("could not read engine stdout: {error}"))?;
        if available.is_empty() {
            return Ok(!line.is_empty());
        }
        let mut cursor = Cursor::new(available);
        append_limited_line(
            &mut cursor,
            LineBuffer { line, total },
            LineLimits {
                message_bytes: options.max_message_bytes,
                total_bytes: options.max_suite_bytes,
            },
            "engine stdout",
        )?;
        let consumed = usize::try_from(cursor.position())
            .map_err(|error| format!("engine stdout chunk length is not representable: {error}"))?;
        let complete = consumed
            .checked_sub(1)
            .and_then(|index| available.get(index))
            == Some(&b'\n');
        reader.consume(consumed);
        tokio::task::yield_now().await;
        if complete {
            return Ok(true);
        }
    }
}

/// Partition one read into a retained prefix and an exactly counted suffix.
fn stderr_accounting(retained: usize, discarded: usize, read: usize) -> Option<(usize, usize)> {
    let room = STDERR_RETAIN_BYTES.checked_sub(retained)?;
    let keep = read.min(room);
    Some((keep, discarded.checked_add(read.checked_sub(keep)?)?))
}

async fn drain_stderr(
    mut stderr: impl AsyncRead + Unpin,
    captured: &mut StderrCapture,
) -> Result<(), RunnerError> {
    let mut buffer = Box::new([0_u8; 8192]);
    loop {
        let read = stderr
            .read(&mut *buffer)
            .await
            .map_err(|error| format!("could not read engine stderr: {error}"))?;
        if read == 0 {
            return Ok(());
        }
        let (keep, discarded) =
            stderr_accounting(captured.retained.len(), captured.discarded, read)
                .ok_or("engine stderr byte count overflow")?;
        let prefix = buffer.get(..keep).ok_or("invalid stderr read length")?;
        captured.retained.extend_from_slice(prefix);
        captured.discarded = discarded;
        tokio::task::yield_now().await;
    }
}

/// A runner thread panicked while it held the watchdog's activity mark, and so poisoned the lock around it.
///
/// The mark is the one clock the no-progress watchdog judges an engine by: the stdin writer and the stdout reader move it after every line that crosses a pipe, and the watchdog reads how long ago that was.
/// A poisoned lock yields the mark to nobody, so from then on a live engine would look stalled and a stalled one would be judged by a clock nobody moves.
/// Whoever finds the lock poisoned therefore stops the run with this, rather than skipping the mark or guessing its age, and the run ends with exit status 2 and the message [`fmt::Display`] writes, which names the runner and not the engine as what failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActivityPoisoned;

impl From<PoisonError<MutexGuard<'_, Instant>>> for ActivityPoisoned {
    fn from(_: PoisonError<MutexGuard<'_, Instant>>) -> Self {
        Self
    }
}

impl fmt::Display for ActivityPoisoned {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "runner fault: a runner thread panicked while holding the watchdog's activity mark, \
             so the engine's progress can no longer be judged",
        )
    }
}

/// Why the no-progress watchdog ends a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WatchdogStop {
    /// Neither pipe moved for the whole of the timeout this holds.
    NoProgress(Duration),
    /// The activity mark is poisoned, so the watchdog can no longer tell whether either pipe moved.
    Poisoned(ActivityPoisoned),
}

impl From<ActivityPoisoned> for WatchdogStop {
    fn from(poisoned: ActivityPoisoned) -> Self {
        Self::Poisoned(poisoned)
    }
}

impl fmt::Display for WatchdogStop {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoProgress(timeout) => write!(
                formatter,
                "engine made no stdin/stdout progress for {} second(s)",
                timeout.as_secs()
            ),
            Self::Poisoned(poisoned) => fmt::Display::fmt(poisoned, formatter),
        }
    }
}

/// How long the watchdog may wait for the next event before it reads the activity mark again: one tick, or what is left of the timeout when that is less.
///
/// # Errors
///
/// [`WatchdogStop::NoProgress`] once the mark is a whole timeout old, and [`WatchdogStop::Poisoned`] once a panicking thread has poisoned it.
pub(crate) fn watchdog_wait(
    activity: &Mutex<Instant>,
    timeout: Duration,
) -> Result<Duration, WatchdogStop> {
    let idle = activity_elapsed(activity)?;
    let remaining = timeout
        .checked_sub(idle)
        .filter(|span| !span.is_zero())
        .ok_or(WatchdogStop::NoProgress(timeout))?;
    Ok(WATCHDOG_TICK.min(remaining))
}

/// Move the activity mark to now, as the stdin writer and the stdout reader do after every line.
///
/// # Errors
///
/// [`ActivityPoisoned`] when a panicking thread has poisoned the mark, which is then never moved again.
#[expect(
    clippy::disallowed_methods,
    reason = "The process watchdog uses monotonic time to enforce its deadline."
)]
pub(crate) fn clock() -> Instant {
    Instant::now()
}

pub(crate) fn mark_activity(activity: &Mutex<Instant>) -> Result<(), ActivityPoisoned> {
    *activity.lock()? = clock();
    Ok(())
}

/// How long ago the activity mark was last moved.
///
/// # Errors
///
/// [`ActivityPoisoned`] when a panicking thread has poisoned the mark, whose age is then unknown.
pub(crate) fn activity_elapsed(activity: &Mutex<Instant>) -> Result<Duration, ActivityPoisoned> {
    Ok(activity.lock()?.elapsed())
}

pub(crate) fn with_stderr(message: String, captured: Option<&StderrCapture>) -> String {
    let Some(captured) = captured else {
        return message;
    };
    if captured.retained.is_empty() && captured.discarded == 0 {
        return message;
    }
    let stderr = diagnostic_text(&captured.retained);
    if captured.discarded == 0 {
        format!("{message}; engine stderr: {}", stderr.trim_end())
    } else {
        format!(
            "{message}; engine stderr: {} [discarded {} byte(s)]",
            stderr.trim_end(),
            captured.discarded
        )
    }
}

fn diagnostic_text(bytes: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(
            bytes
                .iter()
                .flat_map(|byte| std::ascii::escape_default(*byte))
                .map(char::from)
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Options, Responses, StderrCapture, Workers, clock, drain_stderr, drive_io, read_responses,
        stop_child, write_requests,
    };
    use std::{
        io,
        sync::Mutex,
        time::{Duration, Instant},
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::process::Command;

    fn pipe_input(bytes: &[u8]) -> impl tokio::io::AsyncRead + Unpin + '_ {
        struct End(Option<()>);

        impl tokio::io::AsyncRead for End {
            fn poll_read(
                mut self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
                _: &mut tokio::io::ReadBuf<'_>,
            ) -> std::task::Poll<io::Result<()>> {
                std::task::Poll::Ready(
                    self.0
                        .take()
                        .ok_or_else(|| io::Error::other("read past the end of the pipe")),
                )
            }
        }

        bytes.chain(End(Some(())))
    }

    struct OutputPipe<'a> {
        unwritten: &'a mut [u8],
        stopped: bool,
    }

    impl tokio::io::AsyncWrite for OutputPipe<'_> {
        fn poll_write(
            mut self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
            bytes: &[u8],
        ) -> std::task::Poll<io::Result<usize>> {
            if self.stopped {
                return std::task::Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()));
            }
            self.stopped = self.unwritten.is_empty() && !bytes.is_empty();
            std::task::Poll::Ready(io::Write::write(&mut self.unwritten, bytes))
        }

        fn poll_flush(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<io::Result<()>> {
            std::task::Poll::Ready(Ok(()))
        }

        fn poll_shutdown(
            self: std::pin::Pin<&mut Self>,
            context: &mut std::task::Context<'_>,
        ) -> std::task::Poll<io::Result<()>> {
            self.poll_flush(context)
        }
    }

    #[test]
    fn a_zero_write_stops_a_partial_request() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime");
        let message = "日\n".as_bytes();
        let spare = message.len().checked_add(1).expect("one spare byte");
        for capacity in 0..=spare {
            let (prefix, rest) = message.split_at(capacity.min(message.len()));
            let mut buffer = vec![0; capacity];
            let mut pipe = OutputPipe {
                unwritten: &mut buffer,
                stopped: false,
            };
            let result = runtime.block_on(super::write_message(&mut pipe, message));
            if rest.is_empty() {
                result.expect("exact fit");
            } else {
                assert_eq!(
                    result.expect_err("short pipe").kind(),
                    io::ErrorKind::WriteZero
                );
                let error = runtime
                    .block_on(pipe.write(b"x"))
                    .expect_err("a second zero write hid the retry");
                assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
            }
            let (written, untouched) = buffer.split_at(prefix.len());
            assert_eq!(written, prefix);
            assert!(untouched.iter().all(|byte| *byte == 0));
        }
    }

    #[test]
    fn the_stderr_fixture_rejects_a_read_after_eof() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime");
        for input in [b"".as_slice(), b"x", b"\0\xff\n"] {
            let mut source = pipe_input(input);
            let mut captured = Vec::new();
            runtime
                .block_on(source.read_to_end(&mut captured))
                .expect("one EOF");
            assert_eq!(captured, input);
            let error = runtime
                .block_on(source.read(&mut [0]))
                .expect_err("second EOF");
            assert_eq!(error.kind(), io::ErrorKind::Other);
        }
    }

    #[test]
    fn excess_stderr_bytes_must_have_an_exact_count() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime");
        let mut captured = StderrCapture {
            retained: vec![b'a'; crate::STDERR_RETAIN_BYTES],
            discarded: usize::MAX - 1,
        };
        runtime
            .block_on(drain_stderr(pipe_input(b"x"), &mut captured))
            .expect("the last byte fits");
        assert_eq!(captured.discarded, usize::MAX);
        let failure = runtime
            .block_on(drain_stderr(pipe_input(b"y"), &mut captured))
            .expect_err("one more byte must fail");
        assert_eq!(failure.to_string(), "engine stderr byte count overflow");
        assert_eq!(captured.retained.len(), crate::STDERR_RETAIN_BYTES);
        assert_eq!(captured.discarded, usize::MAX);
    }

    #[test]
    fn the_response_reader_stops_on_the_first_empty_read() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime");
        for text in ["", " ", "\t\r", "\n", " \n "] {
            runtime
                .block_on(read_responses(
                    pipe_input(text.as_bytes()),
                    &Options::standard(),
                    &mut Responses::new(&[]),
                    &Mutex::new(clock()),
                ))
                .expect("blank stream");
        }
    }

    fn compare_pipe(cases: &[super::Case], input: &str) -> Result<usize, super::RunnerError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .map_err(|error| error.to_string())?;
        let mut answers = Responses::new(cases);
        runtime.block_on(read_responses(
            pipe_input(input.as_bytes()),
            &Options::standard(),
            &mut answers,
            &Mutex::new(clock()),
        ))?;
        if let Some(missing) = answers.missing() {
            return Err(missing.into());
        }
        Ok(answers.differences())
    }

    #[test]
    fn blank_lines_do_not_hide_missing_or_invalid_responses() {
        let mut lines = crate::BUILTIN_SUITE.lines();
        let first = lines.next().expect("first case");
        let second = lines.next().expect("second case");
        let suite = format!("\n{first}\n \t\r\n{second}");
        let cases = crate::runner::suite::parse_cases(&suite).expect("two cases");
        let [one, two] = cases.as_slice() else {
            panic!("each nonempty line must supply a case");
        };
        let reply = |case: &super::Case| {
            serde_json::json!({
                "spec": crate::SPEC, "protocol": case.protocol,
                "id": case.id, "response": case.expected
            })
        };
        let prefix = format!("\n{}\n \t\r\n", reply(two));
        let error =
            compare_pipe(&cases, &prefix).expect_err("the fixture accepted a missing answer");
        assert_eq!(
            error.to_string(),
            format!("engine omitted 1 response(s): {}", one.id)
        );
        let complete = format!("{prefix}{}", reply(one));
        assert_eq!(compare_pipe(&cases, &complete).expect("last reply"), 0);
        let reject = |suffix: &serde_json::Value, expected: &str| {
            let failure = compare_pipe(&cases, &format!("{prefix}{suffix}"))
                .expect_err("the last reply must be rejected");
            assert_eq!(failure.to_string(), expected, "{suffix}");
        };
        let mut changed = reply(one);
        let (version, response) = if one.protocol == crate::validation::PROTOCOL {
            (
                crate::validation::DOCUMENT_PROTOCOL,
                serde_json::json!({
                    "lines": [], "diagnostics": [], "grid": null, "spreads": []
                }),
            )
        } else {
            (
                crate::validation::PROTOCOL,
                serde_json::json!({"lines": [], "diagnostics": []}),
            )
        };
        changed["protocol"] = serde_json::json!(version);
        changed["response"] = response;
        reject(
            &changed,
            &format!("engine changed the protocol of response {:?}", one.id),
        );
        for (id, reason) in [
            (serde_json::Value::Null, "id must be a string"),
            (serde_json::json!(""), "id must not be empty"),
        ] {
            let mut invalid = reply(one);
            invalid["id"] = id;
            reject(&invalid, &format!("engine line 4: {reason}"));
        }
        let mut duplicate = reply(one);
        duplicate["expected"].clone_from(&one.expected);
        reject(
            &duplicate,
            "engine line 4: an engine response cannot contain expected",
        );
    }

    struct ReadyFlood {
        started: Instant,
    }

    impl tokio::io::AsyncRead for ReadyFlood {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buffer: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<io::Result<()>> {
            let budget = std::task::ready!(tokio::task::coop::poll_proceed(cx));
            if self.started.elapsed() < Duration::from_millis(200) {
                buffer.put_slice(b"x");
            }
            budget.made_progress();
            std::task::Poll::Ready(Ok(()))
        }
    }

    #[test]
    fn an_always_ready_reader_cannot_spend_every_actors_poll_budget() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts")
            .block_on(async {
                let started = clock();
                let activity = Mutex::new(started);
                let mut captured = StderrCapture {
                    retained: Vec::new(),
                    discarded: 0,
                };
                let outcome = drive_io(
                    Workers {
                        writer: async { Ok(()) },
                        reader: async { Ok(()) },
                        stderr: drain_stderr(ReadyFlood { started }, &mut captured),
                        child: std::future::pending(),
                    },
                    &activity,
                    Duration::from_millis(20),
                )
                .await;
                let elapsed = started.elapsed();
                assert!(
                    outcome
                        .expect_err("stderr does not count as protocol progress")
                        .to_string()
                        .contains("no stdin/stdout progress")
                );
                assert!(
                    elapsed < Duration::from_millis(100),
                    "stderr spent every actor's budget for {elapsed:?}"
                );
            });
    }

    #[test]
    #[ignore = "helper subprocess with a bounded continuous stderr flood"]
    fn ignored_child_floods_stderr_for_200ms() -> io::Result<()> {
        use std::io::Read as _;
        use std::io::Write as _;
        let mut stderr = io::stderr().lock();
        stderr.write_all(b"x")?;
        io::stdin().lock().read_exact(&mut [0])?;
        let started = clock();
        while started.elapsed() < Duration::from_millis(200) {
            stderr.write_all(&[b'x'; 8192])?;
        }
        Ok(())
    }

    #[test]
    fn continuous_stderr_cannot_starve_the_watchdog() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts")
            .block_on(async {
                let mut command = Command::new(std::env::current_exe()?);
                command.args([
                    "--ignored",
                    "--exact",
                    "runner::process::tests::ignored_child_floods_stderr_for_200ms",
                ]);
                let (mut child, mut held) = super::spawn_owned(command).await?;
                let mut ready = [0];
                held.stderr.read_exact(&mut ready).await?;
                held.stdin.write_all(b"x").await?;
                held.stdin.flush().await?;
                let mut captured = StderrCapture {
                    retained: ready.to_vec(),
                    discarded: 0,
                };
                let started = clock();
                let activity = Mutex::new(started);
                let outcome = drive_io(
                    Workers {
                        writer: async { Ok(()) },
                        reader: async { Ok(()) },
                        stderr: drain_stderr(held.stderr, &mut captured),
                        child: child.wait(),
                    },
                    &activity,
                    Duration::from_millis(20),
                )
                .await;
                let elapsed = started.elapsed();
                drop(held.stdin);
                drop(held.stdout);
                stop_child(&mut child).await?;
                assert!(
                    outcome
                        .expect_err("stderr does not count as protocol progress")
                        .to_string()
                        .contains("no stdin/stdout progress")
                );
                assert!(
                    elapsed < Duration::from_millis(100),
                    "stderr starved the watchdog for {elapsed:?}"
                );
                assert_ne!(captured.retained, Vec::<u8>::new());
                assert!(captured.retained.len() <= crate::STDERR_RETAIN_BYTES);
                Ok::<(), io::Error>(())
            })
            .expect("the owned fixture completes");
    }

    #[test]
    fn watchdog_cancels_a_blocked_stdin_writer_and_closes_its_pipe() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts")
            .block_on(async {
                let mut cases = crate::runner::suite::parse_cases(crate::BUILTIN_SUITE)
                    .expect("the built-in suite is valid");
                cases.truncate(1);
                let (input, mut peer) = tokio::io::duplex(1);
                let activity = Mutex::new(clock());
                let outcome = drive_io(
                    Workers {
                        writer: write_requests(input, &cases, &activity),
                        reader: async { Ok(()) },
                        stderr: async { Ok(()) },
                        child: async { Ok(std::process::ExitStatus::default()) },
                    },
                    &activity,
                    Duration::from_millis(20),
                )
                .await;
                assert!(
                    outcome
                        .expect_err("blocked writer times out")
                        .to_string()
                        .contains("no stdin/stdout progress")
                );
                let mut written = Vec::new();
                let read = tokio::time::timeout(
                    Duration::from_millis(200),
                    peer.read_to_end(&mut written),
                )
                .await;
                assert_eq!(read.expect("writer ownership was released")?, 1);
                Ok::<(), io::Error>(())
            })
            .expect("the owned fixture completes");
    }

    #[test]
    fn watchdog_cancels_a_partial_stdout_reader_after_child_exit() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts")
            .block_on(async {
                let (output, mut peer) = tokio::io::duplex(8);
                peer.write_all(b"{").await?;
                let activity = Mutex::new(clock());
                let mut responses = Responses::new(&[]);
                let options = Options::standard();
                let outcome = drive_io(
                    Workers {
                        writer: async { Ok(()) },
                        reader: read_responses(output, &options, &mut responses, &activity),
                        stderr: async { Ok(()) },
                        child: async { Ok(std::process::ExitStatus::default()) },
                    },
                    &activity,
                    Duration::from_millis(20),
                )
                .await;
                assert!(
                    outcome
                        .expect_err("partial reader times out")
                        .to_string()
                        .contains("no stdin/stdout progress")
                );
                assert!(
                    peer.write_all(b"}").await.is_err(),
                    "reader ownership was released"
                );
                Ok::<(), io::Error>(())
            })
            .expect("the owned fixture completes");
    }

    #[test]
    fn first_failure_preserves_partial_stderr_and_cancels_the_drainer() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts")
            .block_on(async {
                let (stderr, mut peer) = tokio::io::duplex(32);
                peer.write_all(b"before failure").await?;
                let activity = Mutex::new(clock());
                let mut captured = StderrCapture {
                    retained: Vec::new(),
                    discarded: 0,
                };
                let outcome = drive_io(
                    Workers {
                        writer: async { Err("synthetic writer failure".into()) },
                        reader: std::future::pending(),
                        stderr: drain_stderr(stderr, &mut captured),
                        child: std::future::pending(),
                    },
                    &activity,
                    Duration::from_millis(20),
                )
                .await;
                assert_eq!(outcome, Err("synthetic writer failure".into()));
                assert_eq!(captured.retained, b"before failure");
                assert!(
                    peer.write_all(b"after failure").await.is_err(),
                    "stderr ownership was released"
                );
                Ok::<(), io::Error>(())
            })
            .expect("the owned fixture completes");
    }

    #[test]
    #[ignore = "helper subprocess whose owner releases its input"]
    fn ignored_child_retains_stderr_until_release() -> io::Result<()> {
        io::copy(&mut io::stdin().lock(), &mut io::sink())?;
        Ok(())
    }

    #[test]
    fn retained_stderr_does_not_extend_cleanup_beyond_the_watchdog_timeout() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts")
            .block_on(async {
                let mut options = Options::standard();
                options.timeout = Duration::from_millis(20);
                let mut command = Command::new(std::env::current_exe()?);
                command.args([
                    "--ignored",
                    "--exact",
                    "runner::process::tests::ignored_child_retains_stderr_until_release",
                ]);
                let (mut child, held) = super::spawn_owned(command).await?;
                let mut captured = StderrCapture {
                    retained: Vec::new(),
                    discarded: 0,
                };
                let started = clock();
                let activity = Mutex::new(started);
                let checked = async {
                    let outcome = drive_io(
                        Workers {
                            writer: async { Ok(()) },
                            reader: async { Ok(()) },
                            stderr: drain_stderr(held.stderr, &mut captured),
                            child: child.wait(),
                        },
                        &activity,
                        options.timeout,
                    )
                    .await;
                    (outcome, started.elapsed())
                };
                let release = async {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    drop(held.stdin);
                };
                let ((outcome, elapsed), ()) = tokio::join!(checked, release);
                drop(held.stdout);
                stop_child(&mut child).await?;
                assert!(
                    outcome
                        .expect_err("retained stderr times out")
                        .to_string()
                        .contains("no stdin/stdout progress")
                );
                assert!(
                    elapsed < Duration::from_millis(200),
                    "cleanup waited {elapsed:?}"
                );
                assert_eq!(captured.retained, Vec::<u8>::new());
                assert!(child.try_wait()?.is_some(), "the helper is reaped");
                Ok::<(), io::Error>(())
            })
            .expect("the owned fixture completes");
    }

    #[test]
    fn stopping_an_unstarted_pipeline_kills_and_waits_for_the_child() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts")
            .block_on(async {
                let mut command = Command::new(std::env::current_exe()?);
                command.args([
                    "--ignored",
                    "--exact",
                    "runner::process::tests::ignored_child_retains_stderr_until_release",
                ]);
                let (mut child, held) = super::spawn_owned(command).await?;
                assert!(child.try_wait()?.is_none(), "the helper is still running");
                drop(held);
                stop_child(&mut child).await?;
                assert!(child.try_wait()?.is_some(), "the helper is reaped");
                Ok::<(), io::Error>(())
            })
            .expect("the owned fixture completes");
    }

    #[test]
    fn a_failed_cleanup_follows_the_failure_that_it_cleans_up() {
        let failure = || "engine line 2: invalid JSON".to_owned();
        assert_eq!(super::with_cleanup(failure(), Ok(())), failure());
        assert_eq!(
            super::with_cleanup(failure(), Err(io::Error::other("access is denied"))),
            "engine line 2: invalid JSON; could not stop engine: access is denied"
        );
    }

    const WRITER_LEASE: &str = "JLREQ_RUNNER_WRITER_LEASE";

    #[test]
    #[ignore = "helper subprocess that holds its inherited pipes until its lease ends"]
    fn ignored_writer_outlives_the_engine() -> io::Result<()> {
        #[expect(
            clippy::disallowed_methods,
            reason = "The helper reads its lease from the test that started the engine."
        )]
        let address = std::env::var(WRITER_LEASE).map_err(io::Error::other)?;
        let mut lease = std::net::TcpStream::connect(address)?;
        lease.set_read_timeout(Some(Duration::from_secs(10)))?;
        io::Write::write_all(&mut io::stderr().lock(), b"x")?;
        io::copy(&mut lease, &mut io::sink())?;
        Ok(())
    }

    #[test]
    #[ignore = "helper subprocess that waits for the writer it started on its own pipes"]
    fn ignored_engine_starts_a_writer() -> io::Result<()> {
        #[expect(
            clippy::disallowed_methods,
            reason = "The helper starts the writer that outlives it."
        )]
        let mut writer = std::process::Command::new(std::env::current_exe()?);
        let status = writer
            .args(["--ignored", "--exact"])
            .arg("runner::process::tests::ignored_writer_outlives_the_engine")
            .stdin(std::process::Stdio::null())
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(status.to_string()))
        }
    }

    /// Starts an engine that leaves a writer on its pipes.
    ///
    /// The writer reports on its pipe only after it has connected, so the returned lease has a connection to accept.
    async fn engine_with_a_writer() -> io::Result<(
        tokio::process::Child,
        super::pipes::Pipes,
        std::net::TcpListener,
    )> {
        let lease = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let mut command = Command::new(std::env::current_exe()?);
        command
            .args(["--ignored", "--exact"])
            .arg("runner::process::tests::ignored_engine_starts_a_writer")
            .env(WRITER_LEASE, lease.local_addr()?.to_string());
        let (child, mut held) = super::spawn_owned(command).await?;
        held.stderr.read_exact(&mut [0]).await?;
        Ok((child, held, lease))
    }

    fn end_the_lease_of_a_live_writer(lease: &std::net::TcpListener) {
        use std::io::Read as _;
        let (mut writer, _) = lease.accept().expect("the writer has connected");
        writer.set_nonblocking(true).expect("the lease is polled");
        let held = writer
            .read(&mut [0])
            .expect_err("the writer outlives the failed run");
        assert_eq!(held.kind(), io::ErrorKind::WouldBlock);
        writer.set_nonblocking(false).expect("the lease is awaited");
        writer
            .shutdown(std::net::Shutdown::Write)
            .expect("the lease ends");
        let ended = writer.read(&mut [0]).expect("the writer lets go");
        assert_eq!(ended, 0, "the writer ends with its lease");
    }

    #[test]
    fn a_surviving_writer_cannot_delay_a_protocol_failure() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts");
        let cases = crate::runner::suite::parse_cases(crate::BUILTIN_SUITE)
            .expect("the built-in suite is valid");
        let (outcome, lease) = runtime
            .block_on(async {
                let (mut child, held, lease) = engine_with_a_writer().await?;
                let options = Options::standard();
                let outcome = super::run_process(&mut child, held, &cases, &options).await;
                Ok::<_, io::Error>((outcome, lease))
            })
            .expect("the engine starts its writer");
        drop(runtime);
        let failure = outcome
            .expect_err("the test harness prints no protocol response")
            .to_string();
        assert!(failure.contains("engine line 2: invalid JSON"), "{failure}");
        end_the_lease_of_a_live_writer(&lease);
    }

    #[test]
    fn a_surviving_writer_cannot_delay_the_watchdog() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts");
        let cases = crate::runner::suite::parse_cases(crate::BUILTIN_SUITE)
            .expect("the built-in suite is valid");
        let (outcome, lease) = runtime
            .block_on(async {
                let (mut child, mut held, lease) = engine_with_a_writer().await?;
                let mut captured = StderrCapture {
                    retained: Vec::new(),
                    discarded: 0,
                };
                let activity = Mutex::new(clock());
                let mut silence = tokio::io::sink();
                let outcome = drive_io(
                    Workers {
                        writer: write_requests(held.stdin, &cases, &activity),
                        reader: async {
                            let copied = tokio::io::copy(&mut held.stdout, &mut silence).await;
                            copied.map(drop).map_err(|error| error.to_string().into())
                        },
                        stderr: drain_stderr(held.stderr, &mut captured),
                        child: child.wait(),
                    },
                    &activity,
                    Duration::from_millis(20),
                )
                .await;
                stop_child(&mut child).await?;
                Ok::<_, io::Error>((outcome, lease))
            })
            .expect("the engine starts its writer");
        drop(runtime);
        let failure = outcome
            .expect_err("the engine makes no progress")
            .to_string();
        assert!(failure.contains("no stdin/stdout progress"), "{failure}");
        end_the_lease_of_a_live_writer(&lease);
    }
}
