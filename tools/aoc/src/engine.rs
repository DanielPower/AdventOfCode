//! Executing build/run commands, either inside the implementation's pinned
//! toolchain container or (with `--native`) directly on the host.

use crate::ctx::Ctx;
use crate::manifest::Impl;
use crate::model::Solution;
use crate::signals::{self, Running};
use anyhow::{Context, Result, bail};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use wait_timeout::ChildExt;

/// Where the extra CA bundle is mounted during builds.
const CA_PATH: &str = "/etc/ssl/certs/ca-certificates.crt";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Network allowed; source and cache writable.
    Build,
    /// No network; source and cache read-only.
    Run,
}

pub struct Exec<'a> {
    pub imp: &'a Impl,
    /// Toolchain image (ignored in native mode).
    pub image: &'a str,
    pub sol: Option<Solution>,
    pub template: &'a str,
    pub phase: Phase,
    pub stdin: Option<&'a [u8]>,
    pub timeout: Duration,
    /// Also copy the process's stderr to ours as it arrives (`aoc run`), so
    /// debug output from a long run shows while it runs. It's captured too.
    pub live_stderr: bool,
}

#[derive(Debug)]
pub enum Exit {
    Code(i32),
    Signal,
    TimedOut,
}

pub struct Outcome {
    pub exit: Exit,
    /// What the process printed, within limits: see [`Captured`].
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// Where output was left out of `stdout` / `stderr`, and how much.
    pub stdout_cut: Option<Cut>,
    pub stderr_cut: Option<Cut>,
    /// Wall-clock time, including container start-up.
    pub elapsed: Duration,
}

/// How much of each stream is kept: its first and its last bytes. A solution
/// printing in a loop until its timeout can write tens of GB (33 GB in ten
/// seconds, measured), which would otherwise all be held in memory and then
/// printed. The answer is the last non-empty line, so it's in the tail.
const KEEP_HEAD: usize = 1 << 20;
const KEEP_TAIL: usize = 1 << 20;

/// Output left out of a stream: `skipped` bytes after its first `at`.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    pub at: usize,
    pub skipped: u64,
}

/// A stream read to its end, keeping its first [`KEEP_HEAD`] and last
/// [`KEEP_TAIL`] bytes.
struct Captured {
    bytes: Vec<u8>,
    cut: Option<Cut>,
}

fn capture(mut pipe: impl Read, live: bool) -> Captured {
    let mut head = Vec::new();
    let mut tail: Vec<u8> = Vec::new();
    let mut skipped: u64 = 0;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = match pipe.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let mut chunk = &buf[..n];
        if live {
            let mut err = std::io::stderr().lock();
            let _ = err.write_all(chunk);
            let _ = err.flush();
        }
        if head.len() < KEEP_HEAD {
            let take = (KEEP_HEAD - head.len()).min(chunk.len());
            head.extend_from_slice(&chunk[..take]);
            chunk = &chunk[take..];
        }
        tail.extend_from_slice(chunk);
        // Drop from the front only now and then, so it's linear overall.
        if tail.len() > 2 * KEEP_TAIL {
            let drop = tail.len() - KEEP_TAIL;
            tail.drain(..drop);
            skipped += drop as u64;
        }
    }
    if tail.len() > KEEP_TAIL {
        let drop = tail.len() - KEEP_TAIL;
        tail.drain(..drop);
        skipped += drop as u64;
    }
    let at = head.len();
    head.extend_from_slice(&tail);
    Captured {
        bytes: head,
        cut: (skipped > 0).then_some(Cut { at, skipped }),
    }
}

/// Write a captured stream, saying where output was left out.
fn write_cut(w: &mut impl Write, bytes: &[u8], cut: Option<Cut>) -> std::io::Result<()> {
    let Some(Cut { at, skipped }) = cut else {
        return w.write_all(bytes);
    };
    let (head, tail) = bytes.split_at(at);
    w.write_all(head)?;
    if !head.ends_with(b"\n") {
        w.write_all(b"\n")?;
    }
    writeln!(w, "… {} of output not shown …", fmt_bytes(skipped))?;
    w.write_all(tail)
}

fn fmt_bytes(n: u64) -> String {
    match n {
        n if n >= 1 << 30 => format!("{:.1} GB", n as f64 / (1u64 << 30) as f64),
        n if n >= 1 << 20 => format!("{:.1} MB", n as f64 / (1u64 << 20) as f64),
        n => format!("{:.1} KB", n as f64 / 1024.0),
    }
}

impl Outcome {
    pub fn ok(&self) -> bool {
        matches!(self.exit, Exit::Code(0))
    }

    /// Print stdout as captured, with a note where output was left out.
    pub fn write_stdout(&self, w: &mut impl Write) -> std::io::Result<()> {
        write_cut(w, &self.stdout, self.stdout_cut)
    }

    pub fn stderr_tail(&self, n: usize) -> String {
        let s = String::from_utf8_lossy(&self.stderr);
        let lines: Vec<&str> = s.lines().collect();
        lines[lines.len().saturating_sub(n)..].join("\n")
    }

    pub fn describe(&self) -> String {
        match self.exit {
            Exit::Code(0) => "ok".into(),
            Exit::Code(c) => format!("exit code {c}"),
            Exit::Signal => "killed by a signal".into(),
            Exit::TimedOut => "timed out".into(),
        }
    }
}

pub struct Engine<'a> {
    pub ctx: &'a Ctx,
    pub native: bool,
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

impl Engine<'_> {
    /// Host directory mounted at /cache for an implementation.
    pub fn cache_dir(&self, imp: &Impl) -> Result<PathBuf> {
        let dir = self.ctx.cache_dir.join(format!("{}-{}", imp.year, imp.id));
        std::fs::create_dir_all(dir.join("home"))
            .with_context(|| format!("creating {}", dir.display()))?;
        Ok(dir)
    }

    pub fn exec(&self, job: &Exec) -> Result<Outcome> {
        if self.native {
            self.exec_native(job)
        } else {
            self.exec_container(job)
        }
    }

    fn env(&self, job: &Exec, cache: &str, src: &str) -> Vec<(String, String)> {
        let mut env = vec![
            ("HOME".to_string(), format!("{cache}/home")),
            ("AOC_YEAR".to_string(), job.imp.year.to_string()),
        ];
        if let Some(sol) = job.sol {
            env.push(("AOC_DAY".into(), sol.day.to_string()));
            env.push(("AOC_PART".into(), sol.part.to_string()));
        }
        for (k, v) in &job.imp.manifest.env {
            env.push((k.clone(), job.imp.expand(v, job.sol, cache, src)));
        }
        env
    }

    fn exec_native(&self, job: &Exec) -> Result<Outcome> {
        let cache = self.cache_dir(job.imp)?;
        let (cache, src) = (
            cache.to_string_lossy().into_owned(),
            job.imp.dir.to_string_lossy().into_owned(),
        );
        let script = job
            .imp
            .expand(job.template, job.sol, &sh_quote(&cache), &sh_quote(&src));
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(script)
            .current_dir(&job.imp.dir)
            .envs(self.env(job, &cache, &src));
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let start = Instant::now();
        let running = |child: &Child| Running::Group(child.id());
        let (exit, out, err) = drive(
            cmd,
            job.stdin,
            job.timeout,
            running,
            |child| {
                // Kill the whole process group, not just `sh`.
                let _ = Command::new("kill")
                    .args(["-KILL", "--", &format!("-{}", child.id())])
                    .status();
                let _ = child.kill();
            },
            job.live_stderr,
        )?;
        Ok(Outcome {
            exit,
            stdout: out.bytes,
            stderr: err.bytes,
            stdout_cut: out.cut,
            stderr_cut: err.cut,
            elapsed: start.elapsed(),
        })
    }

    fn exec_container(&self, job: &Exec) -> Result<Outcome> {
        let imp = job.imp;
        let cache = self.cache_dir(imp)?;
        let name = format!(
            "aoc-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let run = job.phase == Phase::Run;
        let mode = if run { ":ro,z" } else { ":z" };

        let mut args: Vec<String> = vec![
            "run".into(),
            "--rm".into(),
            "--name".into(),
            name.clone(),
            "--init".into(),
        ];
        if job.stdin.is_some() {
            args.push("-i".into());
        }
        if run {
            args.extend(
                [
                    "--network",
                    "none",
                    "--memory",
                    "8g",
                    "--pids-limit",
                    "1024",
                ]
                .map(String::from),
            );
        }
        if let Some(p) = &imp.manifest.platform {
            args.extend(["--platform".into(), p.clone()]);
        }
        args.extend(["-v".into(), format!("{}:/src{mode}", imp.dir.display())]);
        args.extend(["-v".into(), format!("{}:/cache{mode}", cache.display())]);
        args.extend(["-w".into(), "/src".into()]);
        if let Some(user) = host_user(&self.ctx.root) {
            args.extend(["--user".into(), user]);
        }
        let mut env = self.env(job, "/cache", "/src");
        if let (Phase::Build, Some(ca)) = (job.phase, &self.ctx.extra_ca) {
            args.extend(["-v".into(), format!("{}:{CA_PATH}:ro", ca.display())]);
            for var in [
                "SSL_CERT_FILE",
                "DENO_CERT",
                "NODE_EXTRA_CA_CERTS",
                "CARGO_HTTP_CAINFO",
                "REQUESTS_CA_BUNDLE",
                "PIP_CERT",
            ] {
                env.push((var.into(), CA_PATH.into()));
            }
        }
        for (k, v) in env {
            args.extend(["-e".into(), format!("{k}={v}")]);
        }
        // Bypass image entrypoints (some wrap commands or run their own init):
        // every command runs as `sh -c <command>`.
        args.extend(["--entrypoint".into(), "sh".into(), job.image.to_string()]);
        args.extend([
            "-c".into(),
            imp.expand(job.template, job.sol, "/cache", "/src"),
        ]);

        let rt = &self.ctx.runtime;
        let mut cmd = Command::new(rt);
        cmd.args(&args);
        let start = Instant::now();
        let running = |child: &Child| Running::Container {
            runtime: rt.to_string(),
            name: name.clone(),
            client: child.id(),
        };
        let (exit, out, err) = drive(
            cmd,
            job.stdin,
            job.timeout,
            running,
            |child| {
                // Killing the client does not stop the container; kill it by name.
                let _ = Command::new(rt)
                    .args(["kill", &name])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                let _ = child.kill();
            },
            job.live_stderr,
        )?;
        let elapsed = start.elapsed();
        if let Exit::Code(125) = exit {
            bail!(
                "{rt} could not start the container: {}",
                String::from_utf8_lossy(&err.bytes).trim()
            );
        }
        Ok(Outcome {
            exit,
            stdout: out.bytes,
            stderr: err.bytes,
            stdout_cut: out.cut,
            stderr_cut: err.cut,
            elapsed,
        })
    }

    /// Make sure the implementation's toolchain image is available; returns
    /// the image reference to run.
    pub fn prepare_image(&self, imp: &Impl) -> Result<String> {
        if self.native {
            return Ok(String::new());
        }
        let rt = &self.ctx.runtime;
        if let Some(image) = &imp.manifest.image {
            if !image.contains("@sha256:") {
                eprintln!(
                    "warning: {}: image {image:?} is not pinned by digest (run `aoc toolchain pin {}`)",
                    imp.name(),
                    imp.name()
                );
            }
            let present = Command::new(rt)
                .args(["image", "inspect", image])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()?
                .success();
            if !present {
                eprintln!("pulling {image}");
                let mut cmd = Command::new(rt);
                cmd.arg("pull");
                if let Some(p) = &imp.manifest.platform {
                    cmd.args(["--platform", p]);
                }
                let out = cmd
                    .arg(image)
                    .output()
                    .with_context(|| format!("running {rt} pull"))?;
                if !out.status.success() {
                    bail!(
                        "pulling {image} failed:\n{}",
                        String::from_utf8_lossy(&out.stderr).trim()
                    );
                }
            }
            return Ok(image.clone());
        }
        let dockerfile = imp
            .manifest
            .dockerfile
            .as_ref()
            .expect("validated in manifest");
        let tag = format!("aoc-toolchain/{}-{}", imp.year, imp.id.to_lowercase());
        // Rebuild only when the Dockerfile or a file it names changed, so
        // unchanged toolchains work offline and don't touch the registry.
        let key = dockerfile_key(&imp.dir, dockerfile)?;
        let current = Command::new(rt)
            .args([
                "image",
                "inspect",
                "--format",
                "{{index .Config.Labels \"aoc.toolchain-key\"}}",
                &tag,
            ])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        if current.as_deref() == Some(key.as_str()) {
            return Ok(tag);
        }
        eprintln!(
            "building toolchain image {tag} from {} (slow the first time)",
            self.ctx.rel(&imp.dir.join(dockerfile)).display()
        );
        let mut cmd = Command::new(rt);
        cmd.arg("build")
            .arg("-f")
            .arg(imp.dir.join(dockerfile))
            .args(["-t", &tag]);
        cmd.arg("--label").arg(format!("aoc.toolchain-key={key}"));
        if let Some(p) = &imp.manifest.platform {
            cmd.args(["--platform", p]);
        }
        if let Some(ca) = &self.ctx.extra_ca {
            cmd.arg("--secret")
                .arg(format!("id=extra-ca,src={}", ca.display()));
        }
        let out = cmd
            .arg(&imp.dir)
            .output()
            .with_context(|| format!("running {rt} build"))?;
        if !out.status.success() {
            let log = String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = log.lines().rev().take(40).collect();
            bail!(
                "building {tag} failed:\n{}",
                tail.into_iter().rev().collect::<Vec<_>>().join("\n")
            );
        }
        Ok(tag)
    }
}

/// On Linux, run containers as the owner of the checkout so files written to
/// bind mounts (build output, caches) are not owned by root. Docker Desktop on
/// macOS maps ownership itself.
fn host_user(root: &Path) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::metadata(root).ok()?;
        if meta.uid() != 0 {
            return Some(format!("{}:{}", meta.uid(), meta.gid()));
        }
    }
    let _ = root;
    None
}

/// Hash of a Dockerfile plus every file in its context that it mentions by
/// path (e.g. `COPY stack.yaml stack.yaml.lock ./`).
pub fn dockerfile_key(dir: &Path, dockerfile: &str) -> Result<String> {
    use sha2::{Digest, Sha256};
    let text = std::fs::read_to_string(dir.join(dockerfile))?;
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    let mut files: Vec<PathBuf> = ignore::WalkBuilder::new(dir)
        .require_git(false)
        .build()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .map(|e| e.into_path())
        .filter(|p| {
            p.strip_prefix(dir)
                .map(|rel| text.contains(&*rel.to_string_lossy().replace('\\', "/")))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    for f in files {
        h.update(
            f.strip_prefix(dir)
                .unwrap_or(&f)
                .to_string_lossy()
                .as_bytes(),
        );
        h.update(std::fs::read(&f)?);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Spawn `cmd`, feed stdin, drain stdout/stderr concurrently (so a chatty
/// process can't deadlock on a full pipe), and enforce the timeout. While it
/// runs, `running` says how to stop it if `aoc` is interrupted (see
/// [`signals`]).
fn drive(
    mut cmd: Command,
    stdin: Option<&[u8]>,
    timeout: Duration,
    running: impl FnOnce(&Child) -> Running,
    on_timeout: impl FnOnce(&mut Child),
    live_stderr: bool,
) -> Result<(Exit, Captured, Captured)> {
    cmd.stdin(if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .with_context(|| format!("starting {:?}", cmd.get_program()))?;
    let _registered = signals::register(running(&child));
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let in_pipe = child.stdin.take();
    std::thread::scope(|s| {
        if let (Some(mut pipe), Some(data)) = (in_pipe, stdin) {
            s.spawn(move || {
                // The process may exit without reading everything; that's fine.
                let _ = pipe.write_all(data);
            });
        }
        let out = s.spawn(move || capture(&mut out_pipe, false));
        let err = s.spawn(move || capture(&mut err_pipe, live_stderr));
        let exit = match child.wait_timeout(timeout)? {
            Some(status) => exit_of(status),
            None => {
                on_timeout(&mut child);
                child.wait()?;
                Exit::TimedOut
            }
        };
        Ok((exit, out.join().unwrap(), err.join().unwrap()))
    })
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn exit_of(status: ExitStatus) -> Exit {
    match status.code() {
        Some(c) => Exit::Code(c),
        None => Exit::Signal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_output_is_kept_whole() {
        let c = capture(&b"debug\n42\n"[..], false);
        assert_eq!(c.bytes, b"debug\n42\n");
        assert!(c.cut.is_none());
    }

    #[test]
    fn big_output_keeps_its_start_and_end() {
        let mut text = b"first line\n".to_vec();
        while text.len() < 5 * KEEP_HEAD {
            text.extend_from_slice(b"step 123456: visited=98765\n");
        }
        text.extend_from_slice(b"\n1234567\n");
        let c = capture(&text[..], false);
        let cut = c.cut.expect("something was left out");
        assert_eq!(cut.at, KEEP_HEAD);
        assert_eq!(c.bytes.len(), KEEP_HEAD + KEEP_TAIL);
        assert_eq!(cut.skipped as usize, text.len() - KEEP_HEAD - KEEP_TAIL);
        assert!(c.bytes.starts_with(b"first line\n"));
        // The answer is still the last line, so checking it works.
        assert!(crate::data::Expected::Answer("1234567".into()).matches(&c.bytes));

        let mut shown = Vec::new();
        write_cut(&mut shown, &c.bytes, c.cut).unwrap();
        let shown = String::from_utf8(shown).unwrap();
        assert!(
            shown.contains("of output not shown"),
            "{}",
            &shown[KEEP_HEAD - 50..KEEP_HEAD + 80]
        );
        assert!(shown.ends_with("\n1234567\n"));
    }
}
