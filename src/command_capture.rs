//! Producer capture with either one shared pipe or two provenance-preserving
//! pipes. Drain before waiting, without a byte limit; EOF also covers inherited
//! writers that outlive the immediate producer.
use std::io::{Read, Write};
use std::process::{Command, Stdio};

pub struct Capture {
    pub raw: Vec<u8>,
    pub streams: Option<Streams>,
    pub code: i32,
    pub launch_error: Option<String>,
}

pub struct Streams {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Windows `cmd.exe /c <line>` re-parses its own command line: Rust's usual
/// `\"` escaping of embedded quotes is not understood by it and corrupts
/// quoted paths. Everything after `/c` (or `/k`) is therefore handed over as
/// a raw tail, exactly as the caller typed it.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_cmd_program(program: &std::path::Path) -> bool {
    program
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("cmd.exe") || s.eq_ignore_ascii_case("cmd"))
}

/// Index of the first `/c` or `/k` switch (case-insensitive), when present.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cmd_switch_index(args: &[String]) -> Option<usize> {
    args.iter()
        .position(|a| a.eq_ignore_ascii_case("/c") || a.eq_ignore_ascii_case("/k"))
}

/// Raw command line for the arguments following `/c`, rebuilt from `argv`.
/// Only a fallback: a Windows PowerShell 5.1 caller strips the inner quotes of
/// an argument before it reaches `argv`, so the real line is preferred.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cmd_raw_tail(tail: &[String]) -> String {
    tail.iter()
        .map(|a| {
            if !a.contains('"') && a.chars().any(char::is_whitespace) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whitespace-separated tokens of a raw Windows command line, with the byte
/// offset of the token start and end. Double quotes group but are kept.
#[cfg_attr(not(windows), allow(dead_code))]
fn raw_tokens(line: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        if c == '"' {
            quoted = !quoted;
            start.get_or_insert(i);
        } else if c.is_whitespace() && !quoted {
            if let Some(s) = start.take() {
                out.push((s, i));
            }
        } else {
            start.get_or_insert(i);
        }
    }
    if let Some(s) = start {
        out.push((s, line.len()));
    }
    out
}

#[cfg_attr(not(windows), allow(dead_code))]
fn squash(text: &str) -> String {
    text.chars()
        .filter(|c| *c != '"' && !c.is_whitespace())
        .collect()
}

/// The text `cmd.exe` must receive after `/c` or `/k`, as the user typed it.
/// `raw_line` is the real process command line (`GetCommandLineW`): it still
/// holds the inner quotes of `'dir /b "C:\x y"'` that PowerShell 5.1 drops
/// from `argv`. It is used only when it provably carries the same words as
/// `argv_tail` (quotes and blanks aside); otherwise the `argv` rebuild stays.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cmd_tail_line(raw_line: Option<&str>, argv_tail: &[String]) -> String {
    let fallback = || cmd_raw_tail(argv_tail);
    let Some(line) = raw_line else {
        return fallback();
    };
    let tokens = raw_tokens(line);
    let Some(sep) = tokens.iter().position(|&(s, e)| &line[s..e] == "--") else {
        return fallback();
    };
    let Some(sw) = tokens[sep + 1..]
        .iter()
        .position(|&(s, e)| matches!(&line[s..e].to_ascii_lowercase()[..], "/c" | "/k"))
    else {
        return fallback();
    };
    let Some(&(_, end)) = tokens.get(sep + 1 + sw) else {
        return fallback();
    };
    let tail = line[end..].trim_start();
    if tail.is_empty() || squash(tail) != squash(&argv_tail.concat()) {
        return fallback();
    }
    tail.to_string()
}

#[cfg(windows)]
fn process_command_line() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCommandLineW() -> *const u16;
    }
    // SAFETY: GetCommandLineW returns a NUL-terminated string owned by the
    // process for its whole lifetime; it is read once and copied.
    unsafe {
        let p = GetCommandLineW();
        if p.is_null() {
            return None;
        }
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16(std::slice::from_raw_parts(p, len)).ok()
    }
}

pub fn build_command(program: &std::path::Path, args: &[String]) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if is_cmd_program(program) {
            if let Some(i) = cmd_switch_index(args) {
                command.args(&args[..=i]);
                if i + 1 < args.len() {
                    let raw = process_command_line();
                    command.raw_arg(cmd_tail_line(raw.as_deref(), &args[i + 1..]));
                }
                return command;
            }
        }
    }
    command.args(args);
    command
}

fn spawn_producer(command: &mut Command) -> std::io::Result<std::process::Child> {
    // Install last: StrictExec snapshots argv and replaces the final exec,
    // after all caller configuration and any other pre_exec callbacks.
    configure_exec(command);
    command.spawn()
}

/// CreateProcessW can reject an existing image at MAX_PATH even when Rust's
/// filesystem calls found it. Normalize before adding the verbatim prefix:
/// Windows no longer interprets forward slashes or ".." under that prefix.
#[cfg(windows)]
fn windows_program_path(path: std::path::PathBuf) -> std::path::PathBuf {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};

    const MAX_PATH: usize = 260; // UTF-16 code units, including the terminator
    if path.as_os_str().encode_wide().nth(MAX_PATH - 1).is_none() {
        return path;
    }
    let Ok(absolute) = std::path::absolute(&path) else {
        return path;
    };
    let mut parts = absolute.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return path;
    };
    let mut extended = OsString::from(r"\\?\");
    match prefix.kind() {
        Prefix::Disk(_) => extended.push(prefix.as_os_str()),
        Prefix::UNC(server, share) => {
            extended.push(r"UNC\");
            extended.push(server);
            extended.push(r"\");
            extended.push(share);
        }
        _ => return path, // Already verbatim or a device path.
    }
    extended.push(parts.as_path());
    extended.into()
}

fn configured_producer(command: &[String]) -> anyhow::Result<(&str, Command, bool)> {
    let program = command
        .first()
        .ok_or_else(|| anyhow::anyhow!("missing producer"))?;
    let resolved = crate::resolve_command_path(program).unwrap_or_else(|| program.into());
    #[cfg(windows)]
    let resolved = windows_program_path(resolved);
    let grouped = crate::capture_interrupt::should_create_process_group();
    let waiting = if cfg!(unix) && grouped {
        crate::exec_wrappers::with_waiting_setsid(command)
    } else {
        std::borrow::Cow::Borrowed(command)
    };
    let mut producer = build_command(&resolved, &waiting[1..]);
    if grouped {
        crate::capture_interrupt::configure_process_group(&mut producer);
    }
    Ok((program, producer, grouped))
}

/// Launch without an implicit shell on Unix. On Linux, also arrange for the
/// producer to die with its parent.
/// Linux : l'enfant reçoit SIGKILL quand `lm-resizer` meurt, même par `kill -9`, au lieu de lui
/// survivre rattaché à un autre parent (`PR_SET_PDEATHSIG`). Le signal part à la mort du fil qui a
/// lancé l'enfant : chaque appelant attend l'enfant sur ce fil. Les petits-enfants ne sont pas
/// couverts (`sh -c 'sleep 40'` : `sh` meurt, `sleep` reste).
#[cfg(unix)]
fn configure_exec(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    #[cfg(target_os = "linux")]
    let parent = rustix::process::getpid();
    let image = StrictExec::prepare(command);
    // SAFETY: tout est préparé dans le parent. L'enfant ne fait que prctl, getppid et execv,
    // sans allocation ni verrou ; les erreurs sont des codes OS bruts.
    unsafe {
        command.pre_exec(move || {
            #[cfg(target_os = "linux")]
            {
                rustix::process::set_parent_process_death_signal(Some(
                    rustix::process::Signal::KILL,
                ))?;
                // Le parent est mort entre fork et prctl : le signal ne viendra plus.
                if rustix::process::getppid() != Some(parent) {
                    return Err(rustix::io::Errno::SRCH.into());
                }
            }
            match &image {
                Ok(image) => Err(image.exec()),
                Err(error) => Err((*error).into()),
            }
        });
    }
}

/// Apple's posix_spawnp and Unix execvp can run /bin/sh on ENOEXEC, even for
/// absolute paths. A pre_exec bypasses posix_spawnp and must never return Ok,
/// which would let Rust continue into execvp.
/// Replace that final exec with execv: the kernel accepts or rejects the image,
/// including shebangs and binfmt_misc, and an error never reaches execvp.
#[cfg(unix)]
struct StrictExec {
    program: std::ffi::CString,
    // Own the immutable buffers referenced by argv, including its argv[0].
    _args: Vec<std::ffi::CString>,
    argv: Vec<*const std::ffi::c_char>,
}

// SAFETY: argv points only into this object's owned CString buffers. Moving the
// object leaves those heap allocations stable; neither the buffers nor pointers
// are mutated or exposed. Concurrent exec calls only read them.
#[cfg(unix)]
unsafe impl Send for StrictExec {}
#[cfg(unix)]
unsafe impl Sync for StrictExec {}

#[cfg(unix)]
impl StrictExec {
    fn prepare(command: &Command) -> Result<Self, rustix::io::Errno> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let requested = command.get_program();
        let program = if requested.as_bytes().contains(&b'/') {
            std::path::PathBuf::from(requested)
        } else {
            // execv does not search PATH. Resolve here, never accidentally
            // executing a file in cwd when PATH did not select it.
            requested
                .to_str()
                .and_then(crate::resolve_command_path)
                .ok_or(rustix::io::Errno::NOENT)?
        };
        let program =
            CString::new(program.as_os_str().as_bytes()).map_err(|_| rustix::io::Errno::INVAL)?;
        let args: Vec<CString> = std::iter::once(requested)
            .chain(command.get_args())
            .map(|arg| CString::new(arg.as_bytes()).map_err(|_| rustix::io::Errno::INVAL))
            .collect::<Result<_, _>>()?;
        let argv = args
            .iter()
            .map(|arg| arg.as_ptr())
            .chain(std::iter::once(std::ptr::null()))
            .collect();
        Ok(Self {
            program,
            _args: args,
            argv,
        })
    }

    fn exec(&self) -> std::io::Error {
        extern "C" {
            fn execv(
                path: *const std::ffi::c_char,
                argv: *const *const std::ffi::c_char,
            ) -> std::ffi::c_int;
        }
        // SAFETY: path and argv are live, NUL-terminated and immutable. execv
        // is async-signal-safe and inherits our environment (capture commands
        // do not override it). Success never returns; failure sets errno.
        unsafe { execv(self.program.as_ptr(), self.argv.as_ptr()) };
        std::io::Error::last_os_error()
    }
}

#[cfg(not(unix))]
fn configure_exec(_command: &mut Command) {}

pub fn run(command: &[String]) -> anyhow::Result<Capture> {
    run_shared(command)
}

/// Capture stdout and stderr independently for the displayed view while the
/// raw tee receives the unlabelled chunks in the order observed by the two
/// drain workers. In JSON streaming mode both live channels go to stderr so
/// stdout remains available for the final machine-readable report.
pub fn run_separated(
    command: &[String],
    stream: bool,
    stdout_to_stderr: bool,
) -> anyhow::Result<Capture> {
    #[derive(Clone, Copy)]
    enum Channel {
        Stdout,
        Stderr,
    }

    fn drain<R: Read>(
        mut reader: R,
        channel: Channel,
        sender: std::sync::mpsc::Sender<(Channel, Vec<u8>)>,
    ) -> std::io::Result<()> {
        let mut chunk = [0u8; 8192];
        loop {
            let count = match reader.read(&mut chunk) {
                Ok(count) => count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if count == 0 {
                return Ok(());
            }
            if sender.send((channel, chunk[..count].to_vec())).is_err() {
                return Ok(());
            }
        }
    }

    let (program, mut producer, grouped) = configured_producer(command)?;
    producer
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let interrupt_guard = crate::capture_interrupt::relay_interruptions(grouped)
        .map_err(|error| anyhow::anyhow!("cannot install producer interruption relay: {error}"))?;
    let result = spawn_producer(&mut producer);
    drop(producer);
    let mut child = match result {
        Ok(child) => child,
        Err(error) => return Ok(launch_failure(program, &error)),
    };
    if let Err(error) = interrupt_guard.set_child(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(anyhow::anyhow!(
            "cannot register producer interruption relay: {error}"
        ));
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("failed to capture stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| anyhow::anyhow!("failed to capture stderr"))?;
    let mut tee = crate::capture_interrupt::DurableTee::create();
    let mut raw = Vec::new();
    let mut stdout_bytes = Vec::new();
    let mut stderr_bytes = Vec::new();
    let mut show_stdout = stream;
    let mut show_stderr = stream;

    let drained = std::thread::scope(|scope| -> anyhow::Result<()> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let stdout_worker = scope.spawn({
            let sender = sender.clone();
            move || drain(stdout, Channel::Stdout, sender)
        });
        let stderr_worker = scope.spawn({
            let sender = sender.clone();
            move || drain(stderr, Channel::Stderr, sender)
        });
        drop(sender);

        for (channel, chunk) in receiver {
            tee.append(&chunk);
            raw.extend_from_slice(&chunk);
            match channel {
                Channel::Stdout => {
                    stdout_bytes.extend_from_slice(&chunk);
                    if show_stdout {
                        let written = if stdout_to_stderr {
                            let mut output = std::io::stderr().lock();
                            output.write_all(&chunk).and_then(|()| output.flush())
                        } else {
                            let mut output = std::io::stdout().lock();
                            output.write_all(&chunk).and_then(|()| output.flush())
                        };
                        if written.is_err() {
                            show_stdout = false;
                        }
                    }
                }
                Channel::Stderr => {
                    stderr_bytes.extend_from_slice(&chunk);
                    if show_stderr {
                        let mut output = std::io::stderr().lock();
                        if output
                            .write_all(&chunk)
                            .and_then(|()| output.flush())
                            .is_err()
                        {
                            show_stderr = false;
                        }
                    }
                }
            }
        }

        stdout_worker
            .join()
            .map_err(|_| anyhow::anyhow!("stdout capture worker panicked"))??;
        stderr_worker
            .join()
            .map_err(|_| anyhow::anyhow!("stderr capture worker panicked"))??;
        Ok(())
    });
    if let Err(error) = drained {
        let _ = child.kill();
        let _ = child.wait();
        let _ = tee.finish(&raw);
        return Err(error);
    }

    let status = child.wait()?;
    let _ = tee.finish(&raw);
    Ok(Capture {
        raw,
        streams: Some(Streams {
            stdout: stdout_bytes,
            stderr: stderr_bytes,
        }),
        code: crate::child_exit_code(status),
        launch_error: None,
    })
}

fn run_shared(command: &[String]) -> anyhow::Result<Capture> {
    let (program, mut producer, grouped) = configured_producer(command)?;
    let (mut reader, writer) = std::io::pipe()?;
    producer
        .stdin(Stdio::inherit())
        .stdout(Stdio::from(writer.try_clone()?))
        .stderr(Stdio::from(writer));
    // Install before spawn so a signal cannot terminate lm-resizer in the
    // interval between creating the producer and registering the relay.
    let interrupt_guard = crate::capture_interrupt::relay_interruptions(grouped)
        .map_err(|error| anyhow::anyhow!("cannot install producer interruption relay: {error}"))?;
    let result = spawn_producer(&mut producer);
    // `Command` retains its configured Stdio handles after spawn. Close those
    // parent-side writer copies so EOF reflects the producer group exiting.
    drop(producer);
    match result {
        Ok(mut child) => {
            if let Err(error) = interrupt_guard.set_child(&child) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(anyhow::anyhow!(
                    "cannot register producer interruption relay: {error}"
                ));
            }
            let mut tee = crate::capture_interrupt::DurableTee::create();
            let mut raw = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let count = match reader.read(&mut chunk) {
                    Ok(count) => count,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(error) => {
                        // A broken capture pipe can otherwise leave a producer
                        // blocked forever. End it, reap it, and keep the
                        // incrementally flushed tee available for diagnosis.
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = tee.finish(&raw);
                        return Err(error.into());
                    }
                };
                if count == 0 {
                    break;
                }
                tee.append(&chunk[..count]);
                raw.extend_from_slice(&chunk[..count]);
            }
            let status = child.wait()?;
            let _ = tee.finish(&raw);
            Ok(Capture {
                raw,
                streams: None,
                code: crate::child_exit_code(status),
                launch_error: None,
            })
        }
        Err(error) => Ok(launch_failure(program, &error)),
    }
}

/// Message d'échec de lancement. Pour une commande introuvable, on nomme la
/// commande et on dit où elle a été cherchée, au lieu du seul « os error 2 »
/// qui laisse croire à un fichier d'lm-resizer manquant.
pub fn launch_failure(program: &str, error: &std::io::Error) -> Capture {
    #[cfg(windows)]
    let invalid_image = matches!(error.raw_os_error(), Some(193 | 216));
    #[cfg(unix)]
    let invalid_image = error.raw_os_error() == Some(8) // ENOEXEC
        // Darwin also has EBADEXEC, EBADARCH, ESHLIBVERS and EBADMACHO.
        || (cfg!(target_vendor = "apple") && matches!(error.raw_os_error(), Some(85..=88)));
    #[cfg(not(any(windows, unix)))]
    let invalid_image = false;
    Capture {
        raw: Vec::new(),
        streams: None,
        code: if error.kind() == std::io::ErrorKind::PermissionDenied || invalid_image {
            126
        } else {
            127
        },
        launch_error: Some(launch_error_message(program, error)),
    }
}

fn launch_error_message(program: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        format!(
            "lm-resizer: cannot execute {program}: command not found (nothing was run). Check the name or PATH.\n\
             lm-resizer: commande introuvable. Vérifiez le nom ou le PATH. Aucun programme lancé.\n"
        )
    } else {
        format!("lm-resizer: cannot execute {program}: {error}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_command_is_named_in_the_error() {
        let result = run(&v(&["lmr-commande-inexistante-4242"])).unwrap();
        assert_eq!(result.code, 127);
        let message = result.launch_error.unwrap();
        assert!(
            message.starts_with(
                "lm-resizer: cannot execute lmr-commande-inexistante-4242: command not found"
            ),
            "{message}"
        );
        assert!(!message.contains("os error"), "{message}");
    }

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn cmd_tail_keeps_embedded_quotes_verbatim() {
        let tail = v(&[r#"dir /b "C:\projet été avec espaces""#]);
        assert_eq!(cmd_raw_tail(&tail), tail[0]);
    }

    #[test]
    fn cmd_tail_quotes_bare_arguments_with_spaces_only() {
        assert_eq!(cmd_raw_tail(&v(&["dir", "a b", "/b"])), r#"dir "a b" /b"#);
    }

    fn raw(line: &str, tail: &[&str]) -> String {
        cmd_tail_line(Some(line), &v(tail))
    }

    #[test]
    fn single_argument_with_inner_quotes_powershell_51() {
        // PowerShell 5.1 hands over the quotes unescaped: argv is split at the
        // spaces of the path, the real line keeps the user's quotes.
        let line = r#"lm-resizer.exe exec -- cmd.exe /d /c "dir /b "C:\T\projet x y"""#;
        let argv = ["dir /b C:\\T\\projet", "x", "y"];
        assert_eq!(raw(line, &argv), r#""dir /b "C:\T\projet x y"""#);
        // The previous argv-only rebuild loses the quotes: it must differ.
        assert_ne!(cmd_raw_tail(&v(&argv)), raw(line, &argv));
    }

    #[test]
    fn separate_arguments_keep_their_quotes() {
        let line = r#"lm-resizer.exe exec -- cmd.exe /d /c dir /b "C:\x y""#;
        let argv = ["dir", "/b", "C:\\x y"];
        assert_eq!(raw(line, &argv), r#"dir /b "C:\x y""#);
    }

    #[test]
    fn options_before_separator_and_quoted_program() {
        let line = r#""C:\Program Files\lmr\lm-resizer.exe" exec --json -- cmd /C echo "a b""#;
        assert_eq!(raw(line, &["echo", "a b"]), r#"echo "a b""#);
    }

    #[test]
    fn unrelated_raw_line_falls_back_to_argv() {
        let line = "lm-resizer.exe hook --stdin";
        assert_eq!(raw(line, &["dir", "a b"]), r#"dir "a b""#);
        assert_eq!(cmd_tail_line(None, &v(&["echo", "x"])), "echo x");
        // Same switch but different words: the raw line is not trusted.
        let other = r#"lm-resizer.exe exec -- cmd /c something else"#;
        assert_eq!(raw(other, &["echo", "a b"]), r#"echo "a b""#);
    }

    #[test]
    fn cmd_detection() {
        assert!(is_cmd_program(std::path::Path::new("cmd.exe")));
        assert!(is_cmd_program(std::path::Path::new("CMD")));
        assert!(!is_cmd_program(std::path::Path::new("cmd.bat")));
        assert!(!is_cmd_program(std::path::Path::new("cmd.cmd")));
        assert!(!is_cmd_program(std::path::Path::new("cargo")));
        assert_eq!(cmd_switch_index(&v(&["/d", "/C", "x"])), Some(1));
        assert_eq!(cmd_switch_index(&v(&["/d", "x"])), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_program_paths_use_utf16_length_and_preserve_unc_roots() {
        let short = format!(r"C:\apps\{}.exe", "é".repeat(247));
        assert_eq!(
            windows_program_path(short.clone().into()),
            std::path::Path::new(&short)
        );
        let long = format!(r"C:\apps\{}🚀.exe", "é".repeat(246));
        assert_eq!(
            windows_program_path(long.clone().into()),
            std::path::PathBuf::from(format!(r"\\?\{long}"))
        );
        let name = "a".repeat(240);
        assert_eq!(
            windows_program_path(format!("C:/répertoire/sous-dossier/../suite/{name}.exe").into()),
            std::path::PathBuf::from(format!(r"\\?\C:\répertoire\suite\{name}.exe"))
        );
        let unc = format!(r"\\serveur\partage\dossier\{name}.exe");
        let extended =
            std::path::PathBuf::from(format!(r"\\?\UNC\serveur\partage\dossier\{name}.exe"));
        assert_eq!(windows_program_path(unc.into()), extended);
        assert_eq!(windows_program_path(extended.clone()), extended);
    }

    #[cfg(windows)]
    #[test]
    fn windows_process_command_line_is_available() {
        let line = process_command_line().expect("GetCommandLineW");
        assert!(!line.is_empty());
    }
}
