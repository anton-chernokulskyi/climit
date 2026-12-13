//! Bound both the direct child's runtime and the amount of output retained.
use anyhow::{ensure, Context, Result};
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use wait_timeout::ChildExt;

pub(super) fn run(mut cmd: Command, input: Stdio, ms: u64, limit: u64) -> Result<Vec<u8>> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let deadline = Instant::now() + Duration::from_millis(ms);
    let mut child = cmd
        .stdin(input)
        .stderr(Stdio::null())
        .stdout(if limit == 0 {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .spawn()?;
    let (send, recv) = std::sync::mpsc::channel();
    if let Some(pipe) = child.stdout.take() {
        let reader = std::thread::Builder::new().spawn(move || {
            let mut data = Vec::new();
            let result = pipe.take(limit + 1).read_to_end(&mut data).map(|_| data);
            let _ = send.send(result);
        });
        if let Err(e) = reader {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.into());
        }
    }
    let remaining = || deadline.saturating_duration_since(Instant::now());
    let Some(status) = child.wait_timeout(remaining())? else {
        let _ = child.kill();
        let _ = child.wait();
        anyhow::bail!("Child timed out after {ms} ms")
    };
    ensure!(status.success(), "Child exited with {status}");
    if limit == 0 {
        return Ok(vec![]);
    }
    let data = recv
        .recv_timeout(remaining())
        .context("Child output timed out")??;
    ensure!(data.len() as u64 <= limit, "Child exceeded output limit");
    Ok(data)
}
