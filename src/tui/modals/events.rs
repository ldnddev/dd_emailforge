use super::super::*;

fn same_issue(a: &crate::validate::ValidateIssue, b: &crate::validate::ValidateIssue) -> bool {
    a.loc == b.loc && a.field == b.field && a.message == b.message
}

fn insert_pasted_path(path: &mut String, cursor: &mut usize, text: &str) {
    let insert = crate::tui::form_textarea::sanitize_paste(text, false);
    let (new_path, pos) = crate::tui::form_textarea::insert_str(path, *cursor, &insert);
    *path = new_path;
    *cursor = pos;
}

/// Home, End, arrows, Backspace, Delete, typing, and Ctrl+U clear.
fn edit_path(path: String, cursor: usize, key: event::KeyEvent) -> (String, usize) {
    use crate::tui::form_textarea::{
        delete_char_after, delete_char_before, insert_char, move_left, move_right,
    };
    match key.code {
        KeyCode::Home => (path, 0),
        KeyCode::End => {
            let end = path.len();
            (path, end)
        }
        KeyCode::Left => {
            let next = move_left(&path, cursor);
            (path, next)
        }
        KeyCode::Right => {
            let next = move_right(&path, cursor);
            (path, next)
        }
        KeyCode::Backspace => delete_char_before(&path, cursor),
        KeyCode::Delete => delete_char_after(&path, cursor),
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => (String::new(), 0),
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            insert_char(&path, cursor, c)
        }
        _ => (path, cursor),
    }
}

impl App {
    pub(in crate::tui) fn handle_modal_event(&mut self, evt: Event) -> Option<ModalResult> {
        let _ = self.modal.as_ref()?;

        if let Event::Mouse(m) = &evt {
            if matches!(self.modal, Some(Modal::FormEdit { .. })) {
                return self.handle_form_edit_mouse(*m);
            }
            return Some(ModalResult::Continue);
        }

        if let Event::Paste(text) = &evt {
            return self.handle_modal_paste(text);
        }

        if let Event::Key(key) = &evt {
            if matches!(key.code, KeyCode::F(1) | KeyCode::F(2))
                && !matches!(
                    self.modal,
                    Some(Modal::ConfirmPrompt { .. } | Modal::QuitPrompt)
                )
            {
                self.toggle_settings();
                return Some(ModalResult::Continue);
            }
            if key.code == KeyCode::Char('q') && key.modifiers.contains(KeyModifiers::CONTROL) {
                self.request_quit();
                return Some(ModalResult::Continue);
            }
            let key = *key;
            return match self.modal.as_ref()? {
                Modal::LoadError { .. } => self.handle_load_error_event(key),
                Modal::SavePrompt { .. } => self.handle_save_prompt_event(key),
                Modal::OpenPrompt { .. } => self.handle_open_prompt_event(key),
                Modal::NewPrompt { .. } => self.handle_new_prompt_event(key),
                Modal::ConfirmPrompt { .. } => self.handle_confirm_prompt_event(key),
                Modal::SaveConflict => self.handle_save_conflict_event(key),
                Modal::QuitPrompt => self.handle_quit_prompt_event(key),
                Modal::ValidationErrors { .. } => self.handle_validation_errors_event(key),
                Modal::MjmlMissing { .. } => self.handle_load_error_event(key),
                Modal::MjmlCompileError { .. } => self.handle_compile_error_event(key),
                Modal::FormEdit { .. } => self.handle_form_edit_event(key),
                Modal::ComponentPicker { .. } => self.handle_component_picker_event(key),
                Modal::ImagePicker { .. } => self.handle_image_picker_event(key),
            };
        }
        Some(ModalResult::Continue)
    }

    fn handle_modal_paste(&mut self, text: &str) -> Option<ModalResult> {
        if matches!(self.modal, Some(Modal::ComponentPicker { .. })) {
            let Some(Modal::ComponentPicker { mut query, .. }) = self.modal.take() else {
                return Some(ModalResult::Continue);
            };
            query.push_str(&crate::tui::form_textarea::sanitize_paste(text, false));
            let class = crate::tui::component_kind::classify(
                self.template.as_ref(),
                &self
                    .selected_tree_id()
                    .unwrap_or(crate::tui::tree::TreeId::Body),
            );
            let rows = crate::tui::component_kind::picker_rows(class, &query);
            let selected = crate::tui::component_kind::first_kind_index(&rows);
            self.modal = Some(Modal::ComponentPicker { query, selected });
            return Some(ModalResult::Continue);
        }
        match self.modal.as_mut() {
            Some(Modal::SavePrompt { path, cursor }) => {
                insert_pasted_path(path, cursor, text);
                Some(ModalResult::Continue)
            }
            Some(Modal::OpenPrompt { path, cursor }) => {
                insert_pasted_path(path, cursor, text);
                Some(ModalResult::Continue)
            }
            Some(Modal::NewPrompt { path, cursor, .. }) => {
                insert_pasted_path(path, cursor, text);
                Some(ModalResult::Continue)
            }
            Some(Modal::FormEdit { .. }) => self.paste_into_form_edit(text),
            Some(Modal::ImagePicker { state }) => {
                state
                    .filter
                    .push_str(&crate::tui::form_textarea::sanitize_paste(text, false));
                state.selected = 0;
                Some(ModalResult::Continue)
            }
            _ => Some(ModalResult::Continue),
        }
    }

    fn handle_load_error_event(&mut self, key: event::KeyEvent) -> Option<ModalResult> {
        match key.code {
            KeyCode::Enter | KeyCode::Esc => {
                self.modal = None;
                Some(ModalResult::CloseSuccess)
            }
            _ => Some(ModalResult::Continue),
        }
    }

    fn handle_save_prompt_event(&mut self, key: event::KeyEvent) -> Option<ModalResult> {
        let (path, cursor) = if let Some(Modal::SavePrompt { path, cursor }) = self.modal.take() {
            (path, cursor)
        } else {
            return Some(ModalResult::CloseCancel);
        };

        match key.code {
            KeyCode::Esc => {
                self.push_toast(ToastLevel::Info, "Save cancelled.");
                if self.quit_after_save {
                    self.quit_after_save = false;
                    self.restore_quit_hold();
                }
                Some(ModalResult::CloseCancel)
            }
            KeyCode::Enter | KeyCode::Char('s')
                if key.modifiers.contains(KeyModifiers::CONTROL) || key.code == KeyCode::Enter =>
            {
                let raw = path.trim();
                if raw.is_empty() {
                    self.push_toast(ToastLevel::Warning, "Save path cannot be empty.");
                    self.modal = Some(Modal::SavePrompt { path, cursor });
                    Some(ModalResult::Continue)
                } else {
                    let path_buf = std::path::PathBuf::from(raw);
                    if let Err(e) = self.commit_save_with_backup(&path_buf) {
                        self.push_toast(ToastLevel::Error, format!("Failed to save: {e}"));
                        self.modal = Some(Modal::SavePrompt { path, cursor });
                        Some(ModalResult::Continue)
                    } else {
                        self.announce_backup_save(&path_buf);
                        if self.quit_after_save {
                            self.quit_after_save = false;
                            self.quit_hold = None;
                            self.should_quit = true;
                        }
                        Some(ModalResult::CloseSuccess)
                    }
                }
            }
            _ => {
                let (path, cursor) = edit_path(path, cursor, key);
                self.modal = Some(Modal::SavePrompt { path, cursor });
                Some(ModalResult::Continue)
            }
        }
    }

    fn handle_confirm_prompt_event(&mut self, key: event::KeyEvent) -> Option<ModalResult> {
        let kind = match &self.modal {
            Some(Modal::ConfirmPrompt { on_confirm, .. }) => *on_confirm,
            _ => return Some(ModalResult::CloseCancel),
        };
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                match kind {
                    ConfirmKind::NewUnsaved => self.open_new_prompt(),
                    ConfirmKind::OpenUnsaved => self.open_open_prompt(),
                }
                Some(ModalResult::CloseSuccess)
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                self.modal = None;
                self.push_toast(ToastLevel::Info, "Cancelled.");
                Some(ModalResult::CloseCancel)
            }
            _ => Some(ModalResult::Continue),
        }
    }

    fn handle_quit_prompt_event(&mut self, key: event::KeyEvent) -> Option<ModalResult> {
        match key.code {
            KeyCode::Char('s') | KeyCode::Char('S') => {
                self.save_and_quit();
                Some(ModalResult::Continue)
            }
            KeyCode::Char('d') | KeyCode::Char('D') => {
                self.quit_hold = None;
                self.modal = None;
                self.should_quit = true;
                Some(ModalResult::CloseSuccess)
            }
            KeyCode::Esc => {
                self.restore_quit_hold();
                Some(ModalResult::CloseCancel)
            }
            _ => Some(ModalResult::Continue),
        }
    }

    fn handle_save_conflict_event(&mut self, key: event::KeyEvent) -> Option<ModalResult> {
        match key.code {
            KeyCode::Char('r') | KeyCode::Char('R') => {
                self.modal = None;
                self.reload_from_disk();
                Some(ModalResult::CloseSuccess)
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                self.save_conflict_copy();
                Some(ModalResult::Continue)
            }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                let Some(path) = self.path.clone() else {
                    return Some(ModalResult::Continue);
                };
                match self.commit_save_overwrite(&path) {
                    Ok(()) => {
                        self.modal = None;
                        self.push_toast(
                            ToastLevel::Success,
                            format!("Overwrote {}", path.display()),
                        );
                        Some(ModalResult::CloseSuccess)
                    }
                    Err(err) => {
                        self.push_toast(ToastLevel::Error, format!("Overwrite failed: {err}"));
                        self.modal = Some(Modal::SaveConflict);
                        Some(ModalResult::Continue)
                    }
                }
            }
            KeyCode::Esc => {
                self.modal = None;
                self.push_toast(
                    ToastLevel::Info,
                    "Autosave stays paused. s chooses Reload, Save a copy, or Overwrite.",
                );
                Some(ModalResult::CloseCancel)
            }
            _ => Some(ModalResult::Continue),
        }
    }

    fn handle_validation_errors_event(&mut self, key: event::KeyEvent) -> Option<ModalResult> {
        let (issues_len, scroll) = match &self.modal {
            Some(Modal::ValidationErrors {
                issues,
                scroll_offset,
                ..
            }) => (issues.len(), *scroll_offset),
            _ => return Some(ModalResult::CloseCancel),
        };
        match key.code {
            KeyCode::Enter => {
                let issue = match &self.modal {
                    Some(Modal::ValidationErrors {
                        issues,
                        scroll_offset,
                        ..
                    }) => issues.get(*scroll_offset).cloned(),
                    _ => None,
                };
                if let Some(issue) = issue {
                    self.validation_resume = Some(scroll);
                    self.jump_to_issue(&issue);
                    if !matches!(self.modal, Some(Modal::FormEdit { .. })) {
                        self.validation_resume = None;
                    }
                } else {
                    self.validation_resume = None;
                    self.modal = None;
                }
                Some(ModalResult::CloseSuccess)
            }
            KeyCode::Esc => {
                self.validation_resume = None;
                self.modal = None;
                Some(ModalResult::CloseSuccess)
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(Modal::ValidationErrors { scroll_offset, .. }) = self.modal.as_mut() {
                    *scroll_offset = scroll_offset.saturating_sub(1);
                }
                Some(ModalResult::Continue)
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(Modal::ValidationErrors { scroll_offset, .. }) = self.modal.as_mut() {
                    if scroll + 1 < issues_len.max(1) {
                        *scroll_offset += 1;
                    }
                }
                Some(ModalResult::Continue)
            }
            KeyCode::PageUp => {
                if let Some(Modal::ValidationErrors { scroll_offset, .. }) = self.modal.as_mut() {
                    *scroll_offset = scroll_offset.saturating_sub(5);
                }
                Some(ModalResult::Continue)
            }
            KeyCode::PageDown => {
                if let Some(Modal::ValidationErrors { scroll_offset, .. }) = self.modal.as_mut() {
                    *scroll_offset = (scroll + 5).min(issues_len.saturating_sub(1));
                }
                Some(ModalResult::Continue)
            }
            _ => Some(ModalResult::Continue),
        }
    }

    fn handle_compile_error_event(&mut self, key: event::KeyEvent) -> Option<ModalResult> {
        match key.code {
            KeyCode::Enter | KeyCode::Esc => {
                self.modal = None;
                Some(ModalResult::CloseSuccess)
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Some(Modal::MjmlCompileError { scroll, .. }) = self.modal.as_mut() {
                    *scroll = scroll.saturating_add(1);
                }
                Some(ModalResult::Continue)
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Some(Modal::MjmlCompileError { scroll, .. }) = self.modal.as_mut() {
                    *scroll = scroll.saturating_sub(1);
                }
                Some(ModalResult::Continue)
            }
            _ => Some(ModalResult::Continue),
        }
    }

    /// Show a report. Returns true when errors should stop preview or export.
    /// Warnings stay in the report instead of expiring as toasts, and do not stop the action.
    pub(in crate::tui) fn present_report(
        &mut self,
        report: &crate::validate::ValidateReport,
        status: &str,
    ) -> bool {
        let blocked = !report.errors.is_empty();
        if report.errors.is_empty() && report.warnings.is_empty() {
            return false;
        }
        let mut issues = report.errors.clone();
        issues.extend(report.warnings.iter().cloned());
        self.modal = Some(Modal::ValidationErrors {
            issues,
            scroll_offset: 0,
            status: status.to_string(),
        });
        blocked
    }

    pub(in crate::tui) fn open_validation_modal(&mut self) {
        self.open_validation_modal_at(0);
    }

    pub(in crate::tui) fn resume_validation_report(&mut self) {
        let Some(index) = self.validation_resume else {
            return;
        };
        self.open_validation_modal_at(index);
    }

    fn open_validation_modal_at(&mut self, index: usize) {
        let Some(template) = self.template.clone() else {
            self.push_toast(ToastLevel::Warning, super::super::EMPTY_TEMPLATE_HINT);
            return;
        };
        let root = self.path.as_ref().map(|p| crate::storage::template_root(p));
        let preview = crate::validate::validate_template_with_root(&template, root.as_deref());
        let export = crate::validate::validate_template_for_export(&template, root.as_deref());
        let preview_blocked = !preview.errors.is_empty();
        let export_blocked = !export.errors.is_empty();
        let mut issues = preview.errors;
        for err in export.errors {
            if !issues.iter().any(|seen| same_issue(seen, &err)) {
                issues.push(err);
            }
        }
        for warn in preview.warnings {
            let covered = issues.iter().any(|seen| {
                seen.field.is_some() && seen.loc == warn.loc && seen.field == warn.field
            });
            if !covered {
                issues.push(warn);
            }
        }
        let status = match (preview_blocked, export_blocked) {
            (false, false) => "Ready to preview. Ready to export.",
            (false, true) => "Ready to preview. Not ready to export.",
            (true, false) => "Not ready to preview. Ready to export.",
            (true, true) => "Not ready to preview or export.",
        };
        if issues.is_empty() {
            self.validation_resume = None;
            self.modal = None;
            self.push_toast(ToastLevel::Success, status);
            return;
        }
        let scroll_offset = index.min(issues.len() - 1);
        self.modal = Some(Modal::ValidationErrors {
            issues,
            scroll_offset,
            status: status.to_string(),
        });
    }

    fn handle_open_prompt_event(&mut self, key: event::KeyEvent) -> Option<ModalResult> {
        let (path, cursor) = if let Some(Modal::OpenPrompt { path, cursor }) = self.modal.take() {
            (path, cursor)
        } else {
            return Some(ModalResult::CloseCancel);
        };
        match key.code {
            KeyCode::Esc => {
                self.push_toast(ToastLevel::Info, "Open cancelled.");
                Some(ModalResult::CloseCancel)
            }
            KeyCode::Enter => {
                self.submit_open(path);
                Some(ModalResult::Continue)
            }
            _ => {
                let (path, cursor) = edit_path(path, cursor, key);
                self.modal = Some(Modal::OpenPrompt { path, cursor });
                Some(ModalResult::Continue)
            }
        }
    }

    fn handle_new_prompt_event(&mut self, key: event::KeyEvent) -> Option<ModalResult> {
        let (path, cursor, starter) = if let Some(Modal::NewPrompt {
            path,
            cursor,
            starter,
        }) = self.modal.take()
        {
            (path, cursor, starter)
        } else {
            return Some(ModalResult::CloseCancel);
        };
        match key.code {
            KeyCode::Esc => {
                self.push_toast(ToastLevel::Info, "New cancelled.");
                Some(ModalResult::CloseCancel)
            }
            KeyCode::Enter => {
                self.submit_new(path, starter);
                Some(ModalResult::Continue)
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let old_default = format!("./{}", starter.as_str());
                let replaced = path.trim() == old_default;
                let starter = if key.code == KeyCode::BackTab {
                    starter.prev()
                } else {
                    starter.next()
                };
                let path = if replaced {
                    format!("./{}", starter.as_str())
                } else {
                    path
                };
                let cursor = if replaced {
                    path.len()
                } else {
                    cursor.min(path.len())
                };
                self.modal = Some(Modal::NewPrompt {
                    path,
                    cursor,
                    starter,
                });
                Some(ModalResult::Continue)
            }
            _ => {
                let (path, cursor) = edit_path(path, cursor, key);
                self.modal = Some(Modal::NewPrompt {
                    path,
                    cursor,
                    starter,
                });
                Some(ModalResult::Continue)
            }
        }
    }
}
