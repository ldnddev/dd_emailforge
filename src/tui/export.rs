//! TUI export (Shift+E) and preview (`p`).
use std::path::PathBuf;
use std::sync::mpsc;

use super::*;
use crate::emit::{EmitMode, write_mjml};
use crate::mjml::{self, MjmlError, gmail_clip_warning};
use crate::preview::{PreviewMeta, PreviewSession};
use crate::storage;
use crate::validate::validate_template_for_export;

pub(in crate::tui) enum ExportJobResult {
    Ok {
        html_path: PathBuf,
        html_bytes: u64,
        leftovers: String,
    },
    Err(MjmlError),
}

impl App {
    pub(in crate::tui) fn begin_export(&mut self) {
        let Some(template) = self.template.clone() else {
            self.push_toast(ToastLevel::Warning, super::EMPTY_TEMPLATE_HINT);
            return;
        };
        let Some(path) = self.path.clone() else {
            self.push_toast(ToastLevel::Warning, "Save the template before exporting.");
            return;
        };
        if self.export_rx.is_some() {
            self.push_toast(ToastLevel::Info, "Export already running.");
            return;
        }
        let root = storage::template_root(&path);
        let report = validate_template_for_export(&template, Some(&root));
        if self.present_report(
            &report,
            if report.errors.is_empty() {
                "Ready to export."
            } else {
                "Not ready to export."
            },
        ) {
            return;
        }
        let bin = match mjml::discover_mjml(&root) {
            Ok(p) => p,
            Err(MjmlError::NotFound { root, searched }) => {
                self.modal = Some(Modal::MjmlMissing { root, searched });
                return;
            }
            Err(e) => {
                self.modal = Some(Modal::MjmlCompileError {
                    stderr: e.to_string(),
                    scroll: 0,
                });
                return;
            }
        };
        let snapshot = std::env::temp_dir().join(format!(
            "dd_emailforge-export-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        if let Err(err) = std::fs::create_dir_all(&snapshot) {
            self.push_toast(ToastLevel::Error, format!("Failed to write MJML: {err}"));
            return;
        }
        let snapshot_mjml = snapshot.join("template.mjml");
        if let Err(err) = write_mjml(&template, &snapshot_mjml, EmitMode::Export) {
            let _ = std::fs::remove_dir_all(&snapshot);
            self.push_toast(ToastLevel::Error, format!("Failed to write MJML: {err}"));
            return;
        }
        let html_path = root.join("template.html");
        let leftovers = crate::leftovers::format_starter_leftovers(&template);
        let (tx, rx) = mpsc::channel();
        self.export_rx = Some(rx);
        self.push_toast(ToastLevel::Info, "Exporting...");
        std::thread::spawn(move || {
            let result = match mjml::compile_and_install(&bin, &root, &snapshot, &root) {
                Ok(html_bytes) => ExportJobResult::Ok {
                    html_path,
                    html_bytes,
                    leftovers,
                },
                Err(err) => ExportJobResult::Err(err),
            };
            let _ = std::fs::remove_dir_all(&snapshot);
            let _ = tx.send(result);
        });
    }

    pub(in crate::tui) fn drain_export(&mut self) -> bool {
        let Some(rx) = self.export_rx.as_ref() else {
            return false;
        };
        match rx.try_recv() {
            Ok(result) => {
                self.export_rx = None;
                self.apply_export_result(result);
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.export_rx = None;
                self.report_background_error(
                    ToastLevel::Error,
                    "Export failed: compiler thread exited.",
                );
                true
            }
        }
    }

    fn apply_export_result(&mut self, result: ExportJobResult) {
        match result {
            ExportJobResult::Ok {
                html_path,
                html_bytes,
                leftovers,
            } => {
                self.push_toast(
                    ToastLevel::Success,
                    crate::leftovers::export_summary(&html_path, html_bytes, &leftovers),
                );
                if let Some(w) = gmail_clip_warning(html_bytes) {
                    self.push_toast(ToastLevel::Warning, w);
                }
            }
            ExportJobResult::Err(MjmlError::NotFound { root, searched }) => {
                let name = self.template_label();
                self.present_or_queue(
                    PendingNotice::Toast {
                        level: ToastLevel::Error,
                        message: format!("{name}: MJML compiler was not found"),
                    },
                    Modal::MjmlMissing { root, searched },
                );
            }
            ExportJobResult::Err(MjmlError::Compile { stderr }) => {
                self.present_or_queue(
                    PendingNotice::Toast {
                        level: ToastLevel::Error,
                        message: format!("{}: MJML compile failed", self.template_label()),
                    },
                    Modal::MjmlCompileError { stderr, scroll: 0 },
                );
            }
            ExportJobResult::Err(e) => {
                self.present_or_queue(
                    PendingNotice::Toast {
                        level: ToastLevel::Error,
                        message: format!("{}: {e}", self.template_label()),
                    },
                    Modal::MjmlCompileError {
                        stderr: e.to_string(),
                        scroll: 0,
                    },
                );
            }
        }
    }

    fn present_or_queue(&mut self, toast: PendingNotice, modal: Modal) {
        if self.modal.is_some() {
            self.queue_notice(toast);
            self.queue_notice(PendingNotice::Modal(modal));
        } else {
            self.modal = Some(modal);
        }
    }

    fn report_background_error(&mut self, level: ToastLevel, message: impl Into<String>) {
        let message = format!("{}: {}", self.template_label(), message.into());
        if self.modal.is_some() {
            self.queue_notice(PendingNotice::Toast { level, message });
        } else {
            self.push_toast(level, message);
        }
    }

    pub(in crate::tui) fn begin_preview(&mut self) {
        let Some(template) = self.template.clone() else {
            self.push_toast(ToastLevel::Warning, super::EMPTY_TEMPLATE_HINT);
            return;
        };
        let Some(path) = self.path.clone() else {
            self.push_toast(ToastLevel::Warning, "Save the template before previewing.");
            return;
        };
        let root = storage::template_root(&path);
        let report = crate::validate::validate_template_with_root(&template, Some(&root));
        if self.present_report(
            &report,
            if report.errors.is_empty() {
                "Ready to preview."
            } else {
                "Not ready to preview."
            },
        ) {
            return;
        }

        let refresh = self.preview.as_ref().map(|session| {
            if let Ok(mut meta) = session.meta.lock() {
                meta.subject = template.subject.clone();
                meta.preheader = template.preheader.clone();
            }
            (session.port, session.url())
        });
        if let Some((port, url)) = refresh {
            let origin = format!("http://127.0.0.1:{port}");
            let mjml_path = root.join(".preview").join("template.mjml");
            if let Err(err) = write_mjml(&template, &mjml_path, EmitMode::Preview { origin }) {
                self.push_toast(ToastLevel::Error, format!("Failed to write MJML: {err}"));
            } else if let Some(session) = self.preview.as_ref() {
                session.note_compiling();
            }
            match super::util::open_in_browser(&url) {
                Ok(()) => self.push_toast(ToastLevel::Success, format!("Preview {url}")),
                Err(e) => self.push_toast(ToastLevel::Warning, format!("Open browser failed: {e}")),
            }
            return;
        }

        let bin = match mjml::discover_mjml(&root) {
            Ok(p) => p,
            Err(MjmlError::NotFound { root, searched }) => {
                self.modal = Some(Modal::MjmlMissing { root, searched });
                return;
            }
            Err(e) => {
                self.modal = Some(Modal::MjmlCompileError {
                    stderr: e.to_string(),
                    scroll: 0,
                });
                return;
            }
        };

        let preview_dir = root.join(".preview");
        if let Err(e) = std::fs::create_dir_all(&preview_dir) {
            self.push_toast(
                ToastLevel::Error,
                format!("Could not create .preview/: {e}"),
            );
            return;
        }
        let compiled = preview_dir.join("template.html");
        let meta = PreviewMeta {
            subject: template.subject.clone(),
            preheader: template.preheader.clone(),
        };
        let session = match PreviewSession::start_tui(root.clone(), compiled.clone(), meta, None) {
            Ok(s) => s,
            Err(e) => {
                self.push_toast(ToastLevel::Error, format!("Preview server failed: {e}"));
                return;
            }
        };
        let origin = format!("http://127.0.0.1:{}", session.port);
        let mjml_path = preview_dir.join("template.mjml");
        if let Err(e) = write_mjml(&template, &mjml_path, EmitMode::Preview { origin }) {
            self.push_toast(ToastLevel::Error, format!("Failed to write MJML: {e}"));
            return;
        }
        let watch = match mjml::MjmlWatch::spawn(&bin, &root, &mjml_path, &compiled) {
            Ok(w) => w,
            Err(e) => {
                self.modal = Some(Modal::MjmlCompileError {
                    stderr: e.to_string(),
                    scroll: 0,
                });
                return;
            }
        };
        let mut session = session;
        session.watch = Some(watch);

        let ready = compiled.is_file();
        let url = session.url();
        self.preview = Some(session);
        if !ready {
            self.push_toast(ToastLevel::Info, "waiting for mjml");
        }
        match super::util::open_in_browser(&url) {
            Ok(()) => self.push_toast(ToastLevel::Success, format!("Preview {url}")),
            Err(e) => self.push_toast(ToastLevel::Warning, format!("Open browser failed: {e}")),
        }
    }

    pub(in crate::tui) fn drain_watch_errors(&mut self) -> bool {
        let mut lines = Vec::new();
        if let Some(session) = self.preview.as_ref() {
            if let Some(watch) = session.watch.as_ref() {
                while let Ok(line) = watch.errors.try_recv() {
                    lines.push(line);
                }
            }
            if !lines.is_empty() {
                session.note_failed();
            }
        }
        if lines.is_empty() {
            return false;
        }
        if self.modal.is_some() {
            for line in lines {
                self.queue_notice(PendingNotice::Toast {
                    level: ToastLevel::Warning,
                    message: format!("{}: {line}", self.template_label()),
                });
            }
        } else if let Some(line) = lines.pop() {
            self.push_toast(
                ToastLevel::Warning,
                format!("{}: {line}", self.template_label()),
            );
        }
        true
    }

    pub(in crate::tui) fn write_mjml_sidecar(&mut self) {
        let Some(template) = self.template.clone() else {
            return;
        };
        let Some(path) = self.path.clone() else {
            return;
        };
        let root = storage::template_root(&path);
        let preview_port = self.preview.as_ref().map(|session| session.port);
        let (mjml_path, mode) = if let Some(port) = preview_port {
            let preview_dir = root.join(".preview");
            if let Err(err) = std::fs::create_dir_all(&preview_dir) {
                self.push_toast(ToastLevel::Error, format!("Failed to write MJML: {err}"));
                return;
            }
            (
                preview_dir.join("template.mjml"),
                EmitMode::Preview {
                    origin: format!("http://127.0.0.1:{port}"),
                },
            )
        } else {
            (root.join("template.mjml"), EmitMode::Export)
        };
        let wrote = match write_mjml(&template, &mjml_path, mode) {
            Ok(()) => true,
            Err(err) => {
                self.push_toast(
                    ToastLevel::Error,
                    format!("Failed to write {}: {err}", mjml_path.display()),
                );
                false
            }
        };
        if let Some(session) = self.preview.as_ref() {
            if let Ok(mut meta) = session.meta.lock() {
                meta.subject = template.subject.clone();
                meta.preheader = template.preheader.clone();
            }
            if wrote {
                session.note_compiling();
            }
        }
    }
}
