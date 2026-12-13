//! Editor window: template outline, validation, and the Settings sheet.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dd_emailforge::model::Template;
use dd_emailforge::starters::StarterKind;
use gpui::{
    App, ClickEvent, Context, FocusHandle, Focusable, FontWeight, IntoElement, KeyDownEvent,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Window, div,
    prelude::*, px, relative,
};
use ldnddev_theme::{EditorKey, EditorOutcome, Palette, ThemeEditor, ThemePicker};

use crate::outline;
use crate::settings::{self, Density, GuiSettings};
use crate::shortcuts;
use crate::theme_load::{self, Chrome};

const PAGES: [&str; 3] = ["Themes", "Window", "Help"];
const THEME_FILE: &str = "dd_emailforge_theme.yml";
const TOAST_TTL: Duration = Duration::from_secs(5);
const WINDOW_ROLE: &str = "This window is an outline and validation tool.";
const WINDOW_LIMIT: &str = "Component editing, preview, and export stay in the terminal editor.";
const WINDOW_OPEN: &str = "This window outlines and validates. Component editing, preview, and export stay in the terminal editor.";

pub struct ShellOptions {
    pub path: Option<PathBuf>,
    pub settings_file: PathBuf,
    pub cwd: PathBuf,
    pub quit_runtime: bool,
}

impl ShellOptions {
    pub fn production(path: Option<PathBuf>) -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            path,
            settings_file: settings::settings_path(),
            cwd,
            quit_runtime: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConfirmKind {
    Quit,
    New,
    Open,
    InitSuggested,
    SaveConflict,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pending {
    None,
    New,
    Open,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToastKind {
    Success,
    Error,
}

#[derive(Clone)]
struct Toast {
    message: String,
    kind: ToastKind,
    created: Instant,
}

struct Sheet {
    picker: ThemePicker,
    editor: Option<ThemeEditor>,
    direct_editor: bool,
    snapshot: Palette,
    label_snapshot: String,
    list_palette: Palette,
    hex_error: Option<String>,
}

pub struct Shell {
    focus: FocusHandle,
    quit_runtime: bool,
    cwd: PathBuf,
    settings_file: PathBuf,
    settings: GuiSettings,
    palette: Palette,
    theme_label: String,
    theme_warning: Option<String>,
    omarchy_paths: ldnddev_theme::OmarchyPaths,
    template: Option<Template>,
    path: Option<PathBuf>,
    loaded_json: String,
    disk_stamp: Option<u64>,
    outline_row: usize,
    validation: Vec<String>,
    validated: bool,
    sheet: Option<Sheet>,
    settings_page: u8,
    settings_row: usize,
    settings_query: String,
    settings_query_on: bool,
    settings_scroll: ScrollHandle,
    outline_scroll: ScrollHandle,
    outline_scroll_target: usize,
    confirm: Option<ConfirmKind>,
    confirm_detail: String,
    suggested_init: Option<PathBuf>,
    pending: Pending,
    toasts: Vec<Toast>,
    toast_timer_armed: bool,
    toast_timer_needed: bool,
    /// `None` looks up `dd_emailforge` on PATH. `Some` is a test override.
    editor_override: Option<Option<PathBuf>>,
    launched_editor: Option<PathBuf>,
    pub quit: bool,
}

impl Shell {
    pub fn open(options: ShellOptions, cx: &mut Context<Self>) -> Self {
        let loaded = theme_load::load_theme();
        let gui = settings::load_from(&options.settings_file);
        let mut shell = Self {
            focus: cx.focus_handle(),
            quit_runtime: options.quit_runtime,
            cwd: options.cwd,
            settings_file: options.settings_file,
            settings: gui,
            palette: loaded.palette,
            theme_label: loaded.label,
            theme_warning: loaded.warning.clone(),
            omarchy_paths: loaded.paths,
            template: None,
            path: None,
            loaded_json: String::new(),
            disk_stamp: None,
            outline_row: 0,
            validation: Vec::new(),
            validated: false,
            sheet: None,
            settings_page: 0,
            settings_row: 0,
            settings_query: String::new(),
            settings_query_on: false,
            settings_scroll: ScrollHandle::new(),
            outline_scroll: ScrollHandle::new(),
            outline_scroll_target: 0,
            confirm: None,
            confirm_detail: String::new(),
            suggested_init: None,
            pending: Pending::None,
            toasts: Vec::new(),
            toast_timer_armed: false,
            toast_timer_needed: false,
            editor_override: None,
            launched_editor: None,
            quit: false,
        };
        if let Some(warning) = loaded.warning {
            shell.toast_err(warning);
        }
        if let Some(path) = options.path {
            shell.load_path(&path);
        }
        shell
    }

    pub fn handle_key(&mut self, key: &str) {
        let key = key.to_ascii_lowercase();
        if self.confirm.is_some() {
            self.confirm_key(&key);
            return;
        }
        if self.sheet.is_some() && is_settings_toggle(&key) {
            self.revert_sheet();
            return;
        }
        if key == "ctrl-q" {
            self.request_quit();
            return;
        }
        if self.sheet.is_some() {
            self.sheet_key(&key);
            return;
        }
        if is_settings_toggle(&key) {
            self.open_sheet();
            return;
        }
        if key == "escape" {
            self.dismiss_errors();
            return;
        }
        match key.as_str() {
            "f3" => self.validate_now(),
            "ctrl-s" => self.save_template(),
            "n" => self.request_new(),
            "o" => self.request_open(),
            "up" => self.move_outline(-1),
            "down" => self.move_outline(1),
            "k" if self.settings.vim_keys => self.move_outline(-1),
            "j" if self.settings.vim_keys => self.move_outline(1),
            "q" => {}
            _ => {}
        }
    }

    #[cfg(test)]
    pub fn visible_text(&self) -> String {
        self.lines().join("\n")
    }

    #[cfg(test)]
    pub fn palette_fingerprint(&self) -> String {
        self.palette
            .colors()
            .iter()
            .map(|(key, color)| format!("{key}:{}", color.to_hex()))
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn set_density(&mut self, density: Density) {
        self.settings.density = density;
        let _ = settings::save_to(&self.settings_file, &self.settings);
    }

    pub fn set_vim_keys(&mut self, on: bool) {
        self.settings.vim_keys = on;
        let _ = settings::save_to(&self.settings_file, &self.settings);
    }

    #[cfg(test)]
    pub fn set_reduced_motion(&mut self, on: bool) {
        self.settings.reduced_motion = on;
        let _ = settings::save_to(&self.settings_file, &self.settings);
    }

    #[cfg(test)]
    pub fn settings_file_path(&self) -> PathBuf {
        self.settings_file.clone()
    }

    #[cfg(test)]
    fn lines(&self) -> Vec<String> {
        let mut lines = vec!["dd_emailforge".to_string(), self.footer_text()];
        if self.confirm.is_some() {
            lines.push(self.confirm_text());
        }
        if self.template.is_none() {
            lines.push(WINDOW_ROLE.to_string());
            lines.push("no template is open".to_string());
            lines.push("n creates a starter".to_string());
            lines.push("o opens a folder".to_string());
            lines.push(WINDOW_LIMIT.to_string());
        } else {
            if let Some(path) = &self.path {
                lines.push(path.display().to_string());
            }
            lines.push(WINDOW_OPEN.to_string());
            for (index, row) in self.outline().iter().enumerate() {
                let mark = if index == self.outline_row { ">" } else { " " };
                lines.push(format!("{mark} {row}"));
            }
        }
        if self.validated {
            lines.push("Validation".to_string());
            if self.validation.is_empty() {
                lines.push("Validation: no errors".to_string());
            } else {
                lines.extend(self.validation.clone());
            }
        }
        for toast in &self.toasts {
            lines.push(toast.message.clone());
            if toast.kind == ToastKind::Error {
                lines.push("Dismiss".to_string());
            }
        }
        if self.sheet.is_some() {
            lines.push("settings-panel:right:70".to_string());
            lines.push("settings-nav:Themes,Window,Help".to_string());
            let page = if !self.settings_query.trim().is_empty() {
                "Results"
            } else {
                PAGES
                    .get(self.settings_page as usize)
                    .copied()
                    .unwrap_or("Themes")
            };
            lines.push(format!("settings-page:{page}"));
            lines.push("Settings".to_string());
            for (index, label) in PAGES.iter().enumerate() {
                let mark = if self.settings_query.trim().is_empty()
                    && self.settings_page as usize == index
                {
                    ">"
                } else {
                    " "
                };
                lines.push(format!("{mark} {label}"));
            }
            if !self.settings_query.trim().is_empty() {
                lines.push("Results".to_string());
                lines.extend(self.settings_results());
            } else if self.settings_page == 1 {
                lines.push(format!("Density {}", self.settings.density.label()));
                lines.push(format!(
                    "Vim keys {}",
                    if self.settings.vim_keys { "on" } else { "off" }
                ));
            } else if self.settings_page == 2 {
                lines.push("Shortcut sheet".to_string());
                lines.extend(shortcuts::lines());
            } else {
                lines.push(format!("Source: {}", self.theme_label));
                let status = self
                    .theme_warning
                    .clone()
                    .unwrap_or_else(|| "OK (loaded cleanly)".to_string());
                lines.push(format!("Status: {status}"));
                if let Some(sheet) = &self.sheet {
                    lines.push(format!("Save to {}", sheet.picker.save_target.label()));
                    if let Some(editor) = &sheet.editor {
                        lines.push("Theme color editor".to_string());
                        for (index, field) in editor.fields.iter().enumerate() {
                            let hex = editor
                                .palette
                                .get(field.key)
                                .map(|color| color.to_hex())
                                .unwrap_or_else(|| "#000000".to_string());
                            let mark = if index == editor.selected { ">" } else { " " };
                            lines.push(format!("{mark} {} {hex}", field.key));
                        }
                        lines.push(format!("Hex: {}", editor.hex_draft));
                        if let Some(err) = &sheet.hex_error {
                            lines.push(err.clone());
                        }
                    } else {
                        lines.push("theme-list:flow".to_string());
                        for (index, row) in sheet.picker.rows.iter().enumerate() {
                            let mark = if index == sheet.picker.selected {
                                ">"
                            } else {
                                " "
                            };
                            lines.push(format!("{mark} {}", theme_row_label(row)));
                        }
                        lines.push("Edit colors".to_string());
                    }
                    lines.push("Save".to_string());
                }
            }
        }
        lines
    }

    fn outline(&self) -> Vec<String> {
        self.template
            .as_ref()
            .map(outline::outline_lines)
            .unwrap_or_default()
    }

    fn footer_text(&self) -> String {
        if self.sheet.is_some() || self.confirm.is_some() {
            "F1: Settings  Esc: Close  Ctrl+Q: Quit".to_string()
        } else if self.editor_bin().is_some() && self.path.is_some() {
            "F1: Settings  Open in terminal editor  Ctrl+Q: Quit".to_string()
        } else {
            "F1: Settings  Ctrl+Q: Quit".to_string()
        }
    }

    fn row_h(&self) -> f32 {
        self.settings.density.row_px()
    }

    fn toast_ok(&mut self, message: impl Into<String>) {
        self.push_toast(message.into(), ToastKind::Success);
        self.toast_timer_needed = true;
    }

    fn toast_err(&mut self, message: impl Into<String>) {
        self.push_toast(message.into(), ToastKind::Error);
    }

    fn push_toast(&mut self, message: String, kind: ToastKind) {
        self.toasts.push(Toast {
            message,
            kind,
            created: Instant::now(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    fn expire_due(&mut self, now: Instant) {
        self.toasts
            .retain(|toast| toast.kind != ToastKind::Success || toast.created + TOAST_TTL > now);
    }

    fn dismiss_errors(&mut self) {
        self.toasts.retain(|toast| toast.kind != ToastKind::Error);
    }

    fn load_path(&mut self, path: &Path) {
        let json = match dd_emailforge::storage::resolve_template_path(path) {
            Ok(json) => json,
            Err(err) => {
                self.toast_err(format!("{err:#}"));
                return;
            }
        };
        match dd_emailforge::storage::load_template(&json) {
            Ok(template) => {
                self.loaded_json = serde_json::to_string(&template).unwrap_or_default();
                self.disk_stamp = dd_emailforge::storage::read_stamp(&json).ok().flatten();
                self.template = Some(template);
                self.path = Some(json.clone());
                self.validation.clear();
                self.validated = false;
                self.select_outline(0);
                if self.quit_runtime {
                    dd_emailforge::storage::remember_last_template(&json);
                }
            }
            Err(err) => self.toast_err(err.to_string()),
        }
    }

    fn template_dirty(&self) -> bool {
        let Some(template) = &self.template else {
            return false;
        };
        match serde_json::to_string(template) {
            Ok(current) => current != self.loaded_json,
            Err(_) => false,
        }
    }

    fn request_quit(&mut self) {
        if self.template_dirty() {
            self.set_confirm(ConfirmKind::Quit);
        } else {
            self.quit = true;
        }
    }

    fn request_new(&mut self) {
        if self.template_dirty() {
            self.set_confirm(ConfirmKind::New);
        } else {
            self.pending = Pending::New;
        }
    }

    fn request_open(&mut self) {
        if self.template_dirty() {
            self.set_confirm(ConfirmKind::Open);
        } else {
            self.pending = Pending::Open;
        }
    }

    fn set_confirm(&mut self, kind: ConfirmKind) {
        self.confirm = Some(kind);
        self.confirm_detail.clear();
        if kind != ConfirmKind::InitSuggested {
            self.suggested_init = None;
        }
    }

    fn clear_confirm(&mut self) {
        self.confirm = None;
        self.confirm_detail.clear();
        self.suggested_init = None;
    }

    fn confirm_text(&self) -> String {
        match self.confirm {
            Some(ConfirmKind::InitSuggested) if !self.confirm_detail.is_empty() => {
                self.confirm_detail.clone()
            }
            Some(kind) => confirm_message(kind).to_string(),
            None => String::new(),
        }
    }

    fn confirm_key(&mut self, key: &str) {
        if self.confirm == Some(ConfirmKind::SaveConflict) {
            self.save_conflict_key(key);
            return;
        }
        match key {
            "enter" | "y" => {
                let kind = self.confirm.take();
                let suggested = self.suggested_init.take();
                self.confirm_detail.clear();
                match kind {
                    Some(ConfirmKind::Quit) => self.quit = true,
                    Some(ConfirmKind::New) => self.pending = Pending::New,
                    Some(ConfirmKind::Open) => self.pending = Pending::Open,
                    Some(ConfirmKind::InitSuggested) => {
                        if let Some(path) = suggested {
                            self.create_starter(&path);
                        }
                    }
                    Some(ConfirmKind::SaveConflict) | None => {}
                }
            }
            "escape" | "n" => self.clear_confirm(),
            "ctrl-q" if self.confirm == Some(ConfirmKind::Quit) => {
                self.clear_confirm();
                self.quit = true;
            }
            _ => {}
        }
    }

    fn create_starter(&mut self, path: &Path) {
        match dd_emailforge::starters::init_template_dir(path, StarterKind::Welcome) {
            Ok(json) => self.load_path(&json),
            Err(err) => {
                if let Some(conflict) = err.downcast_ref::<dd_emailforge::starters::InitConflict>()
                {
                    self.suggested_init = Some(conflict.suggested.clone());
                    self.confirm_detail = format!(
                        "In the way: {}. Create {} instead?",
                        conflict.names.join(", "),
                        conflict.suggested.display()
                    );
                    self.confirm = Some(ConfirmKind::InitSuggested);
                } else {
                    self.toast_err(format!("{err:#}"));
                }
            }
        }
    }

    #[cfg(test)]
    pub fn create_starter_at(&mut self, path: &Path) {
        self.create_starter(path);
    }

    fn save_template(&mut self) {
        let Some(template) = self.template.clone() else {
            self.toast_ok("No template open. n creates a starter and o opens a folder.");
            return;
        };
        let Some(path) = self.path.clone() else {
            self.toast_ok("No path to save.");
            return;
        };
        match dd_emailforge::storage::save_template_if_stamp(&path, &template, self.disk_stamp) {
            Ok(stamp) => {
                self.disk_stamp = Some(stamp);
                self.loaded_json = serde_json::to_string(&template).unwrap_or_default();
                self.toast_ok(format!("Saved {}", path.display()));
            }
            Err(dd_emailforge::storage::SaveError::Conflict) => {
                self.suggested_init = None;
                self.confirm_detail.clear();
                self.confirm = Some(ConfirmKind::SaveConflict);
            }
            Err(err) => self.toast_err(format!("Failed to save: {err:#}")),
        }
    }

    fn save_conflict_key(&mut self, key: &str) {
        match key {
            "r" => self.reload_from_disk(),
            "c" => self.save_conflict_copy(),
            "o" => self.overwrite_template(),
            "escape" => self.clear_confirm(),
            _ => {}
        }
    }

    fn reload_from_disk(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        match dd_emailforge::storage::load_template(&path) {
            Ok(template) => {
                self.loaded_json = serde_json::to_string(&template).unwrap_or_default();
                self.disk_stamp = dd_emailforge::storage::read_stamp(&path).ok().flatten();
                self.template = Some(template);
                self.outline_row = 0;
                self.validation.clear();
                self.validated = false;
                self.clear_confirm();
                self.toast_ok("Reloaded template.json");
            }
            Err(err) => self.toast_err(format!("Reload failed: {err}")),
        }
    }

    fn save_conflict_copy(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let Some(template) = self.template.clone() else {
            return;
        };
        let dest = dd_emailforge::storage::unused_copy_path(&path);
        match dd_emailforge::storage::save_template(&dest, &template) {
            Ok(()) => self.toast_ok(format!("Saved a copy at {}", dest.display())),
            Err(err) => self.toast_err(format!("Save a copy failed: {err:#}")),
        }
    }

    fn overwrite_template(&mut self) {
        let Some(template) = self.template.clone() else {
            return;
        };
        let Some(path) = self.path.clone() else {
            return;
        };
        match dd_emailforge::storage::save_template(&path, &template) {
            Ok(()) => {
                self.disk_stamp = dd_emailforge::storage::read_stamp(&path).ok().flatten();
                self.loaded_json = serde_json::to_string(&template).unwrap_or_default();
                self.clear_confirm();
                self.toast_ok(format!("Overwrote {}", path.display()));
            }
            Err(err) => self.toast_err(format!("Overwrite failed: {err:#}")),
        }
    }

    #[cfg(test)]
    pub fn template_name(&self) -> Option<String> {
        self.template.as_ref().map(|template| template.name.clone())
    }

    #[cfg(test)]
    pub fn open_path(&mut self, path: &Path) {
        self.load_path(path);
    }

    #[cfg(test)]
    pub fn outline_len(&self) -> usize {
        self.outline().len()
    }

    #[cfg(test)]
    pub fn outline_row_index(&self) -> usize {
        self.outline_row
    }

    #[cfg(test)]
    pub fn scroll_target(&self) -> usize {
        self.outline_scroll_target
    }

    #[cfg(test)]
    pub fn click_row(&mut self, index: usize) {
        self.select_outline(index);
    }

    #[cfg(test)]
    pub fn row_scroll_index(&self, row: usize) -> usize {
        self.row_child_index(row)
    }

    #[cfg(test)]
    pub fn advance_toasts(&mut self, by: Duration) {
        self.expire_due(Instant::now() + by);
    }

    #[cfg(test)]
    pub fn toast_messages(&self) -> Vec<String> {
        self.toasts
            .iter()
            .map(|toast| toast.message.clone())
            .collect()
    }

    #[cfg(test)]
    pub fn force_editor(&mut self, bin: Option<PathBuf>) {
        self.editor_override = Some(bin);
    }

    #[cfg(test)]
    pub fn open_terminal_editor_now(&mut self) {
        self.open_terminal_editor();
    }

    #[cfg(test)]
    pub fn launched_template(&self) -> Option<PathBuf> {
        self.launched_editor.clone()
    }

    fn validate_now(&mut self) {
        let Some(template) = &self.template else {
            self.toast_ok("No template open. n creates a starter and o opens a folder.");
            return;
        };
        let root = self
            .path
            .as_ref()
            .map(|path| dd_emailforge::storage::template_root(path));
        let report =
            dd_emailforge::validate::validate_template_with_root(template, root.as_deref());
        let mut lines = Vec::new();
        for err in &report.errors {
            lines.push(format!("- {err}"));
        }
        for warn in &report.warnings {
            lines.push(format!("warning: {warn}"));
        }
        let count = report.errors.len();
        self.validation = lines;
        self.validated = true;
        if let Some(index) = self.first_issue_child() {
            self.outline_scroll_target = index;
            self.outline_scroll.scroll_to_item(index);
        }
        if count == 0 {
            self.toast_ok("Validation: no errors");
        } else {
            self.toast_err(format!("Validation: {count} errors"));
        }
    }

    fn move_outline(&mut self, delta: i32) {
        let len = self.outline().len() as i32;
        if len == 0 {
            return;
        }
        let next = (self.outline_row as i32 + delta).clamp(0, len - 1) as usize;
        self.select_outline(next);
    }

    fn select_outline(&mut self, index: usize) {
        let len = self.outline().len();
        if len == 0 {
            return;
        }
        self.outline_row = index.min(len - 1);
        let child = self.row_child_index(self.outline_row);
        self.outline_scroll_target = child;
        self.outline_scroll.scroll_to_item(child);
    }

    fn shows_path(&self) -> bool {
        self.path
            .as_ref()
            .is_some_and(|path| !path.as_os_str().is_empty())
    }

    fn row_child_index(&self, row: usize) -> usize {
        usize::from(self.shows_path()) + usize::from(self.template.is_some()) + row
    }

    fn first_issue_child(&self) -> Option<usize> {
        if !self.validated || self.validation.is_empty() || self.template.is_none() {
            return None;
        }
        Some(self.row_child_index(self.outline().len()) + 1)
    }

    fn open_sheet(&mut self) {
        if self.sheet.is_some() {
            return;
        }
        let snapshot = self.palette.clone();
        let picker = ThemePicker::new(
            snapshot.clone(),
            theme_load::theme_extras(),
            self.omarchy_paths.clone(),
        );
        let direct = !picker.lists_omarchy();
        let editor = if direct {
            Some(editor_from(&picker))
        } else {
            None
        };
        let label_snapshot = self.theme_label.clone();
        self.sheet = Some(Sheet {
            list_palette: picker.palette.clone(),
            picker,
            editor,
            direct_editor: direct,
            snapshot,
            label_snapshot,
            hex_error: None,
        });
        self.settings_page = 0;
        self.settings_row = 0;
        self.settings_query.clear();
        self.settings_query_on = false;
    }

    fn revert_sheet(&mut self) {
        if let Some(sheet) = self.sheet.take() {
            self.palette = sheet.snapshot;
            self.theme_label = sheet.label_snapshot;
        }
        self.settings_query.clear();
        self.settings_query_on = false;
    }

    fn editing_hex(&self) -> bool {
        self.sheet
            .as_ref()
            .and_then(|sheet| sheet.editor.as_ref())
            .is_some_and(|editor| editor.editing_hex)
    }

    fn sheet_key(&mut self, key: &str) {
        if self.settings_query_on {
            self.query_key(key);
            return;
        }
        if key == "/" && !self.editing_hex() {
            self.settings_query_on = true;
            self.settings_query.clear();
            self.settings_row = 0;
            return;
        }
        if let Some(dir) = page_dir(key, self.editing_hex()) {
            self.jump_page(dir);
            return;
        }
        if self.settings_page == 0 && key == "t" && !self.editing_hex() {
            self.toggle_save_target();
            return;
        }
        if self.settings_page == 0
            && self
                .sheet
                .as_ref()
                .is_some_and(|sheet| sheet.editor.is_some())
        {
            self.editor_key(key);
            return;
        }
        let vim = self.settings.vim_keys;
        if self.settings_page == 0 {
            match key {
                "escape" => self.sheet_escape(),
                "enter" => self.apply_theme(),
                "e" => self.open_color_editor(),
                "s" | "y" => self.save_theme(),
                "up" => self.move_theme(-1),
                "down" => self.move_theme(1),
                "pageup" => self.move_theme(-8),
                "pagedown" => self.move_theme(8),
                "k" if vim => self.move_theme(-1),
                "j" if vim => self.move_theme(1),
                "g" if vim => self.move_theme_edge(true),
                "shift-g" if vim => self.move_theme_edge(false),
                _ => {}
            }
            return;
        }
        if self.settings_page == 1 {
            let last = 1usize;
            match key {
                "escape" => self.sheet_escape(),
                "up" => self.settings_row = self.settings_row.saturating_sub(1),
                "down" => self.settings_row = (self.settings_row + 1).min(last),
                "k" if vim => self.settings_row = self.settings_row.saturating_sub(1),
                "j" if vim => self.settings_row = (self.settings_row + 1).min(last),
                "enter" => self.activate_window_row(),
                _ => {}
            }
            return;
        }
        if key == "escape" {
            self.sheet_escape();
        }
    }

    fn sheet_escape(&mut self) {
        if self
            .sheet
            .as_ref()
            .is_some_and(|sheet| sheet.editor.is_some())
        {
            let was_hex = self.editing_hex();
            let outcome = self.editor_handle(EditorKey::Esc);
            if was_hex && matches!(outcome, Some(EditorOutcome::None)) {
                return;
            }
            if matches!(outcome, Some(EditorOutcome::Closed { .. })) {
                let direct = self.sheet.as_ref().is_some_and(|sheet| sheet.direct_editor);
                let list = self.sheet.as_ref().map(|sheet| sheet.list_palette.clone());
                if let Some(sheet) = &mut self.sheet {
                    sheet.editor = None;
                    sheet.hex_error = None;
                }
                if direct {
                    self.revert_sheet();
                } else if let Some(list) = list {
                    self.palette = list;
                }
                return;
            }
        }
        if self.settings_query_on || !self.settings_query.trim().is_empty() {
            self.settings_query.clear();
            self.settings_query_on = false;
            return;
        }
        self.revert_sheet();
    }

    fn jump_page(&mut self, dir: i32) {
        let next = (self.settings_page as i32 + dir).clamp(0, (PAGES.len() - 1) as i32) as u8;
        if next != self.settings_page {
            self.settings_page = next;
            self.settings_row = 0;
        }
    }

    fn query_key(&mut self, key: &str) {
        match key {
            "escape" => {
                self.settings_query_on = false;
                self.settings_query.clear();
                self.settings_row = 0;
            }
            "backspace" => {
                self.settings_query.pop();
                self.settings_row = 0;
            }
            "enter" => self.activate_result(),
            "up" => self.settings_row = self.settings_row.saturating_sub(1),
            "down" => {
                let count = self.settings_results().len();
                if count > 0 {
                    self.settings_row = (self.settings_row + 1).min(count - 1);
                }
            }
            other if other.chars().count() == 1 && !other.chars().any(|ch| ch.is_control()) => {
                self.settings_query.push_str(other);
                self.settings_row = 0;
            }
            _ => {}
        }
    }

    fn settings_results(&self) -> Vec<String> {
        let query = self.settings_query.trim().to_ascii_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        if let Some(sheet) = &self.sheet {
            for row in &sheet.picker.rows {
                let label = theme_row_label(row);
                if label.to_ascii_lowercase().contains(&query) {
                    hits.push(label);
                }
            }
        }
        for label in ["Density", "Vim keys"] {
            if label.to_ascii_lowercase().contains(&query) {
                hits.push(label.to_string());
            }
        }
        for row in shortcuts::rows() {
            if row.action.to_ascii_lowercase().contains(&query) {
                hits.push(row.action.to_string());
            }
        }
        hits
    }

    fn activate_result(&mut self) {
        let Some(label) = self.settings_results().get(self.settings_row).cloned() else {
            return;
        };
        self.settings_query_on = false;
        self.settings_query.clear();
        if label == "Density" || label == "Vim keys" {
            self.settings_page = 1;
            self.settings_row = usize::from(label == "Vim keys");
            self.activate_window_row();
            return;
        }
        if let Some(sheet) = &self.sheet
            && let Some(index) = sheet
                .picker
                .rows
                .iter()
                .position(|row| theme_row_label(row) == label)
        {
            self.settings_page = 0;
            self.choose_theme(index);
            return;
        }
        self.settings_page = 2;
        self.settings_row = 0;
    }

    fn activate_window_row(&mut self) {
        if self.settings_row == 0 {
            self.set_density(self.settings.density.toggled());
        } else {
            self.set_vim_keys(!self.settings.vim_keys);
        }
    }

    fn choose_theme(&mut self, index: usize) {
        if self
            .sheet
            .as_ref()
            .is_some_and(|sheet| sheet.editor.is_some())
        {
            return;
        }
        if let Some(sheet) = &mut self.sheet {
            sheet.picker.select(index);
            let _ = sheet.picker.preview_selected();
        }
        self.install_picker_palette();
        self.settings_scroll.scroll_to_item(index);
    }

    fn move_theme(&mut self, delta: i32) {
        let next = {
            let Some(sheet) = &mut self.sheet else {
                return;
            };
            if sheet.editor.is_some() {
                return;
            }
            let len = sheet.picker.rows.len() as i32;
            if len == 0 {
                return;
            }
            let next = (sheet.picker.selected as i32 + delta).clamp(0, len - 1) as usize;
            sheet.picker.select(next);
            let _ = sheet.picker.preview_selected();
            next
        };
        self.install_picker_palette();
        self.settings_scroll.scroll_to_item(next);
    }

    fn move_theme_edge(&mut self, first: bool) {
        let next = {
            let Some(sheet) = &mut self.sheet else {
                return;
            };
            let last = sheet.picker.rows.len().saturating_sub(1);
            let next = if first { 0 } else { last };
            sheet.picker.select(next);
            let _ = sheet.picker.preview_selected();
            next
        };
        self.install_picker_palette();
        self.settings_scroll.scroll_to_item(next);
    }

    fn apply_theme(&mut self) {
        if let Some(sheet) = &mut self.sheet {
            if sheet.editor.is_some() {
                return;
            }
            let _ = sheet.picker.preview_selected();
        }
        self.install_picker_palette();
    }

    fn install_picker_palette(&mut self) {
        if let Some(sheet) = &self.sheet {
            self.palette = sheet.picker.palette.clone();
            self.theme_label = sheet
                .picker
                .rows
                .get(sheet.picker.selected)
                .map(theme_row_label)
                .unwrap_or_else(|| self.theme_label.clone());
        }
    }

    fn toggle_save_target(&mut self) {
        let Some(sheet) = &mut self.sheet else {
            return;
        };
        sheet.picker.save_target = sheet.picker.save_target.toggled();
        let target = sheet.picker.save_target;
        if let Some(editor) = &mut sheet.editor {
            editor.save_target = target;
        }
    }

    fn open_color_editor(&mut self) {
        let Some(sheet) = &mut self.sheet else {
            return;
        };
        if sheet.editor.is_some() {
            return;
        }
        sheet.list_palette = sheet.picker.palette.clone();
        sheet.editor = Some(editor_from(&sheet.picker));
        sheet.hex_error = None;
    }

    fn editor_key(&mut self, key: &str) {
        let shift = key.starts_with("shift-");
        let Some(editor_key) = editor_key_from(key, self.settings.vim_keys) else {
            return;
        };
        let outcome = self.editor_handle_shift(editor_key, shift);
        match outcome {
            Some(EditorOutcome::RequestSave) => self.save_theme(),
            Some(EditorOutcome::Closed { .. }) => {
                let direct = self.sheet.as_ref().is_some_and(|sheet| sheet.direct_editor);
                let list = self.sheet.as_ref().map(|sheet| sheet.list_palette.clone());
                if let Some(sheet) = &mut self.sheet {
                    sheet.editor = None;
                    sheet.hex_error = None;
                }
                if direct {
                    self.revert_sheet();
                } else if let Some(list) = list {
                    self.palette = list;
                }
            }
            Some(EditorOutcome::HexError(message)) => {
                if let Some(sheet) = &mut self.sheet {
                    sheet.hex_error = Some(message);
                }
            }
            Some(EditorOutcome::PaletteChanged) => {
                if let Some(sheet) = &mut self.sheet {
                    if let Some(editor) = &sheet.editor {
                        let palette = editor.palette.clone();
                        sheet.picker.palette = palette.clone();
                        self.palette = palette;
                    }
                    sheet.hex_error = None;
                }
            }
            Some(EditorOutcome::None) | None => {
                if let Some(sheet) = &mut self.sheet
                    && sheet
                        .editor
                        .as_ref()
                        .is_some_and(|editor| editor.editing_hex)
                {
                    sheet.hex_error = None;
                }
            }
        }
    }

    fn editor_handle(&mut self, key: EditorKey) -> Option<EditorOutcome> {
        self.editor_handle_shift(key, false)
    }

    fn editor_handle_shift(&mut self, key: EditorKey, shift: bool) -> Option<EditorOutcome> {
        self.sheet
            .as_mut()
            .and_then(|sheet| sheet.editor.as_mut())
            .map(|editor| editor.handle(key, shift))
    }

    fn save_theme(&mut self) {
        let Some(sheet) = &self.sheet else {
            return;
        };
        let palette = sheet
            .editor
            .as_ref()
            .map(|editor| editor.palette.clone())
            .unwrap_or_else(|| sheet.picker.palette.clone());
        let target = sheet
            .editor
            .as_ref()
            .map(|editor| editor.save_target)
            .unwrap_or(sheet.picker.save_target);
        match ldnddev_theme::save_theme(
            &palette,
            &self.cwd,
            THEME_FILE,
            target,
            ldnddev_theme::default_config_home().as_deref(),
            &theme_load::theme_fields(),
        ) {
            Ok(path) => {
                self.theme_label = target.label().to_string();
                self.toast_ok(format!("Theme saved ({})", path.display()));
            }
            Err(err) => self.toast_err(format!("Theme save failed: {err}")),
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        self.handle_key(&chord(event));
        self.flush_pending(cx);
        if self.toast_timer_needed {
            self.arm_toast_timer(cx);
        }
        if self.quit && self.quit_runtime {
            cx.quit();
        }
    }

    fn arm_toast_timer(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) || self.toast_timer_armed {
            self.toast_timer_needed = false;
            return;
        }
        self.toast_timer_armed = true;
        self.toast_timer_needed = false;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                let keep = this.update(cx, |shell, cx| {
                    shell.expire_due(Instant::now());
                    cx.notify();
                    shell
                        .toasts
                        .iter()
                        .any(|toast| toast.kind == ToastKind::Success)
                });
                if !matches!(keep, Ok(true)) {
                    break;
                }
            }
            let _ = this.update(cx, |shell, _| shell.toast_timer_armed = false);
        })
        .detach();
    }

    fn editor_bin(&self) -> Option<PathBuf> {
        if let Some(forced) = &self.editor_override {
            return forced.clone();
        }
        find_on_path("dd_emailforge")
    }

    fn open_terminal_editor(&mut self) {
        let Some(bin) = self.editor_bin() else {
            self.toast_err("The terminal editor is not on PATH.");
            return;
        };
        let Some(path) = self.path.clone() else {
            self.toast_ok("No template open. n creates a starter and o opens a folder.");
            return;
        };
        match self.launch_terminal_editor(&bin, &path) {
            Ok(()) => self.toast_ok("Opened in the terminal editor."),
            Err(err) => self.toast_err(format!("Could not open the terminal editor: {err}")),
        }
    }

    fn launch_terminal_editor(&mut self, bin: &Path, template: &Path) -> Result<(), String> {
        #[cfg(test)]
        {
            let _ = bin;
            self.launched_editor = Some(template.to_path_buf());
            return Ok(());
        }
        #[cfg(not(test))]
        {
            spawn_in_terminal(bin, template)
        }
    }

    fn flush_pending(&mut self, cx: &mut Context<Self>) {
        let pending = self.pending;
        self.pending = Pending::None;
        match pending {
            Pending::New => self.prompt_new(cx),
            Pending::Open => self.prompt_open(cx),
            Pending::None => {}
        }
    }

    fn prompt_new(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("New template folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell.create_starter(&path);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn prompt_open(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: true,
            multiple: false,
            prompt: Some("Open template folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |shell, cx| {
                shell.load_path(&path);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focus.is_focused(window) {
            self.focus.focus(window, cx);
        }
        let colors = theme_load::chrome(&self.palette);
        let row_h = self.row_h();
        let footer = self.footer_text();
        let outline = self.outline();
        let outline_row = self.outline_row;
        let empty = self.template.is_none();
        let path = self
            .path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        let validation = self.validation.clone();
        let validated = self.validated;
        let toasts = self.toasts.clone();
        let confirm = self.confirm;
        let confirm_body = self.confirm_text();
        let sheet = self.sheet_view();
        let page = self.settings_page;
        let query = self.settings_query.clone();
        let scroll = self.settings_scroll.clone();
        let outline_scroll = self.outline_scroll.clone();
        if self.toast_timer_needed {
            self.arm_toast_timer(cx);
        }

        div()
            .id("shell")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _, cx| {
                shell.on_key_down(event, cx);
                cx.notify();
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(colors.base)
            .text_color(colors.text)
            .text_size(px(13.0))
            .child(band(
                "dd_emailforge",
                row_h,
                colors.raised,
                colors.text,
                colors.border,
            ))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .relative()
                    .overflow_hidden()
                    .child(outline_body(
                        cx,
                        empty,
                        &path,
                        &outline,
                        outline_row,
                        validated,
                        &validation,
                        &outline_scroll,
                        colors,
                    )),
            )
            .child(footer_bar(
                &footer,
                row_h,
                colors.raised,
                colors.secondary,
                colors.border,
                cx,
            ))
            .when(!toasts.is_empty(), |shell| {
                shell.child(toast_stack(&toasts, colors, cx))
            })
            .when(confirm.is_some(), |shell| {
                shell.child(confirm_box(&confirm_body, colors, cx))
            })
            .when(sheet.is_some(), |shell| {
                shell.child(settings_panel(
                    cx,
                    sheet.as_ref().unwrap(),
                    page,
                    &query,
                    row_h,
                    &scroll,
                    colors,
                ))
            })
    }
}

struct SheetView {
    page_name: String,
    nav_on: [bool; 3],
    source: String,
    status: String,
    save_label: String,
    themes: Vec<(usize, String, bool)>,
    colors: Option<ColorView>,
    direct: bool,
    density: String,
    vim: String,
    window_row: usize,
    query: String,
    results: Vec<String>,
    result_row: usize,
}

struct ColorView {
    rows: Vec<(usize, String, bool)>,
    hex: String,
    error: Option<String>,
}

impl Shell {
    fn sheet_view(&self) -> Option<SheetView> {
        let sheet = self.sheet.as_ref()?;
        let page_name = if !self.settings_query.trim().is_empty() {
            "Results".to_string()
        } else {
            PAGES
                .get(self.settings_page as usize)
                .copied()
                .unwrap_or("Themes")
                .to_string()
        };
        let mut nav_on = [false; 3];
        if self.settings_query.trim().is_empty()
            && let Some(flag) = nav_on.get_mut(self.settings_page as usize)
        {
            *flag = true;
        }
        let colors = sheet.editor.as_ref().map(|editor| ColorView {
            rows: editor
                .fields
                .iter()
                .enumerate()
                .map(|(index, field)| {
                    let hex = editor
                        .palette
                        .get(field.key)
                        .map(|color| color.to_hex())
                        .unwrap_or_else(|| "#000000".to_string());
                    (
                        index,
                        format!("{} {hex}", field.key),
                        index == editor.selected,
                    )
                })
                .collect(),
            hex: editor.hex_draft.clone(),
            error: sheet.hex_error.clone(),
        });
        Some(SheetView {
            page_name,
            nav_on,
            source: self.theme_label.clone(),
            status: self
                .theme_warning
                .clone()
                .unwrap_or_else(|| "OK (loaded cleanly)".to_string()),
            save_label: sheet.picker.save_target.label().to_string(),
            themes: sheet
                .picker
                .rows
                .iter()
                .enumerate()
                .map(|(index, row)| (index, theme_row_label(row), index == sheet.picker.selected))
                .collect(),
            colors,
            direct: sheet.direct_editor,
            density: self.settings.density.label().to_string(),
            vim: if self.settings.vim_keys { "on" } else { "off" }.to_string(),
            window_row: self.settings_row,
            query: self.settings_query.clone(),
            results: self.settings_results(),
            result_row: self.settings_row,
        })
    }
}

fn band(text: &str, height: f32, bg: gpui::Hsla, fg: gpui::Hsla, border: gpui::Hsla) -> gpui::Div {
    div()
        .h(px(height))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .flex()
        .items_center()
        .bg(bg)
        .text_color(fg)
        .border_b_1()
        .border_color(border)
        .font_weight(FontWeight::BOLD)
        .child(text.to_string())
}

fn outline_body(
    cx: &mut Context<Shell>,
    empty: bool,
    path: &str,
    outline: &[String],
    selected: usize,
    validated: bool,
    validation: &[String],
    scroll: &ScrollHandle,
    colors: Chrome,
) -> gpui::Stateful<gpui::Div> {
    let mut column = div()
        .id("outline-scroll")
        .track_scroll(scroll)
        .absolute()
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .p(px(8.0))
        .gap(px(2.0));
    if empty {
        column = column
            .child(line(WINDOW_ROLE, colors.text))
            .child(line("no template is open", colors.text))
            .child(line("n creates a starter", colors.secondary))
            .child(line("o opens a folder", colors.secondary))
            .child(line(WINDOW_LIMIT, colors.secondary));
    } else {
        if !path.is_empty() {
            column = column.child(line(path, colors.secondary));
        }
        column = column.child(line(WINDOW_OPEN, colors.secondary));
        for (index, row) in outline.iter().enumerate() {
            let on = index == selected;
            column = column.child(
                div()
                    .id(("outline-row", index))
                    .h(px(28.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .when(on, |row| row.bg(colors.selected).text_color(colors.text))
                    .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                        shell.select_outline(index);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(row.clone()),
            );
        }
    }
    if validated {
        column = column.child(line("Validation", colors.text));
        if validation.is_empty() {
            column = column.child(line("Validation: no errors", colors.secondary));
        } else {
            for row in validation {
                column = column.child(line(row, colors.secondary));
            }
        }
    }
    column
}

fn line(text: &str, color: gpui::Hsla) -> gpui::Div {
    div().text_color(color).child(text.to_string())
}

fn toast_stack(toasts: &[Toast], colors: Chrome, cx: &mut Context<Shell>) -> gpui::Div {
    let mut stack = div()
        .absolute()
        .bottom(px(36.0))
        .left(px(12.0))
        .flex()
        .flex_col()
        .gap(px(4.0));
    for (index, toast) in toasts.iter().enumerate() {
        let error = toast.kind == ToastKind::Error;
        stack = stack.child(
            div()
                .id(("toast", index))
                .px(px(8.0))
                .py(px(4.0))
                .bg(colors.panel)
                .border_1()
                .border_color(colors.accent)
                .text_color(colors.text)
                .cursor_pointer()
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    if shell
                        .toasts
                        .get(index)
                        .is_some_and(|toast| toast.kind == ToastKind::Error)
                    {
                        shell.toasts.remove(index);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(toast.message.clone())
                .when(error, |row| row.child("  Dismiss")),
        );
    }
    stack
}

fn footer_bar(
    text: &str,
    height: f32,
    bg: gpui::Hsla,
    fg: gpui::Hsla,
    border: gpui::Hsla,
    cx: &mut Context<Shell>,
) -> gpui::Div {
    let mut row = div()
        .h(px(height))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .flex()
        .items_center()
        .bg(bg)
        .text_color(fg)
        .border_b_1()
        .border_color(border)
        .font_weight(FontWeight::BOLD);
    if let Some((head, tail)) = text.split_once("Open in terminal editor") {
        row = row
            .child(head.to_string())
            .child(
                div()
                    .id("open-terminal")
                    .cursor_pointer()
                    .text_color(fg)
                    .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                        shell.open_terminal_editor();
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child("Open in terminal editor"),
            )
            .child(tail.to_string());
    } else {
        row = row.child(text.to_string());
    }
    row
}

fn confirm_box(
    message: &str,
    colors: Chrome,
    cx: &mut Context<Shell>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id("confirm-scrim")
        .absolute()
        .top(px(28.0))
        .bottom(px(28.0))
        .left(px(0.0))
        .right(px(0.0))
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .on_click(cx.listener(|_shell, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
        }))
        .child(
            div()
                .id("quit-confirm")
                .w(px(420.0))
                .p(px(16.0))
                .bg(colors.panel)
                .border_1()
                .border_color(colors.border)
                .text_color(colors.text)
                .child(message.to_string())
                .child(div().h(px(8.0)))
                .child("Enter confirms. Esc cancels.".to_string()),
        )
}

fn settings_panel(
    cx: &mut Context<Shell>,
    sheet: &SheetView,
    page: u8,
    query: &str,
    row_h: f32,
    scroll: &ScrollHandle,
    colors: Chrome,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id("settings-panel")
        .occlude()
        .absolute()
        .top(px(row_h))
        .right(px(0.0))
        .bottom(px(row_h))
        .w(relative(0.7))
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(colors.panel)
        .text_color(colors.text)
        .border_l_1()
        .border_color(colors.border)
        .on_click(cx.listener(|_shell, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
        }))
        .child(settings_header(cx, colors))
        .child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_row()
                .overflow_hidden()
                .child(settings_nav(cx, sheet, colors))
                .child(settings_page(cx, sheet, page, query, scroll, colors)),
        )
}

fn settings_header(cx: &mut Context<Shell>, colors: Chrome) -> gpui::Div {
    div()
        .h(px(48.0))
        .px(px(16.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .border_b_1()
        .border_color(colors.border)
        .child("Settings")
        .child(div().flex_1())
        .child(div().text_color(colors.secondary).child("F1"))
        .child(
            div()
                .id("settings-close")
                .px(px(8.0))
                .cursor_pointer()
                .child("Close")
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.revert_sheet();
                    cx.stop_propagation();
                    cx.notify();
                })),
        )
}

fn settings_nav(cx: &mut Context<Shell>, sheet: &SheetView, colors: Chrome) -> gpui::Div {
    let query = if sheet.query.is_empty() {
        "Search".to_string()
    } else {
        sheet.query.clone()
    };
    let mut column = div()
        .w(px(200.0))
        .h_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .border_r_1()
        .border_color(colors.border)
        .child(
            div()
                .id("settings-search")
                .h(px(36.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .text_color(colors.secondary)
                .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                    shell.settings_query_on = true;
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(query),
        );
    for (index, label) in PAGES.iter().enumerate() {
        let on = sheet.nav_on[index];
        let mark = if on { ">" } else { " " };
        let nav = index as u8;
        column = column.child(
            div()
                .id(("settings-nav", index))
                .h(px(32.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(on, |row| row.bg(colors.selected))
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.settings_page = nav;
                    shell.settings_row = 0;
                    shell.settings_query.clear();
                    shell.settings_query_on = false;
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(format!("{mark} {label}")),
        );
    }
    column
}

fn settings_page(
    cx: &mut Context<Shell>,
    sheet: &SheetView,
    page: u8,
    query: &str,
    scroll: &ScrollHandle,
    colors: Chrome,
) -> gpui::Div {
    let hint = if !query.trim().is_empty() {
        "type to filter    up/down move    Enter    Esc clear"
    } else if page == 0 && sheet.colors.is_some() {
        "j/k move    y save    t target    Esc back"
    } else if page == 2 {
        "Esc close"
    } else if page == 0 {
        "j/k move    Enter    t target    e colors    y save    Esc revert"
    } else {
        "j/k move    Enter    Esc close"
    };
    div()
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .h(px(28.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .font_weight(FontWeight::BOLD)
                .bg(colors.raised)
                .border_b_1()
                .border_color(colors.border)
                .child(sheet.page_name.clone()),
        )
        .child(
            div()
                .px(px(8.0))
                .py(px(4.0))
                .text_color(colors.secondary)
                .child(hint.to_string()),
        )
        .child(settings_scroll(cx, sheet, page, query, scroll, colors))
}

fn settings_scroll(
    cx: &mut Context<Shell>,
    sheet: &SheetView,
    page: u8,
    query: &str,
    scroll: &ScrollHandle,
    colors: Chrome,
) -> gpui::Stateful<gpui::Div> {
    let mut body = div()
        .id("settings-scroll")
        .track_scroll(scroll)
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .p(px(8.0));
    if !query.trim().is_empty() {
        for (index, label) in sheet.results.iter().enumerate() {
            let on = index == sheet.result_row;
            body = body.child(text_row(("settings-result", index), label, on, colors));
        }
        return body;
    }
    if page == 1 {
        return body
            .child(outlined(
                "Density",
                colors,
                div()
                    .flex()
                    .flex_col()
                    .child(choice_row(
                        cx,
                        "density-comfortable",
                        "Comfortable",
                        sheet.density == "Comfortable",
                        sheet.window_row == 0,
                        colors,
                        |shell| shell.set_density(Density::Comfortable),
                    ))
                    .child(choice_row(
                        cx,
                        "density-compact",
                        "Compact",
                        sheet.density == "Compact",
                        false,
                        colors,
                        |shell| shell.set_density(Density::Compact),
                    )),
            ))
            .child(div().h(px(12.0)))
            .child(outlined(
                "Vim",
                colors,
                div().flex().flex_col().child(choice_row(
                    cx,
                    "vim-keys",
                    &format!("Vim keys {}", sheet.vim),
                    sheet.window_row == 1,
                    sheet.window_row == 1,
                    colors,
                    |shell| shell.set_vim_keys(!shell.settings.vim_keys),
                )),
            ));
    }
    if page == 2 {
        return body.child(outlined(
            "Keyboard shortcuts",
            colors,
            shortcut_column(colors),
        ));
    }
    if let Some(colors_view) = &sheet.colors {
        return body.child(outlined(
            "Colors",
            colors,
            div()
                .flex()
                .flex_col()
                .children(colors_view.rows.iter().map(|(index, label, on)| {
                    let index = *index;
                    div()
                        .id(("color-row", index))
                        .h(px(28.0))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .when(*on, |row| row.bg(colors.selected))
                        .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                            if let Some(editor) =
                                shell.sheet.as_mut().and_then(|sheet| sheet.editor.as_mut())
                            {
                                editor.select(index);
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }))
                        .child(label.clone())
                }))
                .child(line(&format!("Hex: {}", colors_view.hex), colors.text))
                .when(colors_view.error.is_some(), |col| {
                    col.child(line(
                        colors_view.error.as_deref().unwrap_or(""),
                        colors.accent,
                    ))
                })
                .child(line(
                    if sheet.direct { "Revert" } else { "Back" },
                    colors.secondary,
                )),
        ));
    }
    for (index, label, on) in &sheet.themes {
        let index = *index;
        body = body.child(
            div()
                .id(("theme-row", index))
                .h(px(28.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .cursor_pointer()
                .when(*on, |row| row.bg(colors.selected))
                .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
                    shell.choose_theme(index);
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(label.clone()),
        );
    }
    body.child(line(
        &format!("Source: {} · Status: {}", sheet.source, sheet.status),
        colors.secondary,
    ))
    .child(line(&format!("Save to {}", sheet.save_label), colors.text))
    .child(
        div()
            .id("edit-colors")
            .h(px(28.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                shell.open_color_editor();
                cx.stop_propagation();
                cx.notify();
            }))
            .child("Edit colors"),
    )
    .child(
        div()
            .id("save-theme")
            .h(px(28.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_click(cx.listener(|shell, _: &ClickEvent, _, cx| {
                shell.save_theme();
                cx.stop_propagation();
                cx.notify();
            }))
            .child("Save"),
    )
}

fn shortcut_column(colors: Chrome) -> gpui::Div {
    let mut column = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(line("GUI key, then TUI key.", colors.secondary));
    for row in shortcuts::lines() {
        column = column.child(
            div()
                .h(px(24.0))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(row),
        );
    }
    column
}

fn outlined(title: &str, colors: Chrome, body: gpui::Div) -> gpui::Div {
    div()
        .w_full()
        .border_1()
        .border_color(colors.border)
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(28.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .bg(colors.raised)
                .text_color(colors.text)
                .font_weight(FontWeight::BOLD)
                .border_b_1()
                .border_color(colors.border)
                .child(title.to_string()),
        )
        .child(div().p(px(8.0)).child(body))
}

fn choice_row(
    cx: &mut Context<Shell>,
    id: &'static str,
    label: &str,
    on: bool,
    selected: bool,
    colors: Chrome,
    apply: fn(&mut Shell),
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(28.0))
        .px(px(8.0))
        .flex()
        .items_center()
        .cursor_pointer()
        .when(on || selected, |row| row.bg(colors.selected))
        .on_click(cx.listener(move |shell, _: &ClickEvent, _, cx| {
            apply(shell);
            cx.stop_propagation();
            cx.notify();
        }))
        .child(label.to_string())
}

fn text_row(
    id: (&'static str, usize),
    label: &str,
    on: bool,
    colors: Chrome,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(28.0))
        .px(px(8.0))
        .flex()
        .items_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .when(on, |row| row.bg(colors.selected))
        .child(label.to_string())
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|dir| {
        let candidate = dir.join(name);
        is_executable(&candidate).then_some(candidate)
    })
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

#[cfg(not(test))]
fn spawn_in_terminal(bin: &Path, template: &Path) -> Result<(), String> {
    let mut command = if let Some(term) = std::env::var_os("TERMINAL") {
        let mut command = std::process::Command::new(term);
        command.arg("-e");
        command
    } else if let Some(term) = [
        "x-terminal-emulator",
        "ghostty",
        "kitty",
        "alacritty",
        "foot",
        "gnome-terminal",
        "konsole",
        "xterm",
    ]
    .into_iter()
    .find(|term| find_on_path(term).is_some())
    {
        let mut command = std::process::Command::new(term);
        if term == "gnome-terminal" {
            command.arg("--");
        } else {
            command.arg("-e");
        }
        command
    } else if find_on_path("wezterm").is_some() {
        let mut command = std::process::Command::new("wezterm");
        command.args(["start", "--"]);
        command
    } else {
        return Err("no terminal emulator found".into());
    };
    command
        .arg(bin)
        .arg(template)
        .spawn()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

fn confirm_message(kind: ConfirmKind) -> &'static str {
    match kind {
        ConfirmKind::Quit => "Unsaved changes. Quit anyway?",
        ConfirmKind::New => "Unsaved changes. New template anyway?",
        ConfirmKind::Open => "Unsaved changes. Open another template anyway?",
        ConfirmKind::InitSuggested => "Create the template in a new folder?",
        ConfirmKind::SaveConflict => {
            "template.json changed on disk. r Reload, c Save a copy, o Overwrite, Esc keep editing."
        }
    }
}

fn is_settings_toggle(key: &str) -> bool {
    matches!(key, "f1" | "f2" | "ctrl-/" | "ctrl-,")
}

fn page_dir(key: &str, editing_hex: bool) -> Option<i32> {
    match key {
        "tab" => Some(1),
        "shift-tab" | "backtab" => Some(-1),
        "]" if !editing_hex => Some(1),
        "[" if !editing_hex => Some(-1),
        _ => None,
    }
}

fn editor_from(picker: &ThemePicker) -> ThemeEditor {
    let mut editor = ThemeEditor::new(picker.palette.clone(), theme_load::theme_extras());
    editor.save_target = picker.save_target;
    editor
}

fn editor_key_from(key: &str, vim: bool) -> Option<EditorKey> {
    let shift = key.starts_with("shift-");
    let bare = key.strip_prefix("shift-").unwrap_or(key);
    match bare {
        "escape" => Some(EditorKey::Esc),
        "enter" => Some(EditorKey::Enter),
        "backspace" => Some(EditorKey::Backspace),
        "tab" => Some(EditorKey::Tab),
        "up" => Some(EditorKey::Up),
        "down" => Some(EditorKey::Down),
        "left" => Some(EditorKey::Left),
        "right" => Some(EditorKey::Right),
        "h" => Some(EditorKey::Char('h')),
        "l" => Some(EditorKey::Char('l')),
        "j" if vim => Some(EditorKey::Char('j')),
        "k" if vim => Some(EditorKey::Char('k')),
        "s" | "y" => Some(EditorKey::Char('s')),
        "r" if shift => Some(EditorKey::Char('R')),
        "g" if shift => Some(EditorKey::Char('G')),
        "-" | "_" => Some(EditorKey::Char('-')),
        "=" | "+" => Some(EditorKey::Char('+')),
        "[" => Some(EditorKey::Char('[')),
        "]" => Some(EditorKey::Char(']')),
        other if other.chars().count() == 1 && !other.chars().any(|ch| ch.is_control()) => {
            other.chars().next().map(EditorKey::Char)
        }
        _ => None,
    }
}

fn theme_row_label(row: &ldnddev_theme::PickerRow) -> String {
    match row {
        ldnddev_theme::PickerRow::Follow { name } => format!("Follow desktop {name}"),
        ldnddev_theme::PickerRow::Theme(theme) => {
            format!("{} {}", theme.name, theme.mode.label())
        }
        ldnddev_theme::PickerRow::Custom => "Custom built-in".to_string(),
    }
}

fn chord(event: &KeyDownEvent) -> String {
    let mut parts = Vec::new();
    let mods = event.keystroke.modifiers;
    if mods.control || mods.platform {
        parts.push("ctrl".to_string());
    }
    if mods.shift {
        parts.push("shift".to_string());
    }
    if mods.alt {
        parts.push("alt".to_string());
    }
    parts.push(event.keystroke.key.to_ascii_lowercase());
    parts.join("-")
}
