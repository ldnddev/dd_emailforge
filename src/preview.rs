//! Loopback preview wrapper (subject/preheader chrome + 600/320 iframes).
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::mjml::MjmlWatch;

#[derive(Debug, Clone, Serialize)]
pub struct PreviewMeta {
    pub subject: String,
    pub preheader: String,
}

/// Shared preview lifecycle. Dropping the session stops the listener.
#[derive(Clone)]
pub struct PreviewControl {
    inner: Arc<PreviewInner>,
}

struct PreviewInner {
    stop: AtomicBool,
    /// Build the watcher is currently producing. Starts at 1.
    generation: AtomicU64,
    /// Generation whose compile reported an error. Zero means none.
    failed_at: AtomicU64,
}

impl PreviewControl {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(PreviewInner {
                stop: AtomicBool::new(false),
                generation: AtomicU64::new(1),
                failed_at: AtomicU64::new(0),
            }),
        }
    }

    pub fn note_compiling(&self) {
        self.inner.generation.fetch_add(1, Ordering::SeqCst);
    }

    pub fn note_failed(&self) {
        let generation = self.inner.generation.load(Ordering::SeqCst);
        self.inner.failed_at.store(generation, Ordering::SeqCst);
    }

    pub fn request_stop(&self) {
        self.inner.stop.store(true, Ordering::SeqCst);
    }

    fn stop_requested(&self) -> bool {
        self.inner.stop.load(Ordering::SeqCst)
    }

    fn generation(&self) -> u64 {
        self.inner.generation.load(Ordering::SeqCst)
    }

    fn failed_at(&self) -> u64 {
        self.inner.failed_at.load(Ordering::SeqCst)
    }
}

pub struct PreviewSession {
    join: Option<JoinHandle<()>>,
    pub watch: Option<MjmlWatch>,
    pub port: u16,
    pub meta: Arc<Mutex<PreviewMeta>>,
    control: PreviewControl,
}

impl Drop for PreviewSession {
    fn drop(&mut self) {
        self.control.request_stop();
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

struct HttpState {
    template_root: PathBuf,
    compiled: PathBuf,
    meta: Arc<Mutex<PreviewMeta>>,
    control: PreviewControl,
    observed: Mutex<ObservedRev>,
}

struct ObservedRev {
    /// Last good compiled fingerprint. Kept while a newer build is in flight.
    good: Option<String>,
    ready_generation: u64,
}

pub fn start_http(
    template_root: PathBuf,
    compiled: PathBuf,
    meta: Arc<Mutex<PreviewMeta>>,
    control: PreviewControl,
    bind: &str,
) -> std::io::Result<(u16, JoinHandle<()>)> {
    let listener = TcpListener::bind(bind)?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let state = Arc::new(HttpState {
        template_root,
        compiled,
        meta,
        control,
        observed: Mutex::new(ObservedRev {
            good: None,
            ready_generation: 0,
        }),
    });
    let handle = std::thread::spawn(move || {
        while !state.control.stop_requested() {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let state = Arc::clone(&state);
                    std::thread::spawn(move || {
                        let _ = handle_client(stream, &state);
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    });
    Ok((port, handle))
}

impl PreviewSession {
    pub fn start_tui(
        template_root: PathBuf,
        compiled: PathBuf,
        meta: PreviewMeta,
        watch: Option<MjmlWatch>,
    ) -> std::io::Result<Self> {
        let meta = Arc::new(Mutex::new(meta));
        let control = PreviewControl::new();
        let (port, join) = start_http(
            template_root,
            compiled,
            Arc::clone(&meta),
            control.clone(),
            "127.0.0.1:0",
        )?;
        Ok(Self {
            join: Some(join),
            watch,
            port,
            meta,
            control,
        })
    }

    pub fn note_compiling(&self) {
        self.control.note_compiling();
    }

    pub fn note_failed(&self) {
        self.control.note_failed();
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }
}

const CSP_WRAPPER: &str = "default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self'; frame-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const CSP_COMPILED: &str = "default-src 'none'; img-src 'self' https: data:; style-src 'unsafe-inline'; font-src https://fonts.gstatic.com https://fonts.googleapis.com data:; base-uri 'none'; form-action 'none'; frame-ancestors 'self'";
const CSP_ASSET: &str = "default-src 'none'; script-src 'none'; style-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const CSP_DATA: &str = "default-src 'none'; frame-ancestors 'none'";

fn handle_client(mut stream: TcpStream, state: &HttpState) -> std::io::Result<()> {
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf)?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    if !host_is_loopback(&req) {
        return write_response(
            &mut stream,
            "400 Bad Request",
            b"Bad Request",
            "text/plain; charset=utf-8",
            CSP_DATA,
        );
    }
    let Some(path) = parse_path(&req).and_then(percent_decode) else {
        return write_response(
            &mut stream,
            "400 Bad Request",
            b"Bad Request",
            "text/plain; charset=utf-8",
            CSP_DATA,
        );
    };
    let (status, body, ctype, csp) = route(&path, state);
    write_response(&mut stream, status, &body, ctype, csp)
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    body: &[u8],
    ctype: &str,
    csp: &str,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: {csp}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    Ok(())
}

/// HTTP/1.1 Host must be the loopback name the server bound. A foreign Host is
/// how a DNS-rebinding page reads a predictable preview port from the browser.
fn host_is_loopback(req: &str) -> bool {
    let mut saw = false;
    for line in req.lines().skip(1) {
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if !name.eq_ignore_ascii_case("host") {
            continue;
        }
        saw = true;
        let host = value.trim();
        let hostname = host.split(':').next().unwrap_or(host).trim();
        if hostname != "127.0.0.1" && !hostname.eq_ignore_ascii_case("localhost") {
            return false;
        }
    }
    saw
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_nibble(bytes[i + 1])?;
            let lo = hex_nibble(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    if out.contains(&0) {
        return None;
    }
    String::from_utf8(out).ok()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_path(req: &str) -> Option<&str> {
    let line = req.lines().next()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    if method != "GET" && method != "HEAD" {
        return None;
    }
    let target = parts.next()?;
    Some(target.split('?').next().unwrap_or(target))
}

fn route(path: &str, state: &HttpState) -> (&'static str, Vec<u8>, &'static str, &'static str) {
    if path.components_parent() {
        return not_found();
    }
    match path {
        "/" => {
            let meta = state.meta.lock().map(|g| g.clone()).unwrap_or(PreviewMeta {
                subject: String::new(),
                preheader: String::new(),
            });
            (
                "200 OK",
                wrapper_html(&meta).into_bytes(),
                "text/html; charset=utf-8",
                CSP_WRAPPER,
            )
        }
        "/compiled.html" => match load_compiled(state) {
            CompiledFile::Html(bytes) => {
                ("200 OK", bytes, "text/html; charset=utf-8", CSP_COMPILED)
            }
            CompiledFile::Missing => (
                "200 OK",
                b"<!doctype html><title>compiling</title><p>compiling...</p>".to_vec(),
                "text/html; charset=utf-8",
                CSP_COMPILED,
            ),
            CompiledFile::Denied => not_found(),
        },
        "/__rev" => {
            let body =
                serde_json::to_vec(&revision_snapshot(state)).unwrap_or_else(|_| b"{}".to_vec());
            ("200 OK", body, "application/json", CSP_DATA)
        }
        "/__meta" => {
            let meta = state.meta.lock().map(|g| g.clone()).unwrap_or(PreviewMeta {
                subject: String::new(),
                preheader: String::new(),
            });
            let json = serde_json::to_string(&meta).unwrap_or_else(|_| "{}".into());
            ("200 OK", json.into_bytes(), "application/json", CSP_DATA)
        }
        p if p.starts_with("/images/") => serve_image(&state.template_root, p),
        _ => not_found(),
    }
}

enum CompiledFile {
    Html(Vec<u8>),
    /// `mjml -w` has not written the file yet.
    Missing,
    /// The path exists but resolves outside `.preview/` (symlink escape).
    Denied,
}

fn load_compiled(state: &HttpState) -> CompiledFile {
    let Some(path) = resolved_compiled(state) else {
        return if std::fs::symlink_metadata(&state.compiled).is_err() {
            CompiledFile::Missing
        } else {
            CompiledFile::Denied
        };
    };
    match std::fs::read(path) {
        Ok(bytes) if !bytes.is_empty() => CompiledFile::Html(bytes),
        _ => CompiledFile::Missing,
    }
}

#[derive(Serialize)]
struct RevisionSnapshot {
    rev: Option<String>,
    failed: bool,
    compiling: bool,
}

/// Nanosecond mtime, length, and a content hash. Two writes in the same second
/// differ when the bytes differ, even if the filesystem clock is coarse.
fn compiled_fingerprint(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let nanos = std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some(format!("{nanos:x}-{:x}-{:x}", bytes.len(), fnv64(&bytes)))
}

fn fnv64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn revision_snapshot(state: &HttpState) -> RevisionSnapshot {
    let current = resolved_compiled(state).and_then(|path| compiled_fingerprint(&path));
    let generation = state.control.generation();
    let failed = state.control.failed_at() == generation && generation != 0;
    let mut observed = state.observed.lock().unwrap_or_else(|err| err.into_inner());
    if let Some(fingerprint) = current.clone() {
        if !failed && observed.good.as_deref() != Some(fingerprint.as_str()) {
            observed.good = Some(fingerprint);
            observed.ready_generation = generation;
        }
    }
    let compiling = observed.ready_generation != generation && !failed;
    RevisionSnapshot {
        rev: observed.good.clone(),
        failed,
        compiling,
    }
}

/// The wrapper reloads a frame on the first ready revision and on each later
/// change. A failed build keeps the revision already on screen.
pub fn should_reload_frame(last_rev: Option<&str>, rev: Option<&str>, failed: bool) -> bool {
    !failed && rev.is_some() && rev != last_rev
}

/// Compiled HTML must be a real file under `{template}/.preview`.
fn resolved_compiled(state: &HttpState) -> Option<PathBuf> {
    let preview_dir = state.template_root.join(".preview");
    let preview_root = crate::paths::resolved_path_within(&state.template_root, &preview_dir)?;
    let path = crate::paths::resolved_path_within(&state.template_root, &state.compiled)?;
    if path.starts_with(&preview_root) && path.is_file() {
        Some(path)
    } else {
        None
    }
}

fn not_found() -> (&'static str, Vec<u8>, &'static str, &'static str) {
    (
        "404 Not Found",
        b"Not Found".to_vec(),
        "text/plain; charset=utf-8",
        CSP_DATA,
    )
}

trait ParentDirCheck {
    fn components_parent(&self) -> bool;
}

impl ParentDirCheck for str {
    fn components_parent(&self) -> bool {
        Path::new(self)
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    }
}

fn serve_image(root: &Path, url_path: &str) -> (&'static str, Vec<u8>, &'static str, &'static str) {
    let rel = url_path.trim_start_matches('/');
    let rel_path = Path::new(rel);
    // Only plain path segments. Parent, current, root, and prefix components
    // are rejected before the filesystem is touched.
    let normal = rel.starts_with("images/")
        && rel_path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
    if !normal {
        return not_found();
    }
    let images = root.join("images");
    // `images/` itself must stay inside the template root (a symlink of the
    // directory to `/` would otherwise become the confinement root).
    let Some(images_root) = crate::paths::resolved_path_within(root, &images) else {
        return not_found();
    };
    let candidate = root.join(rel_path);
    let Some(resolved) = crate::paths::resolved_path_within(root, &candidate) else {
        return not_found();
    };
    if !resolved.starts_with(&images_root) || !resolved.is_file() {
        return not_found();
    }
    match std::fs::read(&resolved) {
        Ok(bytes) => ("200 OK", bytes, mime_for(&resolved), CSP_ASSET),
        Err(_) => not_found(),
    }
}

pub fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn wrapper_html(meta: &PreviewMeta) -> String {
    let subject = html_escape(&meta.subject);
    let preheader = html_escape(&meta.preheader);
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>dd_emailforge preview</title>
<style>
  body {{ margin:0; background:#111; color:#eee; font:14px/1.4 system-ui,sans-serif; }}
  header {{ padding:12px 16px; border-bottom:1px solid #333; }}
  #status {{ margin-top:8px; color:#ccc; }}
  .k {{ color:#ccc; font-size:11px; text-transform:uppercase; }}
  .view-controls {{ display:none; gap:8px; padding:16px 16px 0; }}
  .view-controls button {{
    min-height: 44px;
    min-width:44px;
    padding:8px 16px;
    font:inherit;
    color:#eee;
    background:#222;
    border:1px solid #555;
    cursor:pointer;
  }}
  .view-controls button:focus-visible {{
    outline:2px solid #fff;
    outline-offset:2px;
  }}
  .view-controls button[aria-pressed="true"] {{
    background:#333;
    border-color:#eee;
  }}
  .canvases {{ display:flex; gap:24px; padding:16px; align-items:flex-start; overflow:auto; }}
  figure {{ margin:0; }}
  iframe {{ background:#fff; border:0; height:80vh; display:block; }}
  figcaption {{ text-align:center; margin-top:8px; color:#ccc; }}
  @media (max-width: 975px) {{
    .view-controls {{ display:flex; }}
    .canvases.is-desktop figure.mobile {{ display:none; }}
    .canvases.is-mobile figure.desktop {{ display:none; }}
  }}
</style>
</head>
<body>
<header>
  <div class="k">Subject</div>
  <div id="subject">{subject}</div>
  <div class="k" style="margin-top:8px">Preheader</div>
  <div id="preheader">{preheader}</div>
  <div id="status" role="status" aria-live="polite">Compiling</div>
</header>
<div class="view-controls">
  <button type="button" id="view-desktop" aria-pressed="true">Desktop</button>
  <button type="button" id="view-mobile" aria-pressed="false">Mobile</button>
</div>
<div class="canvases is-desktop">
  <figure class="desktop">
    <iframe id="desk" src="about:blank" width="600" title="Desktop preview" sandbox="allow-popups allow-popups-to-escape-sandbox"></iframe>
    <figcaption>600px</figcaption>
  </figure>
  <figure class="mobile">
    <iframe id="mob" src="about:blank" width="320" title="Mobile preview" sandbox="allow-popups allow-popups-to-escape-sandbox"></iframe>
    <figcaption>320px</figcaption>
  </figure>
</div>
<script>
let lastRev = null;
function setView(which) {{
  const showDesktop = which === 'desktop';
  const canvases = document.querySelector('.canvases');
  canvases.classList.toggle('is-desktop', showDesktop);
  canvases.classList.toggle('is-mobile', !showDesktop);
  document.getElementById('view-desktop').setAttribute('aria-pressed', showDesktop ? 'true' : 'false');
  document.getElementById('view-mobile').setAttribute('aria-pressed', showDesktop ? 'false' : 'true');
}}
document.getElementById('view-desktop').addEventListener('click', function () {{ setView('desktop'); }});
document.getElementById('view-mobile').addEventListener('click', function () {{ setView('mobile'); }});
function applyMeta(data) {{
  document.getElementById('subject').textContent = data.subject || '';
  document.getElementById('preheader').textContent = data.preheader || '';
}}
function showStatus(text) {{
  document.getElementById('status').textContent = text;
}}
async function tick() {{
  try {{
    const data = await fetch('/__rev').then(r => r.json());
    if (data.rev && data.rev !== lastRev && !data.failed) {{
      const bust = '/compiled.html?t=' + encodeURIComponent(data.rev);
      document.getElementById('desk').src = bust;
      document.getElementById('mob').src = bust;
      lastRev = data.rev;
    }}
    if (data.failed) showStatus('Last build failed');
    else if (data.compiling || !data.rev) showStatus('Compiling');
    else showStatus('Up to date');
    const meta = await fetch('/__meta').then(r => r.json());
    applyMeta(meta);
  }} catch (e) {{
    showStatus('Disconnected');
  }}
}}
tick();
setInterval(tick, 700);
</script>
</body>
</html>
"#
    )
}

pub fn wrapper_markers() -> &'static [&'static str] {
    &["/__rev", "compiled.html?t=", "iframe"]
}

pub fn html_contains_wrapper_markers(html: &str) -> bool {
    wrapper_markers().iter().any(|m| html.contains(m))
}

pub fn wait_for_interrupt() {
    #[cfg(unix)]
    {
        static STOP: AtomicBool = AtomicBool::new(false);
        extern "C" fn handler(_: i32) {
            STOP.store(true, Ordering::SeqCst);
        }
        unsafe {
            unsafe extern "C" {
                fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
            }
            signal(2, handler);
        }
        while !STOP.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    #[cfg(not(unix))]
    {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("dd_emailforge_prev_{}_{}", std::process::id(), n));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn http_get(port: u16, path: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .write_all(
                format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).unwrap();
        buf
    }

    #[test]
    fn wrapper_escapes_subject_on_get_slash() {
        let dir = temp_dir();
        let compiled = dir.join(".preview/template.html");
        std::fs::create_dir_all(compiled.parent().unwrap()).unwrap();
        std::fs::write(&compiled, b"<p>hi</p>").unwrap();
        let meta = Arc::new(Mutex::new(PreviewMeta {
            subject: "Hello <b>&\"x".into(),
            preheader: "pre <em>".into(),
        }));
        let (port, _h) = start_http(
            dir.clone(),
            compiled,
            meta,
            PreviewControl::new(),
            "127.0.0.1:0",
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let body = http_get(port, "/");
        assert!(body.contains("Hello &lt;b&gt;&amp;&quot;x"));
        assert!(body.contains("pre &lt;em&gt;"));
        assert!(!body.contains("Hello <b>"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn meta_is_json_not_xml_escaped() {
        let dir = temp_dir();
        let compiled = dir.join(".preview/template.html");
        std::fs::create_dir_all(compiled.parent().unwrap()).unwrap();
        std::fs::write(&compiled, b"<p>hi</p>").unwrap();
        let meta = Arc::new(Mutex::new(PreviewMeta {
            subject: "A & B".into(),
            preheader: "p".into(),
        }));
        let live = Arc::clone(&meta);
        let (port, _h) = start_http(
            dir.clone(),
            compiled,
            meta,
            PreviewControl::new(),
            "127.0.0.1:0",
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let body = http_get(port, "/__meta");
        let json = body.split("\r\n\r\n").nth(1).unwrap_or(&body);
        let v: serde_json::Value = serde_json::from_str(json).expect("json");
        assert_eq!(v["subject"], "A & B");
        {
            let mut g = live.lock().unwrap();
            g.subject = "updated".into();
        }
        let body2 = http_get(port, "/__meta");
        let json2 = body2.split("\r\n\r\n").nth(1).unwrap_or(&body2);
        let v2: serde_json::Value = serde_json::from_str(json2).unwrap();
        assert_eq!(v2["subject"], "updated");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn blocks_parent_dir() {
        let dir = temp_dir();
        let compiled = dir.join(".preview/template.html");
        std::fs::create_dir_all(compiled.parent().unwrap()).unwrap();
        std::fs::write(&compiled, b"<p>hi</p>").unwrap();
        let meta = Arc::new(Mutex::new(PreviewMeta {
            subject: "s".into(),
            preheader: String::new(),
        }));
        let (port, _h) = start_http(
            dir.clone(),
            compiled,
            meta,
            PreviewControl::new(),
            "127.0.0.1:0",
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let denied = http_get(port, "/../Cargo.toml");
        assert!(denied.contains("Not Found") || denied.contains("404"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_and_encoded_dotdot_are_not_served() {
        let dir = temp_dir();
        let secret = dir.join("secret.txt");
        std::fs::write(&secret, b"topsecret").unwrap();
        let images = dir.join("images");
        std::fs::create_dir_all(&images).unwrap();
        std::fs::write(images.join("ok.txt"), b"visible").unwrap();
        std::os::unix::fs::symlink(&secret, images.join("leak.txt")).unwrap();
        let compiled = dir.join(".preview/template.html");
        std::fs::create_dir_all(compiled.parent().unwrap()).unwrap();
        std::fs::write(&compiled, b"<p>hi</p>").unwrap();
        let meta = Arc::new(Mutex::new(PreviewMeta {
            subject: "s".into(),
            preheader: String::new(),
        }));
        let (port, _h) = start_http(
            dir.clone(),
            compiled,
            meta,
            PreviewControl::new(),
            "127.0.0.1:0",
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let leaked = http_get(port, "/images/leak.txt");
        assert!(leaked.contains("404") || leaked.contains("Not Found"));
        assert!(!leaked.contains("topsecret"));
        let encoded = http_get(port, "/images/%2e%2e/secret.txt");
        assert!(encoded.contains("404") || encoded.contains("Not Found"));
        assert!(!encoded.contains("topsecret"));
        let ok = http_get(port, "/images/ok.txt");
        assert!(ok.contains("visible"));
        let compiled_link = dir.join(".preview/template.html");
        let _ = std::fs::remove_file(&compiled_link);
        std::os::unix::fs::symlink(&secret, &compiled_link).unwrap();
        let leaked_html = http_get(port, "/compiled.html");
        assert!(leaked_html.contains("404") || leaked_html.contains("Not Found"));
        assert!(!leaked_html.contains("topsecret"));
        let foreign = http_get_host(port, "/images/ok.txt", "evil.example");
        assert!(foreign.starts_with("HTTP/1.1 400"));
        assert!(!foreign.contains("visible"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn http_get_host(port: u16, path: &str, host: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        stream
            .write_all(
                format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).unwrap();
        buf
    }

    #[test]
    fn compiled_missing_is_compiling_page() {
        let dir = temp_dir();
        let compiled = dir.join(".preview/template.html");
        std::fs::create_dir_all(compiled.parent().unwrap()).unwrap();
        let meta = Arc::new(Mutex::new(PreviewMeta {
            subject: "s".into(),
            preheader: String::new(),
        }));
        let (port, _h) = start_http(
            dir.clone(),
            compiled,
            meta,
            PreviewControl::new(),
            "127.0.0.1:0",
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let body = http_get(port, "/compiled.html");
        assert!(body.contains("compiling"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wrapper_html_contains_markers_emit_does_not() {
        let html = wrapper_html(&PreviewMeta {
            subject: "s".into(),
            preheader: "p".into(),
        });
        assert!(html_contains_wrapper_markers(&html));
        assert!(html.contains(">Compiling<"));
        assert!(html.contains("Up to date"));
        assert!(html.contains("Last build failed"));
        assert!(html.contains("Disconnected"));
        assert!(html.contains("data.rev !== lastRev"));
        assert!(html.contains("!data.failed"));
        assert!(html.contains("src=\"about:blank\""));
        let t = crate::model::Template::minimal();
        let mjml = crate::emit::emit_mjml(&t, crate::emit::EmitMode::Export).unwrap();
        assert!(!html_contains_wrapper_markers(&mjml));
    }

    #[test]
    fn wrapper_keeps_both_widths_and_offers_named_view_controls() {
        let html = wrapper_html(&PreviewMeta {
            subject: "s".into(),
            preheader: "p".into(),
        });
        assert!(html.contains("title=\"Desktop preview\""));
        assert!(html.contains("title=\"Mobile preview\""));
        assert!(html.contains(">Desktop<"));
        assert!(html.contains(">Mobile<"));
        assert!(html.contains("type=\"button\""));
        assert!(html.contains("aria-pressed"));
        assert!(html.contains("min-height: 44px"));
        assert!(html.contains("max-width: 975px"));
        assert!(html.contains("width=\"600\""));
        assert!(html.contains("width=\"320\""));
        assert!(html.contains("is-desktop"));
        assert!(html.contains(":focus-visible"));
        assert!(!html.contains("outline:none"));
        assert!(!html.contains("outline: none"));
        assert!(html.contains(">Compiling<"));
    }

    #[test]
    fn first_ready_revision_reloads_and_later_writes_in_one_second_do_too() {
        assert!(should_reload_frame(None, Some("ready"), false));
        assert!(!should_reload_frame(Some("ready"), Some("ready"), false));
        assert!(should_reload_frame(Some("one"), Some("two"), false));
        assert!(!should_reload_frame(Some("one"), Some("two"), true));
        assert!(!should_reload_frame(None, None, false));

        let dir = temp_dir();
        let compiled = dir.join(".preview/template.html");
        std::fs::create_dir_all(compiled.parent().unwrap()).unwrap();
        let meta = Arc::new(Mutex::new(PreviewMeta {
            subject: "s".into(),
            preheader: String::new(),
        }));
        let control = PreviewControl::new();
        let (port, _h) = start_http(
            dir.clone(),
            compiled.clone(),
            meta,
            control.clone(),
            "127.0.0.1:0",
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        let waiting = rev_json(port);
        assert!(waiting["rev"].is_null(), "{waiting}");
        assert_eq!(waiting["compiling"], true);

        std::fs::write(&compiled, b"GOOD-FRAME-0001").unwrap();
        let first = rev_json(port);
        let first_rev = first["rev"].as_str().unwrap().to_string();
        assert_eq!(first["failed"], false, "{first}");
        assert_eq!(first["compiling"], false, "{first}");
        assert!(should_reload_frame(None, Some(&first_rev), false));

        std::fs::write(&compiled, b"GOOD-FRAME-0002").unwrap();
        let second = rev_json(port);
        let second_rev = second["rev"].as_str().unwrap();
        assert_ne!(second_rev, first_rev);
        assert!(should_reload_frame(
            Some(&first_rev),
            Some(second_rev),
            false
        ));

        control.note_compiling();
        control.note_failed();
        std::fs::write(&compiled, b"BAD-FRAME-XXXX").unwrap();
        let failed = rev_json(port);
        assert_eq!(failed["failed"], true, "{failed}");
        assert_eq!(failed["rev"].as_str().unwrap(), second_rev);
        assert!(!should_reload_frame(
            Some(second_rev),
            failed["rev"].as_str(),
            true
        ));

        control.note_compiling();
        std::fs::write(&compiled, b"RECOVERED-FRAME!").unwrap();
        let recovered = rev_json(port);
        assert_eq!(recovered["failed"], false, "{recovered}");
        assert_ne!(recovered["rev"].as_str().unwrap(), second_rev);
        assert!(should_reload_frame(
            Some(second_rev),
            recovered["rev"].as_str(),
            false
        ));
        control.request_stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn rev_json(port: u16) -> serde_json::Value {
        let body = http_get(port, "/__rev");
        let json = body.split("\r\n\r\n").nth(1).unwrap_or(&body);
        serde_json::from_str(json).unwrap_or_else(|err| panic!("{err}: {body}"))
    }
}
