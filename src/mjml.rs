//! Official MJML 5 CLI discovery, one-shot compile, and `mjml -w`.
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

pub const TEMPLATE_SYNTAX: &str = r#"[{"prefix":"{{","suffix":"}}"},{"prefix":"[[","suffix":"]]"},{"prefix":"*|","suffix":"|*"},{"prefix":"{%","suffix":"%}"},{"prefix":"%%","suffix":"%%"},{"prefix":"<%","suffix":"%>"}]"#;

const COMPILE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum MjmlError {
    NotFound {
        root: PathBuf,
        searched: Vec<String>,
    },
    Compile {
        stderr: String,
    },
    Timeout,
    Io(std::io::Error),
}

impl std::fmt::Display for MjmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MjmlError::NotFound { root, searched } => {
                write!(f, "{}", not_found_message(root, searched))
            }
            MjmlError::Compile { stderr } => write!(f, "mjml compile failed:\n{stderr}"),
            MjmlError::Timeout => write!(f, "mjml compile timed out after 30s"),
            MjmlError::Io(e) => write!(f, "mjml io error: {e}"),
        }
    }
}

impl std::error::Error for MjmlError {}

pub fn not_found_message(root: &Path, searched: &[String]) -> String {
    let mut message = format!(
        "mjml CLI not found. Install the pin from this template:\n  cd {} && npm install\nLooked in:\n",
        quote_path(root)
    );
    for path in searched {
        message.push_str("  ");
        message.push_str(path);
        message.push('\n');
    }
    message
}

pub fn quote_path(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

pub fn mjml_on_path() -> bool {
    which_mjml().is_some()
}

/// Join `path` to the process cwd when it is relative. Call this before a child `current_dir`.
pub fn absolutize(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

pub fn discover_mjml(template_root: &Path) -> Result<PathBuf, MjmlError> {
    let local = template_root.join("node_modules").join(".bin").join("mjml");
    let mut searched = vec![local.display().to_string()];
    if local.is_file() {
        return Ok(local);
    }
    if let Some(on_path) = which_mjml() {
        return Ok(on_path);
    }
    searched.push("$PATH".to_string());
    Err(MjmlError::NotFound {
        root: template_root.to_path_buf(),
        searched,
    })
}

fn which_mjml() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join("mjml");
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        {
            let cmd = dir.join("mjml.cmd");
            if cmd.is_file() {
                return Some(cmd);
            }
        }
    }
    None
}

fn push_mjml_flags(cmd: &mut Command) {
    cmd.arg("--config.validationLevel")
        .arg("strict")
        .arg("--config.beautify")
        .arg("true")
        .arg("--config.keepComments")
        .arg("true")
        .arg("--config.sanitizeStyles")
        .arg("true")
        .arg("--config.allowMixedSyntax")
        .arg("true")
        .arg("--config.templateSyntax")
        .arg(TEMPLATE_SYNTAX);
}

pub struct CompileResult {
    pub html_bytes: u64,
}

pub fn compile_command(bin: &Path, cwd: &Path, input: &Path, output: &Path) -> Command {
    let mut cmd = Command::new(absolutize(bin));
    cmd.current_dir(absolutize(cwd))
        .arg(absolutize(input))
        .arg("-o")
        .arg(absolutize(output));
    push_mjml_flags(&mut cmd);
    cmd
}

pub fn compile_one_shot_captured(
    bin: &Path,
    cwd: &Path,
    input: &Path,
    output: &Path,
) -> Result<CompileResult, MjmlError> {
    let output = absolutize(output);
    let mut cmd = compile_command(bin, cwd, input, &output);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(MjmlError::Io)?;
    let pid = child.id();
    let stderr_pipe = child.stderr.take();
    let stderr_handle = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(pipe) = stderr_pipe {
            let _ = std::io::Read::read_to_string(&mut BufReader::new(pipe), &mut buf);
        }
        buf
    });
    match wait_with_timeout(&mut child, COMPILE_TIMEOUT).map_err(MjmlError::Io)? {
        None => {
            kill_group(pid);
            let _ = child.wait();
            let _ = stderr_handle.join();
            Err(MjmlError::Timeout)
        }
        Some(status) => {
            let stderr = stderr_handle.join().unwrap_or_default();
            if !status.success() {
                return Err(MjmlError::Compile { stderr });
            }
            let html_bytes = std::fs::metadata(output).map(|m| m.len()).unwrap_or(0);
            Ok(CompileResult { html_bytes })
        }
    }
}

fn wait_with_timeout(
    child: &mut Child,
    dur: Duration,
) -> std::io::Result<Option<std::process::ExitStatus>> {
    let start = Instant::now();
    loop {
        if let Some(st) = child.try_wait()? {
            return Ok(Some(st));
        }
        if start.elapsed() >= dur {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn kill_group(pid: u32) {
    #[cfg(unix)]
    unsafe {
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        const SIGTERM: i32 = 15;
        const SIGKILL: i32 = 9;
        let pg = -(pid as i32);
        let _ = kill(pg, SIGTERM);
        std::thread::sleep(Duration::from_millis(500));
        let _ = kill(pg, SIGKILL);
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}

pub struct MjmlWatch {
    child: Child,
    pid: u32,
    pub errors: Receiver<String>,
}

impl MjmlWatch {
    pub fn spawn(bin: &Path, cwd: &Path, input: &Path, output: &Path) -> Result<Self, MjmlError> {
        let mut cmd = Command::new(absolutize(bin));
        cmd.current_dir(absolutize(cwd))
            .arg("-w")
            .arg(absolutize(input))
            .arg("-o")
            .arg(absolutize(output))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        push_mjml_flags(&mut cmd);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn().map_err(MjmlError::Io)?;
        let pid = child.id();
        let stderr = child.stderr.take();
        let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
        std::thread::spawn(move || {
            let Some(pipe) = stderr else { return };
            let reader = BufReader::new(pipe);
            for line in reader.lines().map_while(Result::ok) {
                if line_looks_like_error(&line) {
                    let _ = tx.send(line);
                }
            }
        });
        Ok(Self {
            child,
            pid,
            errors: rx,
        })
    }
}

impl Drop for MjmlWatch {
    fn drop(&mut self) {
        kill_group(self.pid);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn line_looks_like_error(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    l.contains("error") || l.contains("validationerror")
}

/// Compile the snapshot MJML, then install the pair only when HTML is non-empty.
/// A failed compile or an empty file leaves `dest` untouched.
pub fn compile_and_install(
    bin: &Path,
    template_root: &Path,
    snapshot: &Path,
    dest: &Path,
) -> Result<u64, MjmlError> {
    let snapshot_mjml = snapshot.join("template.mjml");
    let snapshot_html = snapshot.join("template.html");
    compile_one_shot_captured(bin, template_root, &snapshot_mjml, &snapshot_html)?;
    install_export_pair(snapshot, dest).map_err(|stderr| MjmlError::Compile { stderr })
}

/// Copy a finished snapshot onto `template.mjml` and `template.html`.
/// An empty or missing HTML file leaves the destination pair untouched.
pub fn install_export_pair(snapshot: &Path, dest: &Path) -> Result<u64, String> {
    let mjml = snapshot.join("template.mjml");
    let html = snapshot.join("template.html");
    if !mjml.is_file() || !html.is_file() {
        return Err("compiled files are missing".into());
    }
    let html_bytes = std::fs::metadata(&html).map(|meta| meta.len()).unwrap_or(0);
    if html_bytes == 0 {
        return Err("compiled HTML is empty".into());
    }
    let mjml_tmp = dest.join(".template.mjml.partial");
    let html_tmp = dest.join(".template.html.partial");
    if let Err(err) = std::fs::copy(&mjml, &mjml_tmp) {
        let _ = std::fs::remove_file(&mjml_tmp);
        return Err(err.to_string());
    }
    if let Err(err) = std::fs::copy(&html, &html_tmp) {
        let _ = std::fs::remove_file(&mjml_tmp);
        let _ = std::fs::remove_file(&html_tmp);
        return Err(err.to_string());
    }
    if let Err(err) = std::fs::rename(&mjml_tmp, dest.join("template.mjml")) {
        let _ = std::fs::remove_file(&mjml_tmp);
        let _ = std::fs::remove_file(&html_tmp);
        return Err(err.to_string());
    }
    if let Err(err) = std::fs::rename(&html_tmp, dest.join("template.html")) {
        let _ = std::fs::remove_file(&html_tmp);
        return Err(err.to_string());
    }
    Ok(html_bytes)
}

pub fn gmail_clip_warning(html_bytes: u64) -> Option<String> {
    if html_bytes >= 100_000 {
        Some(format!(
            "Compiled HTML is {html_bytes} bytes. Gmail clips near 100KB."
        ))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("dd_emailforge_mjml_{}_{}", std::process::id(), n));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_fake_mjml(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, "#!/bin/sh\necho fake-mjml\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(path).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(path, perms).unwrap();
        }
    }

    #[test]
    fn discover_prefers_local_node_modules() {
        let dir = temp_dir();
        let local = dir.join("node_modules/.bin/mjml");
        write_fake_mjml(&local);
        let found = discover_mjml(&dir).unwrap();
        assert_eq!(found, local);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn discover_not_found_lists_searched() {
        let dir = temp_dir();
        match discover_mjml(&dir) {
            Err(MjmlError::NotFound { searched, .. }) => {
                assert!(
                    searched
                        .iter()
                        .any(|s| s.contains("node_modules/.bin/mjml"))
                );
                assert!(searched.iter().any(|s| s == "$PATH"));
            }
            other => panic!("expected NotFound, got {other:?}"),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn flags_do_not_include_allow_includes_or_dash_l() {
        // Lock the argv contract in a helper snapshot of the flag list.
        let mut cmd = Command::new("mjml");
        push_mjml_flags(&mut cmd);
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let joined = args.join(" ");
        assert!(joined.contains("validationLevel"));
        assert!(joined.contains("strict"));
        assert!(!joined.contains("allowIncludes"));
        assert!(!args.iter().any(|a| a == "-l"));
        assert!(joined.contains("allowMixedSyntax"));
        assert!(joined.contains("templateSyntax"));
    }

    #[test]
    #[ignore = "requires official mjml CLI"]
    fn mjml_strict_compiles_minimal() {
        let dir = temp_dir();
        let mjml_src = dir.join("template.mjml");
        fs::write(
            &mjml_src,
            "<mjml><mj-body><mj-section><mj-column><mj-text>Hi</mj-text></mj-column></mj-section></mj-body></mjml>\n",
        )
        .unwrap();
        let bin = discover_mjml(&dir).expect("mjml on PATH");
        let out = dir.join("template.html");
        compile_one_shot_captured(&bin, &dir, &mjml_src, &out).unwrap();
        let html = fs::read_to_string(&out).unwrap();
        assert!(html.to_ascii_lowercase().contains("<!doctype html") || html.contains("<html"));
        let _ = fs::remove_dir_all(&dir);
    }

    fn write_recording_mjml(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(
            path,
            "#!/bin/sh\nout=\nprev=\nfor arg in \"$@\"; do\n  if [ \"$prev\" = \"-o\" ]; then out=$arg; fi\n  prev=$arg\ndone\nprintf 'compiled\\n' > \"$out\"\nprintf '%s\\n' \"$PWD\" \"$@\" > \"$out.argv\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(path).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(path, perms).unwrap();
        }
    }

    fn assert_recorded(output: &Path, project: &Path) {
        let html = fs::read_to_string(output).unwrap();
        assert_eq!(html, "compiled\n");
        let argv = fs::read_to_string(output.with_extension("html.argv")).unwrap();
        let mut lines = argv.lines();
        let pwd = lines.next().unwrap();
        assert_eq!(Path::new(pwd), project);
        let args: Vec<_> = lines.collect();
        assert!(
            args.iter()
                .any(|arg| Path::new(arg) == project.join("template.mjml")),
            "{argv}"
        );
        assert!(args.iter().any(|arg| Path::new(arg) == output), "{argv}");
        assert!(
            !project.join("Spring Sale").exists(),
            "relative input was resolved inside the project"
        );
    }

    #[test]
    fn compile_command_absolutizes_without_spawning() {
        let cmd = compile_command(
            Path::new("node_modules/.bin/mjml"),
            Path::new("Spring Sale"),
            Path::new("Spring Sale/template.mjml"),
            Path::new("built/template.html"),
        );
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(
            cmd.get_current_dir(),
            Some(cwd.join("Spring Sale").as_path())
        );
        let program = cmd.get_program().to_string_lossy();
        assert!(program.ends_with("node_modules/.bin/mjml"), "{program}");
        assert!(Path::new(program.as_ref()).is_absolute());
        let args: Vec<_> = cmd
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args[0],
            cwd.join("Spring Sale/template.mjml").display().to_string()
        );
        assert_eq!(
            args[2],
            cwd.join("built/template.html").display().to_string()
        );
        assert!(args.iter().any(|arg| arg.contains("Spring Sale")));
        assert!(
            !args
                .iter()
                .any(|arg| arg.split_whitespace().count() > 1 && !arg.contains("Spring Sale"))
        );
    }

    #[test]
    fn fake_compilers_honor_parent_and_project_paths() {
        let cwd = std::env::current_dir().unwrap();
        let rel = PathBuf::from(format!("target/phase4-{}-Spring Sale", std::process::id()));
        let project = cwd.join(&rel);
        let _ = fs::remove_dir_all(&project);
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("template.mjml"), "<mjml/>\n").unwrap();
        let local = project.join("node_modules/.bin/mjml");
        let external = cwd.join(format!("target/phase4-{}-bin/mjml", std::process::id()));
        write_recording_mjml(&local);
        write_recording_mjml(&external);
        let parent_input = rel.join("template.mjml");
        let parent_output = rel.join("template.html");
        compile_one_shot_captured(&local, &rel, &parent_input, &parent_output).unwrap();
        assert_recorded(&project.join("template.html"), &project);
        let _ = fs::remove_file(project.join("template.html"));
        compile_one_shot_captured(&external, &rel, &parent_input, &parent_output).unwrap();
        assert_recorded(&project.join("template.html"), &project);
        let from_project = project.join("from-project.html");
        compile_one_shot_captured(
            &local,
            &project,
            &project.join("template.mjml"),
            &from_project,
        )
        .unwrap();
        assert_recorded(&from_project, &project);
        let _ = fs::remove_file(project.join("template.html"));
        let out_rel = PathBuf::from(format!(
            "target/phase4-{}-out/template.html",
            std::process::id()
        ));
        fs::create_dir_all(cwd.join(&out_rel).parent().unwrap()).unwrap();
        compile_one_shot_captured(&external, &rel, &parent_input, &out_rel).unwrap();
        assert_recorded(&cwd.join(&out_rel), &project);
        assert!(!project.join("template.html").exists());
        let _ = fs::remove_dir_all(&project);
        let _ = fs::remove_dir_all(external.parent().unwrap());
        let _ = fs::remove_dir_all(cwd.join(&out_rel).parent().unwrap());
    }

    #[test]
    fn missing_compiler_names_the_real_folder() {
        let message = not_found_message(Path::new("Spring Sale"), &["bin".into()]);
        assert!(message.contains("'Spring Sale'"), "{message}");
        assert!(!message.contains("<template-dir>"), "{message}");
    }

    #[test]
    fn failed_export_keeps_the_previous_pair() {
        let dir = temp_dir();
        let previous = "src=\"https://cdn.example.com/images/logo.png\"";
        fs::write(dir.join("template.mjml"), previous).unwrap();
        fs::write(
            dir.join("template.html"),
            format!("<html>{previous}</html>"),
        )
        .unwrap();
        let preview = dir.join(".preview");
        fs::create_dir_all(&preview).unwrap();
        fs::write(
            preview.join("template.mjml"),
            "src=\"http://127.0.0.1:9/images/logo.png\"",
        )
        .unwrap();
        let snapshot = temp_dir();
        fs::write(snapshot.join("template.mjml"), "loopback").unwrap();
        fs::write(snapshot.join("template.html"), "").unwrap();
        let err = install_export_pair(&snapshot, &dir).unwrap_err();
        assert!(err.contains("empty"), "{err}");
        let mjml = fs::read_to_string(dir.join("template.mjml")).unwrap();
        let html = fs::read_to_string(dir.join("template.html")).unwrap();
        assert_eq!(mjml, previous);
        assert!(html.contains(previous), "{html}");
        assert!(!html.contains("127.0.0.1"), "{html}");
        assert!(!mjml.contains("127.0.0.1"), "{mjml}");
        let preview_mjml = fs::read_to_string(preview.join("template.mjml")).unwrap();
        assert!(preview_mjml.contains("images/logo.png"), "{preview_mjml}");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&snapshot);
    }

    fn write_failing_mjml(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, "#!/bin/sh\necho fail >&2\nexit 1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(path).unwrap().permissions();
            perms.set_mode(0o755);
            fs::set_permissions(path, perms).unwrap();
        }
    }

    #[test]
    fn failed_compile_leaves_the_destination_pair() {
        let dir = temp_dir();
        fs::write(dir.join("template.mjml"), "previous-mjml").unwrap();
        fs::write(dir.join("template.html"), "previous-html").unwrap();
        let bin = dir.join("fail-mjml");
        write_failing_mjml(&bin);
        let snapshot = temp_dir();
        fs::write(snapshot.join("template.mjml"), "new-mjml").unwrap();
        let err = compile_and_install(&bin, &dir, &snapshot, &dir).unwrap_err();
        assert!(matches!(err, MjmlError::Compile { .. }), "{err}");
        assert_eq!(
            fs::read_to_string(dir.join("template.mjml")).unwrap(),
            "previous-mjml"
        );
        assert_eq!(
            fs::read_to_string(dir.join("template.html")).unwrap(),
            "previous-html"
        );
        assert!(!dir.join(".template.mjml.partial").exists());
        assert!(!dir.join(".template.html.partial").exists());
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&snapshot);
    }

    #[test]
    fn successful_compile_replaces_the_pair_together() {
        let dir = temp_dir();
        fs::write(dir.join("template.mjml"), "old-mjml").unwrap();
        fs::write(dir.join("template.html"), "old-html").unwrap();
        let bin = dir.join("ok-mjml");
        write_recording_mjml(&bin);
        let snapshot = temp_dir();
        fs::write(snapshot.join("template.mjml"), "fresh-mjml\n").unwrap();
        let bytes = compile_and_install(&bin, &dir, &snapshot, &dir).unwrap();
        assert!(bytes > 0);
        assert_eq!(
            fs::read_to_string(dir.join("template.mjml")).unwrap(),
            "fresh-mjml\n"
        );
        assert_eq!(
            fs::read_to_string(dir.join("template.html")).unwrap(),
            "compiled\n"
        );
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&snapshot);
    }
}
