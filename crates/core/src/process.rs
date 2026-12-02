//! Child process helpers: bounded tool invocations and interactive runs.

use std::io::{self, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Keeps console windows from flashing when the IDE starts a tool.
pub fn hide_console(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[derive(Debug)]
pub struct Captured {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a tool to completion, killing it after `timeout` or once `cancel` is set.
pub fn capture(
    command: &mut Command,
    input: Option<&str>,
    timeout: Duration,
    cancel: &AtomicBool,
) -> io::Result<Captured> {
    hide_console(command)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;

    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let text = text.to_owned();
        thread::spawn(move || {
            // A tool that exits early closes the pipe; its status reports why.
            let _ = stdin.write_all(text.as_bytes());
        });
    }
    let stdout = read_all(child.stdout.take());
    let stderr = read_all(child.stderr.take());

    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.load(Ordering::Relaxed) {
            child.kill()?;
            child.wait()?;
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        if started.elapsed() > timeout {
            child.kill()?;
            child.wait()?;
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("timed out after {} seconds", timeout.as_secs()),
            ));
        }
        thread::sleep(Duration::from_millis(20));
    };

    Ok(Captured {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

fn read_all<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum RunEvent {
    Output(String),
    /// Exit code, or `None` when the process was terminated without one.
    Exited(Option<i32>),
}

/// A running user program with a writable standard input.
pub struct RunningProgram {
    child: Arc<Mutex<Child>>,
    stdin: Option<ChildStdin>,
}

impl RunningProgram {
    pub fn start(mut command: Command) -> io::Result<(Self, Receiver<RunEvent>)> {
        hide_console(&mut command)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        // Bounded, so a program printing forever cannot exhaust memory.
        let (sender, receiver) = mpsc::sync_channel(256);
        let readers = [
            child.stdout.take().map(|pipe| stream(pipe, sender.clone())),
            child.stderr.take().map(|pipe| stream(pipe, sender.clone())),
        ];
        let stdin = child.stdin.take();
        let child = Arc::new(Mutex::new(child));

        let watched = Arc::clone(&child);
        thread::spawn(move || {
            let code = loop {
                match watched.lock().expect("child lock").try_wait() {
                    Ok(Some(status)) => break status.code(),
                    Ok(None) => {}
                    Err(_) => break None,
                }
                thread::sleep(Duration::from_millis(20));
            };
            for reader in readers.into_iter().flatten() {
                let _ = reader.join();
            }
            let _ = sender.send(RunEvent::Exited(code));
        });

        Ok((Self { child, stdin }, receiver))
    }

    pub fn send_line(&mut self, line: &str) -> io::Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "input is closed"))?;
        writeln!(stdin, "{line}")?;
        stdin.flush()
    }

    /// Sends end-of-file to the program.
    pub fn close_input(&mut self) {
        self.stdin = None;
    }

    pub fn stop(&mut self) {
        // Failing to kill means the program already finished.
        let _ = self.child.lock().expect("child lock").kill();
    }
}

impl Drop for RunningProgram {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Forwards a pipe as UTF-8 text, never splitting a multi-byte character.
fn stream<R: Read + Send + 'static>(
    mut pipe: R,
    sender: SyncSender<RunEvent>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut pending = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let read = match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            pending.extend_from_slice(&buffer[..read]);
            let complete = match std::str::from_utf8(&pending) {
                Ok(_) => pending.len(),
                Err(error) if error.error_len().is_none() => error.valid_up_to(),
                Err(_) => pending.len(),
            };
            let rest = pending.split_off(complete);
            let text = String::from_utf8_lossy(&pending).replace('\r', "");
            pending = rest;
            if sender.send(RunEvent::Output(text)).is_err() {
                return;
            }
        }
        if !pending.is_empty() {
            let _ = sender.send(RunEvent::Output(
                String::from_utf8_lossy(&pending).into_owned(),
            ));
        }
    })
}
