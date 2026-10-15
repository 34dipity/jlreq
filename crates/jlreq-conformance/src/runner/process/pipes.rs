// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Child endpoints use synchronous handles while the runner owns cancellable asynchronous handles.
//! Windows cancellation disconnects pending writes; graceful shutdown first drains accepted writes.
//! Destructor disconnect errors cannot replace an active failure and do not prevent handle closure.

use std::{io, process::Stdio};

use tokio::process::{Child, Command};

#[cfg(not(windows))]
use tokio::process::{ChildStderr as Stderr, ChildStdin as Stdin, ChildStdout as Stdout};

#[cfg(windows)]
use std::{
    fs::{File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    pin::Pin,
    task::{Context, Poll, ready},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(windows)]
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
};

#[cfg(windows)]
type Stdin = Pipe;
#[cfg(windows)]
type Stdout = Pipe;
#[cfg(windows)]
type Stderr = Pipe;

#[derive(Debug)]
pub(super) struct Pipes {
    pub(super) stdin: Stdin,
    pub(super) stdout: Stdout,
    pub(super) stderr: Stderr,
}

#[derive(Debug)]
pub(super) struct Prepared {
    pub(super) command: Command,
    #[cfg(windows)]
    pub(super) pipes: Pipes,
}

#[cfg(not(windows))]
pub(super) fn prepare(mut command: Command) -> std::future::Ready<io::Result<Prepared>> {
    command
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    std::future::ready(Ok(Prepared { command }))
}

#[cfg(windows)]
pub(super) async fn prepare(mut command: Command) -> io::Result<Prepared> {
    let names = pipe_names()?;
    let (stdin, input) = pipe(&format!("{names}-stdin"), true).await?;
    let (stdout, output) = pipe(&format!("{names}-stdout"), false).await?;
    let (stderr, errors) = pipe(&format!("{names}-stderr"), false).await?;
    command
        .kill_on_drop(true)
        .stdin(Stdio::from(input))
        .stdout(Stdio::from(output))
        .stderr(Stdio::from(errors));
    Ok(Prepared {
        command,
        pipes: Pipes {
            stdin,
            stdout,
            stderr,
        },
    })
}

impl Prepared {
    #[cfg(not(windows))]
    pub(super) async fn finish(self, mut child: Child) -> io::Result<(Child, Pipes)> {
        drop(self.command);
        match (child.stdin.take(), child.stdout.take(), child.stderr.take()) {
            (Some(stdin), Some(stdout), Some(stderr)) => Ok((
                child,
                Pipes {
                    stdin,
                    stdout,
                    stderr,
                },
            )),
            _ => {
                child.kill().await?;
                Err(io::Error::other(
                    "engine pipes were unavailable after spawning",
                ))
            },
        }
    }

    #[cfg(windows)]
    pub(super) fn finish(self, child: Child) -> std::future::Ready<io::Result<(Child, Pipes)>> {
        std::future::ready(Ok((child, self.pipes)))
    }
}

#[cfg(windows)]
async fn pipe(name: &str, outbound: bool) -> io::Result<(Pipe, File)> {
    let pipe = create_pipe(name, outbound)?;
    let client = OpenOptions::new()
        .read(outbound)
        .write(!outbound)
        .security_qos_flags(0)
        .open(name)?;
    pipe.server.connect().await?;
    Ok((pipe, client))
}

#[cfg(windows)]
fn pipe_names() -> io::Result<String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    Ok(format!(
        r"\\.\pipe\jlreq-conformance-{}-{nonce}",
        std::process::id()
    ))
}

#[cfg(windows)]
fn create_pipe(name: &str, outbound: bool) -> io::Result<Pipe> {
    let server = ServerOptions::new()
        .access_inbound(!outbound)
        .access_outbound(outbound)
        .first_pipe_instance(true)
        .max_instances(1)
        .reject_remote_clients(true)
        .create(name)?;
    Ok(Pipe {
        server,
        graceful: false,
    })
}

#[cfg(windows)]
#[derive(Debug)]
pub(super) struct Pipe {
    server: NamedPipeServer,
    graceful: bool,
}

#[cfg(windows)]
impl Drop for Pipe {
    fn drop(&mut self) {
        if !self.graceful {
            if let Err(unreportable_disconnect) = self.server.disconnect() {
                drop(unreportable_disconnect);
            }
        }
    }
}

#[cfg(windows)]
impl AsyncRead for Pipe {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().server).poll_read(cx, buffer)
    }
}

#[cfg(windows)]
impl AsyncWrite for Pipe {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<io::Result<usize>> {
        let pipe = self.get_mut();
        if pipe.graceful {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "engine stdin is closed",
            )));
        }
        Pin::new(&mut pipe.server).poll_write(cx, buffer)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        loop {
            ready!(self.server.poll_write_ready(cx))?;
            match self.server.try_write(&[]) {
                Ok(_) => return Poll::Ready(Ok(())),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {},
                Err(error) => return Poll::Ready(Err(error)),
            }
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if !self.graceful {
            ready!(self.as_mut().poll_flush(cx))?;
            self.graceful = true;
        }
        Poll::Ready(Ok(()))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::{io, time::Duration};

    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::windows::named_pipe::ClientOptions,
    };

    use super::{create_pipe, pipe_names};

    #[test]
    fn cancelled_pending_write_disconnects_the_live_client() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the test runtime starts");
        runtime
            .block_on(async {
                tokio::time::timeout(Duration::from_secs(2), async {
                    let name = pipe_names()?;
                    let mut server = create_pipe(&name, true)?;
                    let mut client = ClientOptions::new()
                        .read(true)
                        .write(false)
                        .security_qos_flags(0)
                        .open(name)?;
                    server.server.connect().await?;
                    server.write_all(&vec![b'x'; 1_048_576]).await?;
                    assert!(
                        tokio::time::timeout(Duration::from_millis(20), server.flush())
                            .await
                            .is_err()
                    );
                    drop(server);
                    let mut received = Vec::new();
                    let outcome = tokio::time::timeout(
                        Duration::from_secs(1),
                        client.read_to_end(&mut received),
                    )
                    .await
                    .expect("client observes cancellation without waiting for another owner");
                    assert!(
                        outcome.is_err() || received.len() < 1_048_576,
                        "cancellation drained every pending byte instead of disconnecting"
                    );
                    Ok::<(), io::Error>(())
                })
                .await
                .expect("the asynchronous fixture remains bounded")
            })
            .expect("the owned pipe fixture completes");
    }
}
