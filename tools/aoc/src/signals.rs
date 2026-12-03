//! Stopping what we started when we're interrupted.
//!
//! A native solution runs in a process group of its own (so a timeout can
//! kill everything it started), and a container outlives the `docker run`
//! client that started it. Neither is reached by Ctrl+C, which signals only
//! the terminal's foreground process group, or by a SIGTERM to `aoc` (an
//! editor's Stop button): `aoc` would exit and leave the solution running,
//! perhaps in an infinite loop, with nothing left to time it out.
//!
//! So everything [`crate::engine`] runs is registered here while it runs, and
//! on SIGINT, SIGTERM or SIGHUP it's all killed before `aoc` exits with the
//! usual 128 + signal status.

use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Something running that has to be stopped by hand.
pub enum Running {
    /// A process group, by its leader's pid.
    Group(u32),
    /// A container, by name, and the client process attached to it.
    Container {
        runtime: String,
        name: String,
        client: u32,
    },
}

static RUNNING: Mutex<Option<HashMap<u64, Running>>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(0);

/// Unregisters what it was registered for when dropped (it finished, or was
/// killed some other way, e.g. by the timeout).
pub struct Registered(u64);

impl Drop for Registered {
    fn drop(&mut self) {
        if let Ok(mut running) = RUNNING.lock()
            && let Some(map) = running.as_mut()
        {
            map.remove(&self.0);
        }
    }
}

pub fn register(what: Running) -> Registered {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(id, what);
    Registered(id)
}

fn kill(what: &Running) {
    match what {
        Running::Group(pid) => kill_pid(-(*pid as i64)),
        Running::Container {
            runtime,
            name,
            client,
        } => {
            let _ = Command::new(runtime)
                .args(["kill", name])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            kill_pid(*client as i64);
        }
    }
}

/// SIGKILL a process, or a process group when `pid` is negative.
fn kill_pid(pid: i64) {
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGKILL);
    }
    #[cfg(not(unix))]
    let _ = pid;
}

/// Kill everything registered.
fn kill_all() {
    let running = RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .unwrap_or_default();
    for what in running.values() {
        kill(what);
    }
}

/// Handle SIGINT, SIGTERM and SIGHUP from here on. Call it first thing in
/// `main`, before any thread starts: the signals are blocked in every thread
/// and taken by one that waits for them, which is simpler and safer than a
/// signal handler. Children don't inherit the block: `std::process::Command`
/// resets the signal mask of what it starts.
pub fn install() {
    #[cfg(unix)]
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            // One we were started ignoring stays ignored, as for any program:
            // a shell runs background jobs with SIGINT ignored, and `nohup`
            // ignores SIGHUP.
            let mut old: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(sig, std::ptr::null(), &mut old) == 0
                && old.sa_sigaction == libc::SIG_IGN
            {
                continue;
            }
            libc::sigaddset(&mut set, sig);
        }
        if libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) != 0 {
            return;
        }
        std::thread::spawn(move || {
            let mut sig: libc::c_int = 0;
            if libc::sigwait(&set, &mut sig) == 0 {
                kill_all();
                std::process::exit(128 + sig);
            }
        });
    }
}
