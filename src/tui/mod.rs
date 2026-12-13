use std::cell::RefCell;
use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub(super) use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
pub(super) use ratatui::layout::{Constraint, Direction, Layout, Rect};
pub(super) use ratatui::style::{Modifier, Style};
pub(super) use ratatui::text::{Line, Span};
pub(super) use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::model::Template;
use crate::storage;

pub(in crate::tui) use draw::centered_rect;

mod column_widths;
mod component_kind;
mod cursor;
mod details;
mod draw;
mod editform;
mod edits;
mod events;
mod export;
mod form_textarea;
mod help;
mod insert;
mod modals;
mod session;
mod theme;
mod toast_chrome;
mod toasts;
mod tree;
mod util;

pub(super) const DOUBLE_CLICK_THRESHOLD_MS: u128 = 420;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tutorial_shots;

use theme::*;
use toasts::*;

pub(in crate::tui) use modals::{ConfirmKind, ImagePickerState, Modal, ModalResult};

pub(super) const EMPTY_TEMPLATE_HINT: &str = "No template open. n: New   o: Open";
pub(super) const SETTINGS_THEMES: u8 = 0;
pub(super) const SETTINGS_HELP: u8 = 1;
pub(super) const SETTINGS_LAST: u8 = SETTINGS_HELP;
pub(super) const SETTINGS_NAV: [&str; 2] = ["Themes", "Help"];
pub(super) const AUTOSAVE_DEBOUNCE: Duration = Duration::from_secs(2);
const EXPORT_POLL: Duration = Duration::from_millis(50);
const IDLE_POLL: Duration = Duration::from_secs(3600);

pub fn run_tui(path: Option<PathBuf>) -> anyhow::Result<()> {
    let (theme, theme_source, load_warning) = AppTheme::load();

    let resolved = match path {
        None => storage::load_last_template(),
        Some(p) => Some(storage::resolve_template_path(&p)?),
    };

    let mut loaded: Option<Template> = None;
    let mut load_error: Option<String> = None;
    if let Some(p) = resolved.as_ref() {
        match storage::load_template(p) {
            Ok(t) => loaded = Some(t),
            Err(e) => load_error = Some(e.to_string()),
        }
    }

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let keep_path = load_error.is_none();
    let mut app = App::new(
        theme,
        theme_source,
        load_warning.clone(),
        loaded,
        if keep_path { resolved } else { None },
    );
    if let Some(msg) = load_warning {
        app.push_toast(ToastLevel::Warning, msg);
    }
    if let Some(msg) = load_error {
        app.modal = Some(Modal::LoadError { message: msg });
    }
    if let (Some(p), Some(_)) = (app.path.as_ref(), app.template.as_ref()) {
        storage::remember_last_template(p);
        let backup = storage::backup_path_for(p);
        if backup.exists() && p.exists() {
            if let (Ok(main), Ok(bak)) =
                (std::fs::read_to_string(p), std::fs::read_to_string(&backup))
            {
                if main != bak {
                    app.push_toast(
                        ToastLevel::Info,
                        "Loaded state differs from last manual save.",
                    );
                }
            }
        }
    }

    let run_res = app.run(&mut terminal);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture,
        DisableBracketedPaste
    )?;
    terminal.show_cursor()?;

    run_res
}

struct QuitHold {
    modal: Option<Modal>,
    paused_form_edit_modal: Option<Modal>,
    form_textarea_expanded: bool,
}

enum PendingNotice {
    Toast { level: ToastLevel, message: String },
    Modal(Modal),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DiskSave {
    None,
    /// Autosave wrote `template.json` and did not write a backup.
    Json,
    /// Manual save wrote `template.json` and `template.json.backup`.
    Backup,
}

pub(super) struct App {
    template: Option<Template>,
    path: Option<PathBuf>,
    theme: AppTheme,
    theme_source: String,
    header_copy: String,
    toasts: Vec<Toast>,
    body_area: Rect,
    should_quit: bool,
    help_scroll: u16,
    help_scroll_max: u16,
    /// Left-hand section. 0 Themes, 1 Help.
    settings_nav: u8,
    /// Draw should keep the highlighted settings row on screen once.
    settings_follow: bool,
    /// Last drawn section list. A zero-size rect is inactive.
    settings_nav_area: Rect,
    show_theme: bool,
    theme_editor: Option<ldnddev_theme::ThemeEditor>,
    theme_picker: Option<ldnddev_theme::ThemePicker>,
    omarchy_paths: ldnddev_theme::OmarchyPaths,
    follow_stamp: Option<String>,
    theme_status: Option<String>,
    modal: Option<Modal>,
    dirty: bool,
    dirty_since: Option<std::time::Instant>,
    last_saved_json: String,
    /// Stamp of `template.json` at the last successful load or write.
    disk_stamp: Option<u64>,
    /// Autosave is paused until Reload, Save a copy, or Overwrite.
    save_conflict: bool,
    save_retry_at: Option<std::time::Instant>,
    save_backoff: Duration,
    /// Set for the duration of a JSON write so the header can say so.
    save_writing: bool,
    /// Last failure that has not been retried away or copied. It does not expire.
    save_error: Option<String>,
    /// Compact JSON produced by the last form apply, while that is still the document.
    applied_json: Option<String>,
    last_disk_save: DiskSave,
    /// Field values of the form when it was opened. Cursor and scroll are not part of it.
    form_baseline: Option<String>,
    /// Modal hidden under the quit dialog, restored on Esc or a failed save.
    quit_hold: Option<QuitHold>,
    quit_after_save: bool,
    /// Export and watch errors that arrived while a modal was open.
    pending_notices: Vec<PendingNotice>,
    preview: Option<crate::preview::PreviewSession>,
    export_rx: Option<std::sync::mpsc::Receiver<export::ExportJobResult>>,
    pane: tree::PaneFocus,
    selected_row: usize,
    collapsed: HashSet<tree::TreeId>,
    tree_area: Rect,
    details_area: Rect,
    tree_scroll: usize,
    details_scroll: usize,
    details_scroll_max: usize,
    details_visible: bool,
    last_click: Option<(u16, u16, Instant)>,
    undo_stack: Vec<Template>,
    redo_stack: Vec<Template>,
    form_field_areas: RefCell<Vec<(Rect, usize)>>,
    details_hit_areas: Vec<(Rect, tree::TreeId)>,
    details_sync_id: Option<tree::TreeId>,
    paused_form_edit_modal: Option<Modal>,
    /// When true, FormEdit paints the focused textarea full-size. Esc
    /// returns to the compact form; Ctrl+S still saves the component.
    form_textarea_expanded: bool,
    /// Draw-time hit targets for `[Expand]` on textarea field labels.
    form_expand_hits: RefCell<Vec<(usize, Rect)>>,
    /// Draw-time hit targets for checkbox options: (rect, field_idx, option_idx).
    form_checkbox_hits: RefCell<Vec<(Rect, usize, usize)>>,
    /// Draw-time hit targets for textarea inner text (click-to-place cursor).
    form_textarea_hits: RefCell<Vec<form_textarea::TextareaHit>>,
    /// Draw-time hit targets for single-line text and URL values.
    form_line_hits: RefCell<Vec<form_textarea::LineHit>>,
    /// Issue index to reopen after a check jump is applied or cancelled.
    validation_resume: Option<usize>,
}

impl App {
    pub(super) fn new(
        theme: AppTheme,
        theme_source: String,
        theme_status: Option<String>,
        template: Option<Template>,
        path: Option<PathBuf>,
    ) -> Self {
        let header_copy = choose_header_copy(&theme.header_quotes);
        let omarchy_paths = ldnddev_theme::OmarchyPaths::system();
        let follow_stamp = match &theme.omarchy {
            Some(ldnddev_theme::OmarchyChoice::Follow) => {
                ldnddev_theme::follow_stamp(&omarchy_paths)
            }
            _ => None,
        };
        let last_saved_json = template
            .as_ref()
            .and_then(|t| serde_json::to_string(t).ok())
            .unwrap_or_default();
        let disk_stamp = path
            .as_ref()
            .and_then(|path| storage::read_stamp(path).ok().flatten());
        Self {
            template,
            path,
            theme,
            theme_source,
            header_copy,
            toasts: Vec::new(),
            body_area: Rect::default(),
            should_quit: false,
            help_scroll: 0,
            help_scroll_max: 0,
            settings_nav: SETTINGS_THEMES,
            settings_follow: false,
            settings_nav_area: Rect::default(),
            show_theme: false,
            theme_editor: None,
            theme_picker: None,
            omarchy_paths,
            follow_stamp,
            theme_status,
            modal: None,
            dirty: false,
            dirty_since: None,
            last_saved_json,
            disk_stamp,
            save_conflict: false,
            save_retry_at: None,
            save_backoff: Duration::from_secs(2),
            save_writing: false,
            save_error: None,
            applied_json: None,
            last_disk_save: if disk_stamp.is_some() {
                DiskSave::Json
            } else {
                DiskSave::None
            },
            form_baseline: None,
            quit_hold: None,
            quit_after_save: false,
            pending_notices: Vec::new(),
            preview: None,
            export_rx: None,
            pane: tree::PaneFocus::Structure,
            selected_row: 0,
            collapsed: HashSet::new(),
            tree_area: Rect::default(),
            details_area: Rect::default(),
            tree_scroll: 0,
            details_scroll: 0,
            details_scroll_max: 0,
            details_visible: false,
            last_click: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            form_field_areas: RefCell::new(Vec::new()),
            details_hit_areas: Vec::new(),
            details_sync_id: None,
            paused_form_edit_modal: None,
            form_textarea_expanded: false,
            form_expand_hits: RefCell::new(Vec::new()),
            form_checkbox_hits: RefCell::new(Vec::new()),
            form_textarea_hits: RefCell::new(Vec::new()),
            form_line_hits: RefCell::new(Vec::new()),
            validation_resume: None,
        }
    }

    pub(super) fn run<B: ratatui::backend::Backend>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> anyhow::Result<()>
    where
        B::Error: std::error::Error + Send + Sync + 'static,
    {
        let mut needs_draw = true;
        while !self.should_quit {
            if self.tick_autosave(std::time::Instant::now()) {
                needs_draw = true;
            }
            if self.drain_watch_errors() {
                needs_draw = true;
            }
            if self.drain_export() {
                needs_draw = true;
            }
            let before = self.toasts.len();
            self.prune_toasts();
            if self.toasts.len() != before {
                needs_draw = true;
            }
            if self.flush_pending_notices() {
                needs_draw = true;
            }

            if needs_draw {
                terminal.draw(|f| self.draw(f))?;
                needs_draw = false;
            }

            let timeout = self
                .next_wake(std::time::Instant::now())
                .unwrap_or(IDLE_POLL);
            if event::poll(timeout)? {
                loop {
                    let evt = event::read()?;
                    if self.handle_event(evt)? {
                        self.mark_dirty_if_changed();
                        needs_draw = true;
                    }
                    if !event::poll(Duration::ZERO)? {
                        break;
                    }
                }
            }
        }

        Ok(())
    }

    pub(super) fn next_wake(&self, now: std::time::Instant) -> Option<Duration> {
        let mut soonest: Option<Duration> = None;
        let consider = |soonest: &mut Option<Duration>, d: Duration| {
            *soonest = Some(soonest.map_or(d, |s| s.min(d)));
        };

        for t in &self.toasts {
            let elapsed = now.saturating_duration_since(t.shown_at);
            if elapsed < TOAST_TTL {
                consider(&mut soonest, TOAST_TTL - elapsed);
            } else {
                consider(&mut soonest, Duration::ZERO);
            }
        }

        if self.dirty && self.path.is_some() && !self.save_conflict {
            let debounce_left = self
                .dirty_since
                .map(|since| AUTOSAVE_DEBOUNCE.saturating_sub(now.saturating_duration_since(since)))
                .unwrap_or(Duration::ZERO);
            let retry_left = self
                .save_retry_at
                .map(|at| at.saturating_duration_since(now))
                .unwrap_or(Duration::ZERO);
            consider(&mut soonest, debounce_left.max(retry_left));
        }

        if self.export_rx.is_some() {
            consider(&mut soonest, EXPORT_POLL);
        }

        soonest
    }

    fn header_status_line(&self) -> String {
        if self.template.is_none() {
            return self.header_copy.clone();
        }
        let folder = self.active_folder_label();
        let status = self.save_status_label();
        if self.save_error.is_some() {
            format!("{folder}  ·  {status}\nr Retry  c Save a copy")
        } else {
            format!("{folder}  ·  {status}")
        }
    }

    fn active_folder_label(&self) -> String {
        if let Some(path) = &self.path {
            let folder = if path.is_dir() {
                path.clone()
            } else {
                storage::template_root(path)
            };
            if let Some(name) = folder.file_name() {
                let name = name.to_string_lossy();
                if !name.is_empty() {
                    return name.into_owned();
                }
            }
            return folder.display().to_string();
        }
        self.template
            .as_ref()
            .map(|template| template.name.clone())
            .unwrap_or_default()
    }

    fn save_status_label(&self) -> &'static str {
        if self.save_writing {
            "writing JSON"
        } else if self.save_error.is_some() {
            "save failed"
        } else if self.dirty && self.applied_json.is_some() {
            "applied in form"
        } else if self.dirty || self.path.is_none() {
            "unsaved"
        } else if self.last_disk_save == DiskSave::Backup {
            "backup written"
        } else {
            "saved"
        }
    }

    pub(super) fn footer_hint(&self, width: u16) -> String {
        if self.modal.is_some() || self.show_theme {
            return if width >= 80 {
                "F1: Settings  Esc: Close  Ctrl+Q: Quit".to_string()
            } else {
                "F1:Settings  Esc:Close  ^Q:Quit".to_string()
            };
        }
        if self.template.is_none() {
            return fit_footer(width, false, "F1 Settings", &["n New", "o Open"], "^Q Quit");
        }

        let id = self.selected_tree_id();
        let can_edit = id.as_ref().is_some_and(|id| {
            self.template
                .as_ref()
                .is_some_and(|template| cursor::form_for(template, id).is_some())
        });
        let can_add = id.as_ref().is_some_and(|id| {
            let class = component_kind::classify(self.template.as_ref(), id);
            component_kind::picker_rows(class, "")
                .iter()
                .any(|row| matches!(row, component_kind::PickerRow::Kind(_)))
        });
        let (can_delete, can_rearrange) = match id.as_ref() {
            Some(tree::TreeId::Path(path)) => {
                (!edits::is_last_column(self.template.as_ref(), path), true)
            }
            _ => (false, false),
        };

        // Lowest priority last, so fit_footer drops Delete, Move, and Undo first.
        let mut middle = Vec::new();
        if can_edit {
            middle.push("↵ Edit");
        }
        if can_add {
            middle.push("/ Add");
        }
        middle.push("s Save");
        middle.push("F3 Check");
        middle.push("p Preview");
        middle.push("⇧E Export");
        if can_delete {
            middle.push("d Delete");
        }
        if can_rearrange {
            middle.push("y Duplicate");
            middle.push("JK Move");
        }
        middle.push("u Undo");
        fit_footer(width, self.dirty, "F1 Settings", &middle, "^Q Quit")
    }

    pub(super) fn mark_dirty_if_changed(&mut self) {
        let Some(template) = self.template.as_ref() else {
            return;
        };
        let current = match serde_json::to_string(template) {
            Ok(s) => s,
            Err(_) => return,
        };
        if current != self.last_saved_json {
            if !self.dirty {
                self.dirty_since = Some(std::time::Instant::now());
            }
            self.dirty = true;
            if self.applied_json.as_deref() != Some(current.as_str()) {
                self.applied_json = None;
            }
        } else {
            self.dirty = false;
            self.dirty_since = None;
            self.applied_json = None;
            self.save_error = None;
            self.save_retry_at = None;
            self.save_backoff = Duration::from_secs(2);
        }
    }

    pub(super) fn commit_save_with_backup(&mut self, path: &std::path::Path) -> anyhow::Result<()> {
        let Some(template) = self.template.clone() else {
            anyhow::bail!("no template open");
        };
        self.save_writing = true;
        let stamp = match storage::save_template_if_stamp(path, &template, self.disk_stamp) {
            Ok(stamp) => stamp,
            Err(storage::SaveError::Conflict) => {
                self.save_writing = false;
                self.note_save_conflict();
                anyhow::bail!("template.json changed on disk");
            }
            Err(err) => {
                self.record_save_failure(format!("Failed to save: {err}"));
                return Err(anyhow::anyhow!("{err}"));
            }
        };
        // Stamp the bytes just written so a later backup failure is not a false conflict.
        self.disk_stamp = Some(stamp);
        let backup = storage::backup_path_for(path);
        if let Err(err) = std::fs::copy(path, &backup) {
            self.record_save_failure(format!("Failed to write backup: {err}"));
            return Err(anyhow::anyhow!("failed to write backup: {err}"));
        }
        self.finish_successful_save(&template, path, DiskSave::Backup);
        Ok(())
    }

    pub(super) fn commit_save_overwrite(&mut self, path: &std::path::Path) -> anyhow::Result<()> {
        let Some(template) = self.template.clone() else {
            anyhow::bail!("no template open");
        };
        self.save_writing = true;
        if let Err(err) = storage::save_template(path, &template) {
            self.record_save_failure(format!("Failed to save: {err}"));
            return Err(err);
        }
        self.disk_stamp = match storage::read_stamp(path) {
            Ok(stamp) => stamp,
            Err(err) => {
                self.record_save_failure(format!("Failed to save: {err}"));
                return Err(err);
            }
        };
        let backup = storage::backup_path_for(path);
        if let Err(err) = std::fs::copy(path, &backup) {
            self.record_save_failure(format!("Failed to write backup: {err}"));
            return Err(anyhow::anyhow!("failed to write backup: {err}"));
        }
        self.save_conflict = false;
        self.finish_successful_save(&template, path, DiskSave::Backup);
        Ok(())
    }

    fn finish_successful_save(
        &mut self,
        template: &Template,
        path: &std::path::Path,
        kind: DiskSave,
    ) {
        self.last_saved_json = serde_json::to_string(template).unwrap_or_default();
        self.dirty = false;
        self.dirty_since = None;
        self.applied_json = None;
        self.save_error = None;
        self.save_writing = false;
        self.save_retry_at = None;
        self.save_backoff = Duration::from_secs(2);
        self.last_disk_save = kind;
        self.path = Some(path.to_path_buf());
        storage::remember_last_template(path);
        self.write_mjml_sidecar();
    }

    fn announce_backup_save(&mut self, path: &std::path::Path) {
        let backup = storage::backup_path_for(path);
        self.push_toast(
            ToastLevel::Success,
            format!("Saved {} and {}", path.display(), backup.display()),
        );
    }

    fn record_save_failure(&mut self, message: String) {
        self.save_writing = false;
        self.save_error = Some(message);
        self.note_save_failed(std::time::Instant::now());
    }

    pub(super) fn note_save_conflict(&mut self) {
        self.save_conflict = true;
        if self.modal.is_none() {
            self.modal = Some(Modal::SaveConflict);
        }
    }

    pub(super) fn reload_from_disk(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        match storage::load_template(&path) {
            Ok(template) => {
                self.adopt_template(template, path);
                self.push_toast(ToastLevel::Success, "Reloaded template.json");
            }
            Err(err) => {
                self.push_toast(ToastLevel::Error, format!("Reload failed: {err}"));
            }
        }
    }

    pub(super) fn save_conflict_copy(&mut self) -> bool {
        let Some(path) = self.path.clone() else {
            return false;
        };
        let Some(template) = self.template.clone() else {
            return false;
        };
        let dest = storage::unused_copy_path(&path);
        match storage::save_template(&dest, &template) {
            Ok(()) => {
                self.push_toast(
                    ToastLevel::Success,
                    format!("Saved a copy at {}", dest.display()),
                );
                true
            }
            Err(err) => {
                self.push_toast(ToastLevel::Error, format!("Save a copy failed: {err}"));
                false
            }
        }
    }

    pub(super) fn retry_failed_save(&mut self) {
        self.save_retry_at = None;
        self.begin_save();
    }

    pub(super) fn copy_after_failed_save(&mut self) {
        if self.save_conflict_copy() {
            self.save_error = None;
            self.save_retry_at = None;
            self.save_backoff = Duration::from_secs(2);
        }
    }

    fn note_save_failed(&mut self, now: std::time::Instant) {
        self.save_retry_at = Some(now + self.save_backoff);
        self.save_backoff = (self.save_backoff * 2).min(Duration::from_secs(8));
    }

    pub(super) fn tick_autosave(&mut self, now: std::time::Instant) -> bool {
        if !self.dirty || self.save_conflict {
            return false;
        }
        if self.save_retry_at.is_some_and(|at| now < at) {
            return false;
        }
        let Some(since) = self.dirty_since else {
            self.dirty_since = Some(now);
            return false;
        };
        if now.duration_since(since) < AUTOSAVE_DEBOUNCE {
            return false;
        }
        let Some(path) = self.path.clone() else {
            return false;
        };
        let Some(template) = self.template.clone() else {
            return false;
        };
        self.save_writing = true;
        match storage::save_template_if_stamp(&path, &template, self.disk_stamp) {
            Ok(stamp) => {
                self.disk_stamp = Some(stamp);
                self.finish_successful_save(&template, &path, DiskSave::Json);
                true
            }
            Err(storage::SaveError::Conflict) => {
                self.save_writing = false;
                self.note_save_conflict();
                self.push_toast(
                    ToastLevel::Warning,
                    "Autosave paused. template.json changed on disk.",
                );
                true
            }
            Err(storage::SaveError::Failed(err)) => {
                self.record_save_failure(format!("Autosave failed: {err}"));
                true
            }
        }
    }

    pub(super) fn begin_save(&mut self) {
        if self.template.is_none() {
            self.push_toast(ToastLevel::Warning, EMPTY_TEMPLATE_HINT);
            return;
        }
        if self.save_conflict {
            self.modal = Some(Modal::SaveConflict);
            return;
        }
        if let Some(path) = self.path.clone() {
            match self.commit_save_with_backup(&path) {
                Ok(()) => self.announce_backup_save(&path),
                Err(_) => {}
            }
            return;
        }
        self.modal = Some(Modal::SavePrompt {
            path: "template.json".to_string(),
            cursor: "template.json".len(),
        });
    }

    pub(super) fn request_quit(&mut self) {
        if matches!(self.modal, Some(Modal::QuitPrompt)) {
            return;
        }
        if !self.dirty && !self.authoring_draft_open() {
            self.should_quit = true;
            return;
        }
        self.quit_hold = Some(QuitHold {
            modal: self.modal.take(),
            paused_form_edit_modal: self.paused_form_edit_modal.take(),
            form_textarea_expanded: self.form_textarea_expanded,
        });
        self.form_textarea_expanded = false;
        self.modal = Some(Modal::QuitPrompt);
    }

    fn authoring_draft_open(&self) -> bool {
        let Some(baseline) = self.form_baseline.clone() else {
            return false;
        };
        let Some((state, drill_stack)) = self.open_authoring_form() else {
            return false;
        };
        let current =
            modals::form_value_fp(&modals::collapse_form(state.clone(), drill_stack.clone()));
        current != baseline
    }

    fn open_authoring_form(
        &self,
    ) -> Option<(
        &crate::tui::editform::EditFormState,
        &Vec<modals::DrillFrame>,
    )> {
        let modal = match &self.modal {
            Some(Modal::FormEdit { .. }) => self.modal.as_ref(),
            Some(Modal::ImagePicker { .. }) => self.paused_form_edit_modal.as_ref(),
            _ => None,
        };
        match modal {
            Some(Modal::FormEdit {
                state, drill_stack, ..
            }) => Some((state, drill_stack)),
            _ => None,
        }
    }

    fn restore_quit_hold(&mut self) {
        if let Some(hold) = self.quit_hold.take() {
            self.modal = hold.modal;
            self.paused_form_edit_modal = hold.paused_form_edit_modal;
            self.form_textarea_expanded = hold.form_textarea_expanded;
        } else {
            self.modal = None;
        }
    }

    fn save_and_quit(&mut self) {
        let Some(hold) = self.quit_hold.take() else {
            self.modal = None;
            self.should_quit = true;
            return;
        };
        if let Err(err) = self.apply_held_authoring(&hold) {
            self.push_toast(ToastLevel::Warning, format!("Save failed: {err}"));
            self.quit_hold = Some(hold);
            self.restore_quit_hold();
            return;
        }
        let Some(path) = self.path.clone() else {
            self.quit_after_save = true;
            self.quit_hold = Some(hold);
            self.modal = Some(Modal::SavePrompt {
                path: "template.json".to_string(),
                cursor: "template.json".len(),
            });
            return;
        };
        self.modal = None;
        match self.commit_save_with_backup(&path) {
            Ok(()) => {
                self.announce_backup_save(&path);
                self.modal = None;
                self.quit_hold = None;
                self.should_quit = true;
            }
            Err(_) => {
                let conflict = self.save_conflict;
                self.quit_hold = Some(hold);
                self.restore_quit_hold();
                if conflict {
                    self.push_toast(
                        ToastLevel::Warning,
                        "template.json changed on disk. Press s to choose Reload, Save a copy, or Overwrite.",
                    );
                }
            }
        }
    }

    fn apply_held_authoring(&mut self, hold: &QuitHold) -> anyhow::Result<()> {
        let Some(Modal::FormEdit {
            state,
            cursor,
            drill_stack,
            ..
        }) = authoring_modal(hold)
        else {
            return Ok(());
        };
        let state = modals::collapse_form(state.clone(), drill_stack.clone());
        let cursor = cursor.clone();
        self.push_undo();
        let applied = match self.template.as_mut() {
            Some(template) => crate::tui::cursor::apply_form(template, &cursor, &state),
            None => anyhow::bail!("no template open"),
        };
        match applied {
            Ok(()) => {
                self.mark_dirty_if_changed();
                Ok(())
            }
            Err(err) => {
                if let Some(prev) = self.undo_stack.pop() {
                    self.template = Some(prev);
                }
                Err(err)
            }
        }
    }

    pub(super) fn template_label(&self) -> String {
        if let Some(name) = self
            .template
            .as_ref()
            .map(|template| template.name.trim())
            .filter(|name| !name.is_empty())
        {
            return name.to_string();
        }
        self.path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "template".to_string())
    }

    fn queue_notice(&mut self, notice: PendingNotice) {
        self.pending_notices.push(notice);
    }

    pub(super) fn flush_pending_notices(&mut self) -> bool {
        if self.modal.is_some() || self.pending_notices.is_empty() {
            return false;
        }
        let notices = std::mem::take(&mut self.pending_notices);
        let mut changed = false;
        for notice in notices {
            match notice {
                PendingNotice::Toast { level, message } => {
                    self.push_toast(level, message);
                    changed = true;
                }
                PendingNotice::Modal(modal) => {
                    self.modal = Some(modal);
                    changed = true;
                }
            }
        }
        changed
    }
}

fn authoring_modal(hold: &QuitHold) -> Option<&Modal> {
    match &hold.modal {
        Some(Modal::FormEdit { .. }) => hold.modal.as_ref(),
        Some(Modal::ImagePicker { .. }) => hold.paused_form_edit_modal.as_ref(),
        _ => None,
    }
}

/// `F1` stays first and quit stays last. Drop `middle` from the end until the line fits.
fn fit_footer(width: u16, dirty: bool, head: &str, middle: &[&str], tail: &str) -> String {
    let limit = width as usize;
    let mut keep = middle.len();
    loop {
        let mut parts = Vec::with_capacity(keep + 2);
        parts.push(head);
        parts.extend_from_slice(&middle[..keep]);
        parts.push(tail);
        let line = footer_line(dirty, &parts);
        if line.chars().count() <= limit || keep == 0 {
            return line;
        }
        keep -= 1;
    }
}

fn footer_line(dirty: bool, parts: &[&str]) -> String {
    let body = parts.join("  ");
    if dirty { format!("*  {body}") } else { body }
}
