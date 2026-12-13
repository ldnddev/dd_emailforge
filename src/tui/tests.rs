use super::*;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn send_key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_event(Event::Key(KeyEvent::new(code, modifiers)))
        .expect("key event should be handled");
}

fn send_paste(app: &mut App, text: &str) {
    app.handle_event(Event::Paste(text.to_string()))
        .expect("paste event should be handled");
}

fn send_key_kind(app: &mut App, code: KeyCode, modifiers: KeyModifiers, kind: KeyEventKind) {
    app.handle_event(Event::Key(KeyEvent::new_with_kind(code, modifiers, kind)))
        .expect("key event should be handled");
}

fn send_mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    app.handle_event(Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }))
    .expect("mouse event should be handled");
}

fn chrome_app() -> App {
    let mut app = App::new(AppTheme::default(), "default".to_string(), None, None, None);
    // No Omarchy themes here, so F2 opens the hex editor directly.
    app.omarchy_paths = ldnddev_theme::OmarchyPaths::from_root(std::path::Path::new(
        "/nonexistent/dd_emailforge_omarchy",
    ));
    app
}

fn frame_text(app: &mut App) -> String {
    frame_text_sized(app, 120, 40)
}

fn frame_text_sized(app: &mut App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let buf = terminal.backend().buffer();
    let mut out = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

fn app_with_template() -> App {
    App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(crate::model::Template::minimal()),
        None,
    )
}

#[test]
fn f1_opens_and_closes() {
    let mut app = chrome_app();
    let before = color_to_hex(app.theme.base_background);
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(app.show_theme);
    assert_eq!(app.settings_nav, 0);
    assert!(app.theme_editor.is_some());
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    assert_ne!(color_to_hex(app.theme.base_background), before);
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(!app.show_theme);
    assert!(app.theme_editor.is_none());
    assert_eq!(color_to_hex(app.theme.base_background), before);
}

#[test]
fn f2_opens_and_closes_with_f2_and_esc() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(app.show_theme);
    assert_eq!(app.settings_nav, 0);
    assert_eq!(app.help_scroll, 0);
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(!app.show_theme);
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(app.show_theme);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.show_theme);
}

#[test]
fn f2_scroll_keys_update_theme_scroll() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(app.theme_editor.is_some());
    send_key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(app.theme_editor.as_ref().unwrap().selected, 1);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.theme_editor.is_none());
}

#[test]
fn f2_lists_omarchy_themes_and_esc_reverts() {
    let dir = std::env::temp_dir().join(format!("dd_emailforge_f2_omarchy_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let src = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("crates/ldnddev_theme/tests/fixtures/omarchy/tokyo-night/colors.toml");
    std::fs::create_dir_all(dir.join("stock/tokyo-night")).expect("mkdir");
    std::fs::copy(&src, dir.join("stock/tokyo-night/colors.toml")).expect("copy");
    std::fs::create_dir_all(dir.join("state/theme")).expect("state");
    std::fs::write(dir.join("state/theme.name"), "tokyo-night\n").expect("name");
    std::fs::copy(&src, dir.join("state/theme/colors.toml")).expect("current");

    let mut app = chrome_app();
    app.omarchy_paths = ldnddev_theme::OmarchyPaths::from_root(&dir);
    let before = color_to_hex(app.theme.body_background);
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(app.show_theme);
    assert!(app.theme_picker.is_some());
    assert!(app.theme_editor.is_none());
    let picker = app.theme_picker.as_ref().unwrap();
    assert!(matches!(
        picker.rows[picker.selected],
        ldnddev_theme::PickerRow::Custom
    ));
    let listed = frame_text(&mut app);
    assert!(listed.contains("Settings"), "{listed}");
    assert!(listed.contains("Themes"), "{listed}");
    assert!(listed.contains("Custom"), "{listed}");
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(color_to_hex(app.theme.body_background), before);
    send_key(&mut app, KeyCode::Char('g'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(color_to_hex(app.theme.body_background), "#1A1B26");
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::NONE);
    assert!(app.theme_editor.is_some());
    assert!(app.theme_picker.is_some());
    let editing = frame_text(&mut app);
    assert!(editing.contains("Enter edit"), "{editing}");
    assert!(editing.contains("base_background"), "{editing}");
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.show_theme);
    assert!(app.theme_editor.is_none());
    assert!(app.theme_picker.is_some());
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(app.settings_nav, super::SETTINGS_HELP);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.show_theme);
    assert_eq!(color_to_hex(app.theme.body_background), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn focus_refreshes_followed_theme_without_reshuffling_header() {
    let mut app = chrome_app();
    app.header_copy = "PINNED HEADER".into();
    assert!(!reports_change(&mut app, Event::FocusGained));
    assert_eq!(app.header_copy, "PINNED HEADER");

    app.show_theme = true;
    app.theme.omarchy = Some(ldnddev_theme::OmarchyChoice::Follow);
    app.follow_stamp = Some("stale".into());
    assert!(!reports_change(&mut app, Event::FocusGained));
    assert!(matches!(
        app.theme.omarchy,
        Some(ldnddev_theme::OmarchyChoice::Follow)
    ));
    app.show_theme = false;

    app.follow_stamp = ldnddev_theme::follow_stamp(&app.omarchy_paths);
    assert!(!reports_change(&mut app, Event::FocusGained));

    app.follow_stamp = Some("stale".into());
    assert!(reports_change(&mut app, Event::FocusGained));
    assert_eq!(app.header_copy, "PINNED HEADER");
    assert_eq!(
        app.follow_stamp,
        ldnddev_theme::follow_stamp(&app.omarchy_paths)
    );
}

#[test]
fn ctrl_q_quits() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(app.should_quit);
}

#[test]
fn ctrl_q_quits_while_settings_is_open() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(app.show_theme);
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(app.should_quit);
}

#[test]
fn settings_sheet_leaves_the_body_visible() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    let text = frame_text(&mut app);
    assert!(text.contains("n New or o Open"), "{text}");
    assert!(text.contains("Settings"), "{text}");
    assert!(text.contains("Themes"), "{text}");
    assert!(text.contains("Help"), "{text}");
    assert!(
        !text.contains("F1:Help") && !text.contains("F1: Help"),
        "{text}"
    );
}

#[test]
fn t_toggles_save_target_and_page_down_keeps_the_row() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(
        app.theme_editor.as_ref().unwrap().save_target,
        ldnddev_theme::ThemeSaveTarget::Global
    );
    send_key(&mut app, KeyCode::Char('t'), KeyModifiers::NONE);
    assert_eq!(
        app.theme_editor.as_ref().unwrap().save_target,
        ldnddev_theme::ThemeSaveTarget::Local
    );
    let backend = TestBackend::new(80, 16);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let selected = app.theme_editor.as_ref().unwrap().selected;
    send_key(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
    assert!(app.help_scroll > 0);
    assert_eq!(app.theme_editor.as_ref().unwrap().selected, selected);
}

#[test]
fn footer_sheet_or_modal_names_f1_esc_and_quit() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert_eq!(app.footer_hint(40), "F1:Settings  Esc:Close  ^Q:Quit");
    assert_eq!(
        app.footer_hint(80),
        "F1: Settings  Esc: Close  Ctrl+Q: Quit"
    );
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    assert!(app.modal.is_some());
    assert_eq!(app.footer_hint(79), "F1:Settings  Esc:Close  ^Q:Quit");
    assert_eq!(
        app.footer_hint(80),
        "F1: Settings  Esc: Close  Ctrl+Q: Quit"
    );
}

#[test]
fn uninstall_leaves_the_theme_file() {
    let script = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/install.sh"))
        .expect("install.sh");
    assert!(
        script.contains("leaves\ndd_emailforge_theme.yml"),
        "usage should say the theme file stays"
    );
    let uninstall = script.split("do_uninstall()").nth(1).expect("do_uninstall");
    let uninstall = uninstall
        .split("# ---- dispatch")
        .next()
        .expect("uninstall body");
    assert!(
        !uninstall.contains("rm -f \"$theme_dst\""),
        "uninstall must not delete the theme"
    );
    assert!(
        uninstall.contains("Left $theme_dst in place."),
        "uninstall should say the theme stays"
    );
}

#[test]
fn q_without_modifiers_does_not_quit() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::NONE);
    assert!(!app.should_quit);
}

#[test]
fn footer_hint_starts_with_f1_settings_and_ctrl_q() {
    let app = chrome_app();
    for width in [40u16, 80, 160] {
        let hint = app.footer_hint(width);
        assert!(
            hint.starts_with("F1 Settings")
                || hint.starts_with("F1:Settings")
                || hint.starts_with("F1: Settings"),
            "width {width}: {hint}"
        );
        assert!(
            hint.contains("^Q Quit") || hint.contains("^Q:Quit") || hint.contains("Ctrl+Q: Quit"),
            "width {width}: {hint}"
        );
        assert!(
            !hint.contains("F1:Help") && !hint.contains("F1: Help"),
            "{hint}"
        );
        assert!(
            !hint.contains("q:Quit") || hint.contains("Ctrl+Q: Quit"),
            "bare q:Quit must not appear, width {width}: {hint}"
        );
        let stripped = hint
            .replace("C-q:Quit", "")
            .replace("Ctrl+Q: Quit", "")
            .replace("Ctrl+Q:Quit", "");
        assert!(!stripped.contains("q:Quit"), "width {width}: {hint}");
        assert!(!hint.to_lowercase().contains("error"), "{hint}");
        assert!(!hint.to_lowercase().contains("warning"), "{hint}");
    }
}

#[test]
fn footer_wide_includes_check_preview_and_export() {
    let mut app = app_with_template();
    app.selected_row = body_row(&app);
    let hint = app.footer_hint(180);
    assert!(hint.contains("F3 Check"), "{hint}");
    assert!(hint.contains("p Preview"), "{hint}");
    assert!(hint.contains("⇧E Export"), "{hint}");
    assert!(hint.contains("u Undo"), "{hint}");
    assert!(!hint.contains("mouse"), "{hint}");
    assert!(hint.chars().count() <= 180, "{hint}");
}

#[test]
fn empty_shell_has_no_ghost_tree() {
    let mut app = chrome_app();
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let text = buffer_text(&terminal);
    assert!(text.contains("n New or o Open"), "{text}");
    assert!(
        text.contains(crate::starters::StarterKind::Welcome.summary()),
        "{text}"
    );
    assert!(!text.contains("No template open."), "{text}");
    assert!(!text.contains("[HEAD]"), "{text}");
    assert!(!text.contains("mj-head"), "{text}");
    assert!(text.contains("Details"), "{text}");
}

#[test]
fn required_field_labels_show_an_asterisk() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let text = buffer_text(&terminal);
    assert!(text.contains("Name *:"), "{text}");
    assert!(text.contains("Subject *:"), "{text}");
    assert!(text.contains("Preheader:"), "{text}");
    assert!(!text.contains("Preheader *:"), "{text}");
}

#[test]
fn form_edit_hint_keeps_save_and_cancel() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let text = buffer_text(&terminal);
    assert!(text.contains("Ctrl+S: save"), "{text}");
    assert!(text.contains("Esc: cancel"), "{text}");
}

#[test]
fn hint_line_drops_leading_keys_before_cancel() {
    let line = super::util::fit_segments(
        40,
        &["Tab/Up/Down: navigate", "←/→: cycle enum", "paste"],
        &["Ctrl+S: save", "Esc: cancel"],
        "  |  ",
    );
    assert!(line.contains("Esc: cancel"), "{line}");
    assert!(line.contains("Ctrl+S: save"), "{line}");
    assert!(line.chars().count() <= 40, "{line}");
    assert!(!line.contains("paste"), "{line}");
}

#[test]
fn draw_smoke_header_is_three_rows() {
    let mut app = chrome_app();
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|f| {
            app.draw(f);
            assert_eq!(f.area().height, 24);
        })
        .expect("draw");
}

#[test]
fn draw_help_modal_does_not_panic() {
    let mut app = chrome_app();
    app.show_theme = true;
    app.settings_nav = super::SETTINGS_HELP;
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw help");
}

#[test]
fn all_toast_levels_render() {
    let mut app = chrome_app();
    app.push_toast(ToastLevel::Success, "ok");
    app.push_toast(ToastLevel::Info, "info");
    app.push_toast(ToastLevel::Warning, "warn");
    app.push_toast(ToastLevel::Error, "err");
    assert_eq!(app.toasts.len(), 4);
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw toasts");
}

#[test]
fn warning_toast_from_theme_status_does_not_panic_draw() {
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        Some("theme 'foo.yml' declares version 99 (expected 1); using built-in defaults".into()),
        None,
        None,
    );
    app.push_toast(ToastLevel::Warning, app.theme_status.clone().unwrap());
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw toast");
}

#[test]
fn p_without_template_toasts_warning() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::NONE);
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("No template open"))
    );
}

#[test]
fn shift_e_without_template_toasts_warning() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('E'), KeyModifiers::SHIFT);
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("No template open"))
    );
}

#[test]
fn key_release_does_not_toggle_help() {
    let mut app = chrome_app();
    send_key_kind(
        &mut app,
        KeyCode::F(1),
        KeyModifiers::NONE,
        KeyEventKind::Release,
    );
    assert!(!app.show_theme);
    send_key_kind(
        &mut app,
        KeyCode::F(1),
        KeyModifiers::NONE,
        KeyEventKind::Press,
    );
    assert!(app.show_theme);
    send_key_kind(
        &mut app,
        KeyCode::F(1),
        KeyModifiers::NONE,
        KeyEventKind::Release,
    );
    assert!(app.show_theme);
}

#[test]
fn key_repeat_moves_tree_selection() {
    let mut app = app_with_template();
    assert_eq!(app.selected_row, 0);
    send_key_kind(
        &mut app,
        KeyCode::Char('j'),
        KeyModifiers::NONE,
        KeyEventKind::Repeat,
    );
    assert_eq!(app.selected_row, 1);
    send_key_kind(
        &mut app,
        KeyCode::Char('j'),
        KeyModifiers::NONE,
        KeyEventKind::Release,
    );
    assert_eq!(app.selected_row, 1);
}

fn reports_change(app: &mut App, evt: Event) -> bool {
    app.handle_event(evt).expect("handle_event")
}

fn mouse_at(kind: MouseEventKind, column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn idle_inputs_do_not_request_redraw() {
    let mut app = app_with_template();
    assert!(!reports_change(&mut app, Event::FocusGained));
    assert!(!reports_change(&mut app, Event::FocusLost));
    assert!(!reports_change(
        &mut app,
        Event::Key(KeyEvent::new_with_kind(
            KeyCode::Char('j'),
            KeyModifiers::NONE,
            KeyEventKind::Release,
        )),
    ));
    assert!(!reports_change(
        &mut app,
        mouse_at(MouseEventKind::Moved, 5, 5),
    ));
    assert!(!reports_change(
        &mut app,
        mouse_at(MouseEventKind::Up(MouseButton::Left), 5, 5),
    ));
    assert!(!reports_change(
        &mut app,
        mouse_at(MouseEventKind::Drag(MouseButton::Left), 5, 5),
    ));
}

#[test]
fn resize_and_tree_nav_request_redraw() {
    let mut app = app_with_template();
    assert!(reports_change(&mut app, Event::Resize(80, 24)));
    assert!(reports_change(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE)),
    ));
    assert_eq!(app.selected_row, 1);
}

#[test]
fn unhandled_keys_and_bound_nav_skip_redraw() {
    let mut app = app_with_template();
    assert!(!reports_change(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)),
    ));
    assert_eq!(app.selected_row, 0);
    assert!(!reports_change(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE)),
    ));
    app.tree_end();
    let last = app.selected_row;
    assert!(!reports_change(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE)),
    ));
    assert_eq!(app.selected_row, last);
}

#[test]
fn help_scroll_at_bound_and_unhandled_key_skip_redraw() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(app.show_theme);
    assert_eq!(app.help_scroll, 0);
    assert!(!reports_change(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE)),
    ));
    assert!(!reports_change(
        &mut app,
        Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)),
    ));
    assert!(app.show_theme);
}

#[test]
fn mouse_moved_with_modal_open_skips_redraw() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    assert!(app.modal.is_some());
    assert!(!reports_change(
        &mut app,
        mouse_at(MouseEventKind::Moved, 10, 10),
    ));
    assert!(!reports_change(
        &mut app,
        mouse_at(MouseEventKind::ScrollDown, 10, 10),
    ));
}

#[test]
fn next_wake_idle_is_none() {
    let app = chrome_app();
    assert!(app.next_wake(std::time::Instant::now()).is_none());
}

#[test]
fn next_wake_tracks_toasts_and_export() {
    let mut app = chrome_app();
    app.push_toast(ToastLevel::Info, "hi");
    let toast_wake = app
        .next_wake(std::time::Instant::now())
        .expect("toast should schedule a wake");
    assert!(toast_wake <= super::TOAST_TTL);
    assert!(toast_wake > std::time::Duration::from_secs(0));

    let (_tx, rx) = std::sync::mpsc::channel();
    app.export_rx = Some(rx);
    let wake = app
        .next_wake(std::time::Instant::now())
        .expect("export job should schedule a wake");
    assert!(wake <= std::time::Duration::from_millis(50));
}

#[test]
fn drain_export_applies_success() {
    let mut app = chrome_app();
    let (tx, rx) = std::sync::mpsc::channel();
    app.export_rx = Some(rx);
    tx.send(super::export::ExportJobResult::Ok {
        html_path: std::path::PathBuf::from("template.html"),
        html_bytes: 12,
        leftovers: String::new(),
    })
    .unwrap();
    assert!(app.drain_export());
    assert!(app.export_rx.is_none());
    let message = app
        .toasts
        .iter()
        .map(|t| t.message.as_str())
        .find(|message| message.contains("Exported"))
        .unwrap_or("");
    assert!(message.contains("template.html"), "{message}");
    assert!(message.contains("12 bytes"), "{message}");
}

#[test]
fn export_summary_names_starter_values_and_stays_open() {
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(crate::model::Template::starter(
            crate::starters::StarterKind::Newsletter,
            "Digest",
        )),
        None,
    );
    let note = crate::leftovers::format_starter_leftovers(app.template.as_ref().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    app.export_rx = Some(rx);
    tx.send(super::export::ExportJobResult::Ok {
        html_path: std::path::PathBuf::from("/tmp/out/template.html"),
        html_bytes: 20,
        leftovers: note,
    })
    .unwrap();
    assert!(app.drain_export());
    assert!(app.modal.is_none());
    let message = app
        .toasts
        .iter()
        .map(|t| t.message.as_str())
        .find(|message| message.contains("Still using starter values"))
        .unwrap_or("");
    assert!(message.contains("20 bytes"), "{message}");
    assert!(message.contains("Story one"), "{message}");
    assert!(message.contains("Story two"), "{message}");
}

#[test]
fn drain_export_opens_compile_error_modal() {
    let mut app = chrome_app();
    let (tx, rx) = std::sync::mpsc::channel();
    app.export_rx = Some(rx);
    tx.send(super::export::ExportJobResult::Err(
        crate::mjml::MjmlError::Compile {
            stderr: "boom".into(),
        },
    ))
    .unwrap();
    assert!(app.drain_export());
    match &app.modal {
        Some(Modal::MjmlCompileError { stderr, .. }) => assert!(stderr.contains("boom")),
        other => panic!("expected MjmlCompileError, got {other:?}"),
    }
}

#[test]
fn export_already_running_toasts() {
    let mut app = app_with_template();
    app.path = Some(std::path::PathBuf::from("template.json"));
    let (_tx, rx) = std::sync::mpsc::channel();
    app.export_rx = Some(rx);
    send_key(&mut app, KeyCode::Char('E'), KeyModifiers::SHIFT);
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("Export already running"))
    );
}

#[test]
fn f3_without_template_toasts_warning() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("No template open"))
    );
}

#[test]
fn f3_on_minimal_template_passes() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert!(app.toasts.iter().any(|t| {
        t.message.contains("Ready to preview") && t.message.contains("Ready to export")
    }));
}

#[test]
fn f3_on_transactional_starter_is_clean() {
    let t = crate::model::Template::starter(crate::starters::StarterKind::Transactional, "receipt");
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(t),
        None,
    );
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert!(app.toasts.iter().any(|t| {
        t.message.contains("Ready to preview") && t.message.contains("Ready to export")
    }));
    assert!(
        !app.toasts
            .iter()
            .any(|t| matches!(t.level, ToastLevel::Warning))
    );
}

#[test]
fn f3_on_invalid_template_opens_modal() {
    let mut t = crate::model::Template::minimal();
    t.name.clear();
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(t),
        None,
    );
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::ValidationErrors { issues, status, .. }) => {
            assert!(issues.iter().any(|e| e.contains("name is empty")));
            assert_eq!(status, "Not ready to preview or export.");
        }
        other => panic!("expected ValidationErrors, got {other:?}"),
    }
}

#[test]
fn dirty_ctrl_q_opens_confirm() {
    let mut app = app_with_template();
    if let Some(t) = app.template.as_mut() {
        t.subject = "changed".to_string();
    }
    app.mark_dirty_if_changed();
    assert!(app.dirty);
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(!app.should_quit);
    assert!(matches!(app.modal, Some(Modal::QuitPrompt)));
    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    assert!(!app.should_quit);
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(!app.should_quit);
    assert!(matches!(app.modal, Some(Modal::QuitPrompt)));
    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::NONE);
    assert!(app.should_quit);
}

#[test]
fn save_without_path_opens_prompt() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::SavePrompt { path, .. }) => assert_eq!(path, "template.json"),
        other => panic!("expected SavePrompt, got {other:?}"),
    }
}

#[test]
fn footer_marks_dirty() {
    let mut app = app_with_template();
    app.dirty = true;
    app.selected_row = body_row(&app);
    let hint = app.footer_hint(80);
    assert!(hint.starts_with("*  "), "{hint}");
    assert!(hint.contains("↵ Edit"), "{hint}");
    assert!(hint.contains("⇧E Export"), "{hint}");
    assert!(hint.chars().count() <= 80, "{hint}");
}

#[test]
fn tree_has_head_brand_body() {
    let app = app_with_template();
    let rows = app.tree_rows();
    assert!(matches!(rows[0].id, super::tree::TreeId::Head));
    assert!(matches!(rows[1].id, super::tree::TreeId::Brand));
    assert!(matches!(rows[2].id, super::tree::TreeId::Body));
}

#[test]
fn j_k_moves_tree_selection() {
    let mut app = app_with_template();
    assert_eq!(app.selected_row, 0);
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert_eq!(app.selected_row, 1);
    send_key(&mut app, KeyCode::Char('k'), KeyModifiers::NONE);
    assert_eq!(app.selected_row, 0);
    send_key(&mut app, KeyCode::Char('G'), KeyModifiers::SHIFT);
    assert_eq!(app.selected_row, app.tree_rows().len() - 1);
    send_key(&mut app, KeyCode::Char('g'), KeyModifiers::NONE);
    assert_eq!(app.selected_row, 0);
}

#[test]
fn tab_toggles_pane_when_details_visible() {
    let mut app = app_with_template();
    app.details_visible = true;
    assert_eq!(app.pane, super::tree::PaneFocus::Structure);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(app.pane, super::tree::PaneFocus::Details);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(app.pane, super::tree::PaneFocus::Structure);
}

#[test]
fn tab_noop_when_details_hidden() {
    let mut app = app_with_template();
    app.details_visible = false;
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(app.pane, super::tree::PaneFocus::Structure);
}

#[test]
fn enter_opens_formedit() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => assert_eq!(state.form.title, "mj-head"),
        other => panic!("expected FormEdit, got {other:?}"),
    }
}

#[test]
fn h_collapses_body_with_children() {
    use crate::model::{BodyNode, EmailHeader};
    let mut t = crate::model::Template::minimal();
    t.body.nodes.push(BodyNode::EmailHeader(EmailHeader {
        logo_src: String::new(),
        logo_alt: String::new(),
        logo_href: None,
        logo_width: "160px".into(),
        background_color: None,
        extra: Default::default(),
    }));
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(t),
        None,
    );
    assert!(
        app.tree_rows()
            .iter()
            .any(|r| r.label.contains("email-header"))
    );
    // BODY is row 2
    app.selected_row = 2;
    send_key(&mut app, KeyCode::Char('h'), KeyModifiers::NONE);
    assert!(
        !app.tree_rows()
            .iter()
            .any(|r| r.label.contains("email-header"))
    );
    send_key(&mut app, KeyCode::Char('l'), KeyModifiers::NONE);
    assert!(
        app.tree_rows()
            .iter()
            .any(|r| r.label.contains("email-header"))
    );
}

#[test]
fn j_in_details_does_not_move_tree() {
    let mut app = app_with_template();
    app.details_visible = true;
    app.pane = super::tree::PaneFocus::Details;
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert_eq!(app.selected_row, 0);
}

#[test]
fn shift_tab_toggles_pane() {
    let mut app = app_with_template();
    app.details_visible = true;
    send_key(&mut app, KeyCode::BackTab, KeyModifiers::SHIFT);
    assert_eq!(app.pane, super::tree::PaneFocus::Details);
}

#[test]
fn details_head_and_brand_are_labeled() {
    let app = app_with_template();
    let rows = app.tree_rows();
    let head = super::details::details_lines(app.template.as_ref(), rows.get(0), 40);
    assert!(head.iter().any(|l| l.starts_with("subject:")));
    assert!(head.iter().any(|l| l.starts_with("json_ld:")));
    let brand = super::details::details_lines(app.template.as_ref(), rows.get(1), 40);
    assert!(brand.iter().any(|l| l.contains("button_background")));
    assert!(brand.iter().any(|l| l.contains('#')));
}

#[test]
fn draw_template_master_detail_does_not_panic() {
    let mut app = app_with_template();
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    assert!(app.details_visible);
    let backend = TestBackend::new(40, 16);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw narrow");
    assert!(!app.details_visible);
}

fn app_with_one_column() -> App {
    use crate::model::{BodyNode, MjColumn, MjSection, SectionChild};
    let mut t = crate::model::Template::minimal();
    t.body.nodes.push(BodyNode::MjSection(MjSection {
        background_color: None,
        padding: None,
        full_width: false,
        children: vec![SectionChild::MjColumn(MjColumn {
            width: Some("100%".into()),
            background_color: None,
            padding: None,
            inner_background_color: None,
            components: Vec::new(),
            ..Default::default()
        })],
        ..Default::default()
    }));
    App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(t),
        None,
    )
}

fn form_state(app: &App) -> &super::editform::EditFormState {
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state,
        other => panic!("expected FormEdit, got {other:?}"),
    }
}

fn form_state_mut(app: &mut App) -> &mut super::editform::EditFormState {
    match &mut app.modal {
        Some(Modal::FormEdit { state, .. }) => state,
        other => panic!("expected FormEdit, got {other:?}"),
    }
}

#[test]
fn form_tab_moves_field() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(form_state(&app).focused_field, 0);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(form_state(&app).focused_field, 1);
    send_key(&mut app, KeyCode::BackTab, KeyModifiers::SHIFT);
    assert_eq!(form_state(&app).focused_field, 0);
}

#[test]
fn form_enum_cycles_css_inline() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let idx = form_state(&app)
        .field_index("css_inline")
        .expect("css_inline field");
    form_state_mut(&mut app).focused_field = idx;
    assert_eq!(form_state(&app).get("css_inline"), "false");
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(form_state(&app).get("css_inline"), "true");
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    assert_eq!(form_state(&app).get("css_inline"), "false");
}

#[test]
fn brand_edit_saves() {
    let mut app = app_with_template();
    app.selected_row = 1;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(form_state(&app).form.title, "brand");
    form_state_mut(&mut app).set("font_family", "Raleway, Arial, sans-serif");
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    assert_eq!(
        app.template.as_ref().unwrap().brand.font_family,
        "Raleway, Arial, sans-serif"
    );
}

#[test]
fn formedit_save_and_undo_rewrite_mjml_sidecar() {
    let dir = unique_temp("sidecar");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let json = dir.join("template.json");
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(crate::model::Template::minimal()),
        Some(json),
    );
    app.selected_row = 1;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    form_state_mut(&mut app).set("font_family", "Raleway, Arial, sans-serif");
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    let mjml = dir.join("template.mjml");
    let after_save = std::fs::read_to_string(&mjml).expect("sidecar after FormEdit");
    assert!(
        after_save.contains("Raleway, Arial, sans-serif"),
        "{after_save}"
    );
    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    let after_undo = std::fs::read_to_string(&mjml).expect("sidecar after undo");
    assert!(
        !after_undo.contains("Raleway, Arial, sans-serif"),
        "{after_undo}"
    );
    send_key(&mut app, KeyCode::Char('U'), KeyModifiers::NONE);
    let after_redo = std::fs::read_to_string(&mjml).expect("sidecar after redo");
    assert!(
        after_redo.contains("Raleway, Arial, sans-serif"),
        "{after_redo}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn add_google_font_row() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let idx = form_state(&app).field_index("fonts").expect("fonts field");
    form_state_mut(&mut app).focused_field = idx;
    send_key(&mut app, KeyCode::Char('A'), KeyModifiers::SHIFT);
    let fonts = form_state(&app)
        .sub_state
        .get("fonts")
        .expect("fonts collection");
    assert_eq!(fonts.len(), 1);
    assert_eq!(fonts[0].get("name"), "Raleway");
    assert!(fonts[0].get("href").contains("fonts.googleapis.com"));
}

#[test]
fn json_ld_textarea_accepts_input() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let idx = form_state(&app)
        .field_index("json_ld")
        .expect("json_ld field");
    form_state_mut(&mut app).focused_field = idx;
    if let Some(Modal::FormEdit { cursor_pos, .. }) = app.modal.as_mut() {
        *cursor_pos = 0;
    }
    send_key(&mut app, KeyCode::Char('{'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('}'), KeyModifiers::NONE);
    assert_eq!(form_state(&app).get("json_ld"), "{}");
}

#[test]
fn delete_guards_head_brand_body() {
    let mut app = app_with_template();
    app.selected_row = 0;
    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::NONE);
    app.selected_row = 1;
    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::NONE);
    app.selected_row = 2;
    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::NONE);
    let guarded = app
        .toasts
        .iter()
        .filter(|t| t.message.contains("Cannot delete this row."))
        .count();
    assert_eq!(guarded, 3);
    assert!(app.template.is_some());
}

#[test]
fn c_splits_one_column_fifty_fifty() {
    let mut app = app_with_one_column();
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-section"))
        .expect("section row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Char('C'), KeyModifiers::SHIFT);
    let crate::model::BodyNode::MjSection(s) = &app.template.as_ref().unwrap().body.nodes[0] else {
        panic!("expected mj-section");
    };
    assert_eq!(s.children.len(), 2);
    let widths: Vec<_> = s
        .children
        .iter()
        .map(|c| match c {
            crate::model::SectionChild::MjColumn(col) => col.width.clone().unwrap(),
            _ => panic!("expected column"),
        })
        .collect();
    assert_eq!(widths, vec!["50%", "50%"]);
}

#[test]
fn v_refuses_last_column() {
    let mut app = app_with_one_column();
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-section"))
        .expect("section row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Char('V'), KeyModifiers::SHIFT);
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("A section needs at least one column"))
    );
    let crate::model::BodyNode::MjSection(s) = &app.template.as_ref().unwrap().body.nodes[0] else {
        panic!("expected mj-section");
    };
    assert_eq!(s.children.len(), 1);
}

#[test]
fn draw_formedit_does_not_panic() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw form");
}

fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
    let buf = terminal.backend().buffer();
    let mut out = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

#[test]
fn formedit_padding_shows_expected_units() {
    let mut app = app_with_one_column();
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            let pad = state
                .form
                .fields
                .iter()
                .find(|f| f.id == "padding")
                .expect("padding field");
            assert_eq!(pad.hint, Some(crate::padding::HINT));
            assert_eq!(pad.placeholder, Some(crate::padding::PLACEHOLDER));
        }
        other => panic!("expected FormEdit, got {other:?}"),
    }
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw form");
    let text = buffer_text(&terminal);
    assert!(text.contains("1-4"), "{text}");
    assert!(text.contains("px"), "{text}");
    assert!(text.contains("10px"), "{text}");
}

#[test]
fn formedit_shows_brand_placeholders_on_text() {
    let app = app_with_mj_text_form();
    let brand = app.template.as_ref().unwrap().brand.clone();
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            let color = state
                .form
                .fields
                .iter()
                .find(|f| f.id == "color")
                .expect("color");
            assert_eq!(
                color.resolved_placeholder(Some(&brand)).as_deref(),
                Some(brand.text_color.as_str())
            );
            let font = state
                .form
                .fields
                .iter()
                .find(|f| f.id == "font_family")
                .expect("font_family");
            assert_eq!(
                font.resolved_placeholder(Some(&brand)).as_deref(),
                Some(brand.font_family.as_str())
            );
        }
        other => panic!("expected FormEdit, got {other:?}"),
    }
}

#[test]
fn formedit_shows_brand_placeholders_on_button() {
    let mut app = app_with_one_column();
    let col = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column row");
    app.selected_row = col;
    app.insert_kind(super::component_kind::ComponentKind::MjButton);
    let btn = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-button"))
        .expect("mj-button row");
    app.selected_row = btn;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let brand = app.template.as_ref().unwrap().brand.clone();
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            let bg = state
                .form
                .fields
                .iter()
                .find(|f| f.id == "background_color")
                .expect("background_color");
            assert_eq!(
                bg.resolved_placeholder(Some(&brand)).as_deref(),
                Some(brand.button_background.as_str())
            );
            let color = state
                .form
                .fields
                .iter()
                .find(|f| f.id == "color")
                .expect("color");
            assert_eq!(
                color.resolved_placeholder(Some(&brand)).as_deref(),
                Some(brand.button_color.as_str())
            );
        }
        other => panic!("expected FormEdit, got {other:?}"),
    }
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw form");
    let text = buffer_text(&terminal);
    assert!(text.contains(&brand.button_background), "{text}");
    assert!(text.contains("empty uses brand"), "{text}");
}

#[test]
fn formedit_body_background_placeholder_is_brand() {
    let mut app = app_with_template();
    app.selected_row = 2;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(form_state(&app).form.title, "mj-body");
    let brand = app.template.as_ref().unwrap().brand.clone();
    let bg = form_state(&app)
        .form
        .fields
        .iter()
        .find(|f| f.id == "background_color")
        .expect("background_color");
    assert_eq!(
        bg.resolved_placeholder(Some(&brand)).as_deref(),
        Some(brand.background_color.as_str())
    );
}

#[test]
fn form_save_normalizes_unitless_padding() {
    let mut app = app_with_one_column();
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    form_state_mut(&mut app).set("padding", "12 10 12 10");
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    let crate::model::BodyNode::MjSection(s) = &app.template.as_ref().unwrap().body.nodes[0] else {
        panic!("expected mj-section");
    };
    let crate::model::SectionChild::MjColumn(col) = &s.children[0] else {
        panic!("expected column");
    };
    assert_eq!(col.padding.as_deref(), Some("12px 10px 12px 10px"));
}

#[test]
fn form_save_rejects_invalid_padding() {
    let mut app = app_with_one_column();
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    form_state_mut(&mut app).set("padding", "10em");
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert!(app.toasts.iter().any(|t| t.message.contains("padding")));
}

#[test]
fn section_label_saves_and_shows_in_tree() {
    let mut app = app_with_one_column();
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-section"))
        .expect("section row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(form_state(&app).form.fields[0].id, "label");
    form_state_mut(&mut app).set("label", "footer");
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    match &app.template.as_ref().unwrap().body.nodes[0] {
        crate::model::BodyNode::MjSection(s) => {
            assert_eq!(s.label.as_deref(), Some("footer"));
        }
        other => panic!("expected section, got {other:?}"),
    }
    let labels: Vec<_> = app.tree_rows().iter().map(|r| r.label.clone()).collect();
    assert!(
        labels.iter().any(|l| l.contains("mj-section  footer")),
        "{labels:?}"
    );
}

#[test]
fn border_sides_checkboxes_toggle_and_save() {
    let mut app = app_with_one_column();
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-section"))
        .expect("section row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let field = form_state(&app)
        .field_index("border_sides")
        .expect("border_sides field");
    form_state_mut(&mut app).focused_field = field;
    form_state_mut(&mut app).checkbox_cursor = 0;
    assert_eq!(form_state(&app).get("border_sides"), "all");
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);
    assert_eq!(form_state(&app).get("border_sides"), "top");
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);
    assert_eq!(form_state(&app).get("border_sides"), "top,bottom");
    form_state_mut(&mut app).set("border", "1px solid #000");
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    match &app.template.as_ref().unwrap().body.nodes[0] {
        crate::model::BodyNode::MjSection(s) => {
            assert_eq!(s.border.as_deref(), Some("1px solid #000"));
            assert_eq!(s.border_sides.as_deref(), Some("top,bottom"));
        }
        other => panic!("expected section, got {other:?}"),
    }
}

#[test]
fn insert_wraps_leaf_on_empty_body() {
    let mut app = app_with_template();
    app.selected_row = 2;
    send_key(&mut app, KeyCode::Char('/'), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::ComponentPicker { .. }) => {}
        other => panic!("expected ComponentPicker, got {other:?}"),
    }
    for c in "mj-text".chars() {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("Wrapped in mj-section"))
    );
    let nodes = &app.template.as_ref().unwrap().body.nodes;
    assert_eq!(nodes.len(), 1);
    match &nodes[0] {
        crate::model::BodyNode::MjSection(s) => {
            let crate::model::SectionChild::MjColumn(c) = &s.children[0] else {
                panic!("expected column");
            };
            assert!(matches!(
                c.components[0],
                crate::model::ColumnChild::MjText(_)
            ));
        }
        other => panic!("expected section wrap, got {other:?}"),
    }
}

#[test]
fn insert_illegal_on_head_toasts() {
    let mut app = app_with_template();
    app.selected_row = 0;
    app.insert_kind(super::component_kind::ComponentKind::MjText);
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("Cannot insert mj-text here"))
    );
    assert!(app.template.as_ref().unwrap().body.nodes.is_empty());
}

#[test]
fn insert_navbar_on_column_and_link_under_navbar() {
    let mut app = app_with_one_column();
    let col = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column row");
    app.selected_row = col;
    app.insert_kind(super::component_kind::ComponentKind::MjNavbar);
    let crate::model::BodyNode::MjSection(s) = &app.template.as_ref().unwrap().body.nodes[0] else {
        panic!("expected section");
    };
    let crate::model::SectionChild::MjColumn(c) = &s.children[0] else {
        panic!("expected column");
    };
    assert!(matches!(
        c.components[0],
        crate::model::ColumnChild::MjNavbar(_)
    ));
    let nav = app
        .tree_rows()
        .iter()
        .position(|r| r.label == "mj-navbar")
        .expect("navbar row");
    app.selected_row = nav;
    app.insert_kind(super::component_kind::ComponentKind::MjNavbarLink);
    let crate::model::BodyNode::MjSection(s) = &app.template.as_ref().unwrap().body.nodes[0] else {
        panic!("expected section");
    };
    let crate::model::SectionChild::MjColumn(c) = &s.children[0] else {
        panic!("expected column");
    };
    let crate::model::ColumnChild::MjNavbar(n) = &c.components[0] else {
        panic!("expected navbar");
    };
    assert_eq!(n.links.len(), 1);
    assert!(
        app.tree_rows()
            .iter()
            .any(|r| r.label.contains("mj-navbar-link") && r.label.contains("Link"))
    );
}

#[test]
fn insert_navbar_link_on_column_toasts() {
    let mut app = app_with_one_column();
    let col = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column row");
    app.selected_row = col;
    app.insert_kind(super::component_kind::ComponentKind::MjNavbarLink);
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("Cannot insert mj-navbar-link here"))
    );
}

#[test]
fn insert_navbar_link_on_section_toasts() {
    let mut app = app_with_one_column();
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-section"))
        .expect("section row");
    app.selected_row = idx;
    app.insert_kind(super::component_kind::ComponentKind::MjNavbarLink);
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("Cannot insert mj-navbar-link here"))
    );
}

#[test]
fn image_picker_writes_relative_path() {
    let dir = std::env::temp_dir().join(format!("dd_emailforge_5c_img_{}", std::process::id()));
    let images = dir.join("images");
    std::fs::create_dir_all(&images).expect("mkdir images");
    std::fs::write(images.join("hero.png"), b"png").expect("write png");
    let mut app = app_with_template();
    app.path = Some(dir.join("template.json"));
    app.selected_row = 2;
    send_key(&mut app, KeyCode::Char('/'), KeyModifiers::NONE);
    for c in "email-header".chars() {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("email-header"))
        .expect("header row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => assert_eq!(state.form.fields[0].id, "logo_src"),
        other => panic!("expected FormEdit, got {other:?}"),
    }
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    match &app.modal {
        Some(Modal::ImagePicker { .. }) => {}
        other => panic!("expected ImagePicker, got {other:?}"),
    }
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(state.get("logo_src"), "images/hero.png");
        }
        other => panic!("expected FormEdit after pick, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn open_email_header_form(dir: &std::path::Path) -> App {
    let mut app = app_with_template();
    app.path = Some(dir.join("template.json"));
    app.selected_row = 2;
    send_key(&mut app, KeyCode::Char('/'), KeyModifiers::NONE);
    for c in "email-header".chars() {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("email-header"))
        .expect("header row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    app
}

#[test]
fn image_field_shows_ctrl_p_pick_image() {
    let dir = unique_temp("img-hint");
    let mut app = open_email_header_form(&dir);
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let text = buffer_text(&terminal);
    assert!(text.contains("Ctrl+P Pick image"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn image_picker_stays_in_images_and_ignores_other_files() {
    let dir = unique_temp("img-floor");
    let images = dir.join("images");
    std::fs::create_dir_all(&images).expect("mkdir");
    std::fs::write(dir.join("template.json"), b"{}").expect("template");
    std::fs::write(images.join("notes.txt"), b"nope").expect("txt");
    std::fs::write(images.join("hero.png"), b"png").expect("png");
    let mut app = open_email_header_form(&dir);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let text = buffer_text(&terminal);
    assert!(text.contains("hero.png"), "{text}");
    assert!(!text.contains("notes.txt"), "{text}");
    assert!(!text.contains("template.json"), "{text}");
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(state.get("logo_src"), "images/hero.png");
        }
        other => panic!("Left walked out of images/: {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn image_picker_letters_filter_even_when_empty() {
    let dir = unique_temp("img-filter");
    let images = dir.join("images");
    std::fs::create_dir_all(&images).expect("mkdir");
    std::fs::write(images.join("hero.png"), b"png").expect("png");
    let mut app = open_email_header_form(&dir);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    for c in ['h', 'j', 'k', 'l'] {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    assert!(
        matches!(app.modal, Some(Modal::ImagePicker { .. })),
        "h/j/k/l should type a filter, not navigate"
    );
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let text = buffer_text(&terminal);
    assert!(text.contains("Filter: hjkl_"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn image_picker_empty_folder_explains_what_to_do() {
    let dir = unique_temp("img-empty");
    std::fs::create_dir_all(dir.join("images")).expect("mkdir");
    std::fs::write(dir.join("template.json"), b"{}").expect("template");
    let mut app = open_email_header_form(&dir);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let text = buffer_text(&terminal);
    assert!(
        text.contains("Add images to this folder, then refresh."),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn image_picker_picks_a_nested_name_with_a_hash() {
    let dir = unique_temp("img-hash");
    let nested = dir.join("images").join("nested");
    std::fs::create_dir_all(&nested).expect("mkdir");
    std::fs::write(nested.join("offer #1.png"), b"png").expect("png");
    let mut app = open_email_header_form(&dir);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(state.get("logo_src"), "images/nested/offer #1.png");
        }
        other => panic!("expected the raw nested path, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn click_ascii_selects_body_node() {
    let mut app = app_with_one_column();
    app.selected_row = 2;
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let (rect, id) = app
        .details_hit_areas
        .iter()
        .rev()
        .find(|(r, id)| {
            r.width > 2
                && matches!(id, super::tree::TreeId::Path(p) if matches!(p.as_slice(), [super::tree::Step::BodyNode(_)]))
        })
        .cloned()
        .expect("body node hit");
    send_mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        rect.x,
        rect.y,
    );
    assert_eq!(app.selected_tree_id(), Some(id));
}

#[test]
fn click_blueprint_selects_nested_component() {
    let mut app = app_with_one_column();
    let col = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column row");
    app.selected_row = col;
    app.insert_kind(super::component_kind::ComponentKind::MjText);
    app.selected_row = 2;
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let (rect, id) = app
        .details_hit_areas
        .iter()
        .rev()
        .find(|(_, id)| {
            matches!(
                id,
                super::tree::TreeId::Path(p) if matches!(p.last(), Some(super::tree::Step::ColComp(_)))
            )
        })
        .cloned()
        .expect("component hit");
    send_mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        rect.x,
        rect.y,
    );
    assert_eq!(app.selected_tree_id(), Some(id));
    let label = app
        .tree_rows()
        .get(app.selected_row)
        .map(|r| r.label.clone())
        .unwrap_or_default();
    assert!(label.contains("mj-text"), "{label}");
}

#[test]
fn blueprint_paints_section_background_and_keeps_selection_chrome() {
    use crate::model::{BodyNode, ColumnChild, MjColumn, MjSection, MjText, SectionChild};
    use ratatui::style::Color;
    let mut t = crate::model::Template::minimal();
    t.body.nodes.push(BodyNode::MjSection(MjSection {
        background_color: Some("#CC0000".into()),
        children: vec![SectionChild::MjColumn(MjColumn {
            width: Some("100%".into()),
            components: vec![ColumnChild::MjText(MjText {
                content: "Hello".into(),
                ..Default::default()
            })],
            ..Default::default()
        })],
        ..Default::default()
    }));
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(t),
        None,
    );
    let section_row = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-section"))
        .expect("section row");
    app.selected_row = section_row;
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let (rect, _) = app
        .details_hit_areas
        .iter()
        .rev()
        .find(|(r, id)| {
            r.width > 2
                && matches!(
                    id,
                    super::tree::TreeId::Path(p) if p.as_slice() == [super::tree::Step::BodyNode(0)]
                )
        })
        .cloned()
        .expect("section hit");
    let buf = terminal.backend().buffer();
    let cell = &buf[(rect.x + 1, rect.y)];
    let fill = Color::Rgb(0xCC, 0, 0);
    let email_fg = Color::Rgb(0x1A, 0x1A, 0x1A);
    assert_eq!(cell.bg, fill, "email fill should show");
    assert_eq!(
        cell.fg,
        super::details::readable_fg(email_fg, fill),
        "selection uses readable text on the email fill"
    );
    assert_ne!(cell.fg, app.theme.text_active_focus);
    assert!(
        cell.modifier.contains(ratatui::style::Modifier::UNDERLINED),
        "selection keeps a marker when the text color is the email color"
    );
    assert_ne!(cell.bg, app.theme.selected_background);
    let mjml = crate::emit::emit_mjml(
        app.template.as_ref().unwrap(),
        crate::emit::EmitMode::Export,
    )
    .expect("emit");
    assert!(mjml.contains("#CC0000"), "{mjml}");
}

#[test]
fn selected_blueprint_text_stays_readable_on_the_accent_fill() {
    use crate::model::{BodyNode, MjSection};
    use ratatui::style::{Color, Modifier};
    let mut app = app_with_template();
    let Color::Rgb(r, g, b) = app.theme.text_active_focus else {
        panic!("accent is rgb");
    };
    let accent = format!("#{r:02X}{g:02X}{b:02X}");
    let mut section = MjSection::default();
    section.background_color = Some(accent.clone());
    app.template.as_mut().unwrap().brand.text_color = accent.clone();
    app.template.as_mut().unwrap().body.nodes = vec![BodyNode::MjSection(section)];
    let section_row = app
        .tree_rows()
        .iter()
        .position(|row| row.label.contains("mj-section"))
        .expect("section row");
    app.selected_row = section_row;
    let backend = TestBackend::new(80, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let (rect, _) = app
        .details_hit_areas
        .iter()
        .rev()
        .find(|(hit, id)| {
            hit.width > 2
                && matches!(
                    id,
                    super::tree::TreeId::Path(path) if path.as_slice() == [super::tree::Step::BodyNode(0)]
                )
        })
        .cloned()
        .expect("section hit");
    let cell = &terminal.backend().buffer()[(rect.x + 1, rect.y)];
    let accent_color = app.theme.text_active_focus;
    assert_eq!(cell.bg, accent_color);
    assert_eq!(
        cell.fg,
        super::details::readable_fg(accent_color, accent_color)
    );
    assert_ne!(cell.fg, accent_color);
    assert!(cell.modifier.contains(Modifier::UNDERLINED));
    let mjml = crate::emit::emit_mjml(
        app.template.as_ref().unwrap(),
        crate::emit::EmitMode::Export,
    )
    .expect("emit");
    assert!(mjml.contains(&accent), "{mjml}");
}

#[test]
fn paste_into_insert_picker_selects_the_first_kind() {
    let mut app = app_with_template();
    app.selected_row = 2;
    send_key(&mut app, KeyCode::Char('/'), KeyModifiers::NONE);
    send_paste(&mut app, "hero");
    match &app.modal {
        Some(Modal::ComponentPicker { query, selected }) => {
            assert_eq!(query, "hero");
            let class = super::component_kind::classify(
                app.template.as_ref(),
                &app.selected_tree_id().unwrap_or(super::tree::TreeId::Body),
            );
            let rows = super::component_kind::picker_rows(class, query);
            assert!(matches!(
                rows.first(),
                Some(super::component_kind::PickerRow::Header(_))
            ));
            assert!(
                matches!(
                    rows.get(*selected),
                    Some(super::component_kind::PickerRow::Kind(_))
                ),
                "paste landed on {selected}, rows {rows:?}"
            );
        }
        other => panic!("expected ComponentPicker, got {other:?}"),
    }
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(
        app.toasts
            .iter()
            .all(|toast| !toast.message.contains("No component selected")),
        "{}",
        app.toasts
            .iter()
            .map(|toast| toast.message.as_str())
            .collect::<Vec<_>>()
            .join(" | ")
    );
    assert!(
        matches!(
            app.template.as_ref().unwrap().body.nodes.first(),
            Some(crate::model::BodyNode::EmailHero(_))
        ),
        "{:?}",
        app.template.as_ref().unwrap().body.nodes
    );
}

#[test]
fn footer_head_row_skips_add_move_and_delete() {
    let app = app_with_template();
    let hint = app.footer_hint(160);
    assert!(hint.contains("↵ Edit"), "{hint}");
    assert!(!hint.contains("/ Add"), "{hint}");
    assert!(!hint.contains("d Delete"), "{hint}");
    assert!(!hint.contains("JK Move"), "{hint}");
    assert!(hint.ends_with("^Q Quit"), "{hint}");
}

#[test]
fn footer_empty_offers_new_and_open() {
    let app = chrome_app();
    let hint = app.footer_hint(80);
    assert!(hint.contains("n New"), "{hint}");
    assert!(hint.contains("o Open"), "{hint}");
    assert!(!hint.contains("↵ Edit"), "{hint}");
    assert!(hint.ends_with("^Q Quit"), "{hint}");
    assert!(hint.chars().count() <= 80, "{hint}");
}

fn body_row(app: &App) -> usize {
    app.tree_rows()
        .iter()
        .position(|row| matches!(row.id, super::tree::TreeId::Body))
        .expect("body row")
}

#[test]
fn footer_drops_low_priority_keys_to_fit() {
    let mut app = app_with_template();
    app.selected_row = body_row(&app);
    for width in [40u16, 48, 60, 80, 100, 120, 140, 160, 180] {
        let hint = app.footer_hint(width);
        assert!(
            hint.chars().count() <= width as usize,
            "width {width}: {} ({hint})",
            hint.chars().count()
        );
        assert!(hint.starts_with("F1 Settings"), "width {width}: {hint}");
        assert!(
            !hint.contains("F1:Help") && !hint.contains("F1: Help"),
            "{hint}"
        );
        assert!(hint.ends_with("^Q Quit"), "width {width}: {hint}");
    }
    let at_48 = app.footer_hint(48);
    assert!(at_48.contains("↵ Edit"), "{at_48}");
    assert!(at_48.contains("/ Add"), "{at_48}");
    assert!(at_48.contains("s Save"), "{at_48}");
    assert!(!at_48.contains("F3"), "{at_48}");
    assert!(!at_48.contains("Preview"), "{at_48}");
    assert!(!at_48.contains("Export"), "{at_48}");
    let at_80 = app.footer_hint(80);
    assert_eq!(
        at_80,
        "F1 Settings  ↵ Edit  / Add  s Save  F3 Check  p Preview  ⇧E Export  ^Q Quit"
    );
    let at_120 = app.footer_hint(120);
    assert!(at_120.contains("F3 Check"), "{at_120}");
    assert!(at_120.contains("p Preview"), "{at_120}");
    assert!(at_120.contains("⇧E Export"), "{at_120}");
    assert!(at_120.contains("u Undo"), "{at_120}");
    let mut dirty = app_with_template();
    dirty.selected_row = body_row(&dirty);
    dirty.dirty = true;
    let dirty_80 = dirty.footer_hint(80);
    assert!(dirty_80.starts_with("*  "), "{dirty_80}");
    assert!(dirty_80.contains("⇧E Export"), "{dirty_80}");
    assert!(!dirty_80.contains("u Undo"), "{dirty_80}");
    assert!(dirty_80.chars().count() <= 80, "{dirty_80}");

    let head = app_with_template();
    assert!(
        !head.footer_hint(80).contains("/ Add"),
        "{}",
        head.footer_hint(80)
    );

    let mut section = app_with_one_column();
    let sec = section
        .tree_rows()
        .iter()
        .position(|row| row.label.contains("mj-section"))
        .expect("section");
    section.selected_row = sec;
    let wide = section.footer_hint(180);
    assert!(wide.contains("d Delete"), "{wide}");
    assert!(wide.contains("y Duplicate"), "{wide}");
    assert!(wide.contains("JK Move"), "{wide}");
    let col = section
        .tree_rows()
        .iter()
        .position(|row| row.label.contains("mj-column"))
        .expect("column");
    section.selected_row = col;
    let column = section.footer_hint(180);
    assert!(!column.contains("d Delete"), "{column}");
    assert!(column.contains("y Duplicate"), "{column}");
}

#[test]
fn new_dialog_keeps_create_on_its_own_row() {
    let summary = crate::starters::StarterKind::Welcome.summary();
    for (width, height) in [(80u16, 24u16), (48, 24)] {
        let mut app = chrome_app();
        let path = "projects/spring-sale-with-a-very-long-folder-name/welcome-campaign";
        app.modal = Some(Modal::NewPrompt {
            path: path.into(),
            cursor: path.len(),
            starter: crate::starters::StarterKind::Welcome,
        });
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).expect("terminal");
        terminal.draw(|f| app.draw(f)).expect("draw");
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Enter: create"),
            "{width}x{height} clipped the action row:\n{text}"
        );
        assert!(text.contains("welcome"), "{text}");
        assert!(text.contains(summary), "{width}x{height}:\n{text}");
    }
}

#[test]
fn quit_dialog_keeps_save_and_quit_at_48_columns() {
    let mut app = app_with_template();
    app.modal = Some(Modal::QuitPrompt);
    let backend = TestBackend::new(48, 24);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| app.draw(f)).expect("draw");
    let text = buffer_text(&terminal);
    assert!(text.contains("s Save and quit"), "{text}");
    assert!(text.contains("Esc Keep editing"), "{text}");
}

fn app_with_mj_text_form() -> App {
    let mut app = app_with_one_column();
    let col = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column row");
    app.selected_row = col;
    app.insert_kind(super::component_kind::ComponentKind::MjText);
    let text = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-text"))
        .expect("mj-text row");
    app.selected_row = text;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert_eq!(form_state(&app).focused().map(|f| f.id), Some("content"));
    app
}

fn mj_text_content(app: &App) -> String {
    let crate::model::BodyNode::MjSection(s) = &app.template.as_ref().unwrap().body.nodes[0] else {
        panic!("expected mj-section");
    };
    let crate::model::SectionChild::MjColumn(col) = &s.children[0] else {
        panic!("expected column");
    };
    match &col.components[0] {
        crate::model::ColumnChild::MjText(t) => t.content.clone(),
        other => panic!("expected mj-text, got {other:?}"),
    }
}

#[test]
fn textarea_expand_ctrl_e_opens_and_esc_returns_to_form() {
    let mut app = app_with_mj_text_form();
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(app.form_textarea_expanded);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));

    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.form_textarea_expanded);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert_eq!(form_state(&app).focused().map(|f| f.id), Some("content"));
}

#[test]
fn textarea_expand_ctrl_e_on_non_textarea_is_noop() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(form_state(&app).form.fields[0].id, "name");
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(!app.form_textarea_expanded);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
}

#[test]
fn textarea_expand_esc_from_form_still_closes() {
    let mut app = app_with_mj_text_form();
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert!(!app.form_textarea_expanded);
}

#[test]
fn textarea_expand_edits_then_save_commits_copy() {
    let mut app = app_with_mj_text_form();
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(app.form_textarea_expanded);
    send_key(&mut app, KeyCode::Char('Z'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.form_textarea_expanded);
    assert!(form_state(&app).get("content").ends_with('Z'));
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    assert!(mj_text_content(&app).ends_with('Z'));
}

#[test]
fn textarea_expand_ctrl_s_saves_from_expanded_view() {
    let mut app = app_with_mj_text_form();
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Char('Q'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    assert!(!app.form_textarea_expanded);
    assert!(mj_text_content(&app).ends_with('Q'));
}

#[test]
fn textarea_expand_tab_does_not_leave_field() {
    let mut app = app_with_mj_text_form();
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert!(app.form_textarea_expanded);
    assert_eq!(form_state(&app).focused().map(|f| f.id), Some("content"));
}

#[test]
fn textarea_expand_click_opens_from_hit_target() {
    let mut app = app_with_mj_text_form();
    let copy_idx = form_state(&app)
        .form
        .fields
        .iter()
        .position(|f| f.id == "content")
        .expect("content field");
    app.form_expand_hits.borrow_mut().push((
        copy_idx,
        Rect {
            x: 40,
            y: 10,
            width: 8,
            height: 1,
        },
    ));
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 42, 10);
    assert!(app.form_textarea_expanded);
    assert_eq!(form_state(&app).focused().map(|f| f.id), Some("content"));
}

#[test]
fn textarea_home_end_move_cursor() {
    let mut app = app_with_mj_text_form();
    form_state_mut(&mut app).set("content", "hello\nworld");
    if let Some(Modal::FormEdit { cursor_pos, .. }) = app.modal.as_mut() {
        *cursor_pos = 8;
    }
    send_key(&mut app, KeyCode::Home, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { cursor_pos, .. }) => assert_eq!(*cursor_pos, 6),
        other => panic!("expected FormEdit, got {other:?}"),
    }
    send_key(&mut app, KeyCode::End, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { cursor_pos, .. }) => assert_eq!(*cursor_pos, 11),
        other => panic!("expected FormEdit, got {other:?}"),
    }
    send_key(&mut app, KeyCode::Home, KeyModifiers::CONTROL);
    match &app.modal {
        Some(Modal::FormEdit { cursor_pos, .. }) => assert_eq!(*cursor_pos, 0),
        other => panic!("expected FormEdit, got {other:?}"),
    }
    send_key(&mut app, KeyCode::End, KeyModifiers::CONTROL);
    match &app.modal {
        Some(Modal::FormEdit { cursor_pos, .. }) => assert_eq!(*cursor_pos, 11),
        other => panic!("expected FormEdit, got {other:?}"),
    }
}

#[test]
fn textarea_click_places_cursor() {
    let mut app = app_with_mj_text_form();
    form_state_mut(&mut app).set("content", "abcdefghij");
    let field_idx = form_state(&app)
        .form
        .fields
        .iter()
        .position(|f| f.id == "content")
        .expect("content field");
    app.form_textarea_hits
        .borrow_mut()
        .push(super::form_textarea::TextareaHit {
            rect: Rect {
                x: 10,
                y: 5,
                width: 20,
                height: 4,
            },
            field_idx,
            first_visible_row: 0,
            wrap_width: 20,
        });
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 13, 5);
    match &app.modal {
        Some(Modal::FormEdit { cursor_pos, .. }) => assert_eq!(*cursor_pos, 3),
        other => panic!("expected FormEdit, got {other:?}"),
    }
}

#[test]
fn expanded_textarea_click_places_cursor() {
    let mut app = app_with_mj_text_form();
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(app.form_textarea_expanded);
    form_state_mut(&mut app).set("content", "abcdefghij");
    let field_idx = form_state(&app)
        .form
        .fields
        .iter()
        .position(|f| f.id == "content")
        .expect("content field");
    app.form_textarea_hits
        .borrow_mut()
        .push(super::form_textarea::TextareaHit {
            rect: Rect {
                x: 4,
                y: 4,
                width: 40,
                height: 10,
            },
            field_idx,
            first_visible_row: 0,
            wrap_width: 40,
        });
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 6, 4);
    match &app.modal {
        Some(Modal::FormEdit { cursor_pos, .. }) => assert_eq!(*cursor_pos, 2),
        other => panic!("expected FormEdit, got {other:?}"),
    }
    assert!(app.form_textarea_expanded);
}

#[test]
fn f1_from_expanded_textarea_keeps_form() {
    let mut app = app_with_mj_text_form();
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(app.show_theme);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert!(app.form_textarea_expanded);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.show_theme);
    assert!(app.form_textarea_expanded);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
}

#[test]
fn preview_edit_keeps_the_exported_pair_free_of_loopback_urls() {
    use crate::emit::{EmitMode, write_mjml};
    use crate::model::{BodyNode, EmailHeader};
    use crate::preview::{PreviewMeta, PreviewSession};

    let dir = unique_temp("preview-pair");
    std::fs::create_dir_all(dir.join("images")).unwrap();
    std::fs::write(dir.join("images/logo.png"), b"PNGLOGO").unwrap();
    let mut template = crate::model::Template::minimal();
    template.base_url = "https://cdn.example.com/".into();
    template.body.nodes.push(BodyNode::EmailHeader(EmailHeader {
        logo_src: "images/logo.png".into(),
        logo_alt: "Logo".into(),
        logo_href: None,
        logo_width: "160px".into(),
        background_color: None,
        extra: Default::default(),
    }));
    let json = dir.join("template.json");
    write_mjml(&template, &dir.join("template.mjml"), EmitMode::Export).unwrap();
    let previous_mjml = std::fs::read_to_string(dir.join("template.mjml")).unwrap();
    assert!(previous_mjml.contains("https://cdn.example.com/images/logo.png"));
    std::fs::write(
        dir.join("template.html"),
        format!("<html>{previous_mjml}</html>"),
    )
    .unwrap();
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(template.clone()),
        Some(json),
    );
    let preview_dir = dir.join(".preview");
    std::fs::create_dir_all(&preview_dir).unwrap();
    let session = PreviewSession::start_tui(
        dir.clone(),
        preview_dir.join("template.html"),
        PreviewMeta {
            subject: template.subject.clone(),
            preheader: template.preheader.clone(),
        },
        None,
    )
    .unwrap();
    let port = session.port;
    app.preview = Some(session);
    {
        let template = app.template.as_mut().unwrap();
        template.subject = "Edited subject".into();
        template.head.title = "Edited title".into();
    }
    app.write_mjml_sidecar();

    let root_mjml = std::fs::read_to_string(dir.join("template.mjml")).unwrap();
    let root_html = std::fs::read_to_string(dir.join("template.html")).unwrap();
    assert_eq!(root_mjml, previous_mjml);
    assert!(!root_mjml.contains("127.0.0.1"), "{root_mjml}");
    assert!(!root_html.contains("127.0.0.1"), "{root_html}");
    let preview_mjml = std::fs::read_to_string(preview_dir.join("template.mjml")).unwrap();
    assert!(preview_mjml.contains("Edited title"), "{preview_mjml}");
    assert!(
        preview_mjml.contains("http://127.0.0.1:") && preview_mjml.contains("/images/logo.png"),
        "{preview_mjml}"
    );

    let snapshot = unique_temp("preview-pair-snapshot");
    std::fs::create_dir_all(&snapshot).unwrap();
    std::fs::write(snapshot.join("template.mjml"), "loopback").unwrap();
    std::fs::write(snapshot.join("template.html"), "").unwrap();
    let err = crate::mjml::install_export_pair(&snapshot, &dir).unwrap_err();
    assert!(err.contains("empty"), "{err}");
    assert_eq!(
        std::fs::read_to_string(dir.join("template.mjml")).unwrap(),
        previous_mjml
    );
    assert!(
        !std::fs::read_to_string(dir.join("template.html"))
            .unwrap()
            .contains("127.0.0.1")
    );

    std::thread::sleep(std::time::Duration::from_millis(50));
    let logo = preview_http(port, "/images/logo.png");
    assert!(logo.contains("200"), "{logo}");
    assert!(logo.contains("PNGLOGO"), "{logo}");
    let meta = preview_http(port, "/__meta");
    assert!(meta.contains("Edited subject"), "{meta}");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&snapshot);
}

#[test]
fn switching_projects_stops_the_preview_and_serves_the_new_logo() {
    use crate::preview::{PreviewMeta, PreviewSession};

    let project_a = unique_temp("preview-a");
    let project_b = unique_temp("preview-b");
    std::fs::create_dir_all(project_a.join("images")).unwrap();
    std::fs::create_dir_all(project_b.join("images")).unwrap();
    std::fs::write(project_a.join("images/logo.png"), b"LOGO-A").unwrap();
    std::fs::write(project_b.join("images/logo.png"), b"LOGO-B").unwrap();
    let session = PreviewSession::start_tui(
        project_a.clone(),
        project_a.join(".preview/template.html"),
        PreviewMeta {
            subject: "Project A".into(),
            preheader: String::new(),
        },
        None,
    )
    .unwrap();
    let port_a = session.port;
    std::thread::sleep(std::time::Duration::from_millis(30));
    let from_a = preview_http(port_a, "/images/logo.png");
    assert!(from_a.contains("LOGO-A"), "{from_a}");
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(crate::model::Template::minimal()),
        Some(project_a.join("template.json")),
    );
    app.preview = Some(session);
    let mut next = crate::model::Template::minimal();
    next.name = "project-b".into();
    app.adopt_template(next, project_b.join("template.json"));
    assert!(app.preview.is_none());
    assert!(
        std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port_a)),
            std::time::Duration::from_millis(200),
        )
        .is_err(),
        "project A preview kept listening"
    );
    let session_b = PreviewSession::start_tui(
        project_b.clone(),
        project_b.join(".preview/template.html"),
        PreviewMeta {
            subject: "Project B".into(),
            preheader: String::new(),
        },
        None,
    )
    .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    let from_b = preview_http(session_b.port, "/images/logo.png");
    assert!(from_b.contains("LOGO-B"), "{from_b}");
    assert!(!from_b.contains("LOGO-A"), "{from_b}");
    drop(session_b);
    let _ = std::fs::remove_dir_all(&project_a);
    let _ = std::fs::remove_dir_all(&project_b);
}

fn preview_http(port: u16, path: &str) -> String {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("preview connect");
    stream
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn unique_temp(prefix: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("ef-{prefix}-{}-{nanos}", std::process::id()))
}

#[test]
fn n_opens_new_prompt() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::NewPrompt { path, starter, .. }) => {
            assert_eq!(path, "./welcome");
            assert_eq!(*starter, crate::starters::StarterKind::Welcome);
        }
        other => panic!("expected NewPrompt, got {other:?}"),
    }
}

#[test]
fn new_prompt_tab_cycles_starter() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::NewPrompt { path, starter, .. }) => {
            assert_eq!(*starter, crate::starters::StarterKind::Newsletter);
            assert_eq!(path, "./newsletter");
        }
        other => panic!("expected NewPrompt, got {other:?}"),
    }
}

#[test]
fn n_creates_and_adopts_starter() {
    let dir = unique_temp("new");
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    for _ in 0..20 {
        send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    }
    send_paste(&mut app, &dir.display().to_string());
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(app.template.is_some(), "template should be adopted");
    assert_eq!(
        app.path.as_ref().map(|p| p.parent().unwrap()),
        Some(dir.as_path())
    );
    assert!(!app.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_prompt_offers_a_free_folder_when_files_collide() {
    let parent = unique_temp("collide");
    let dir = parent.join("welcome");
    std::fs::create_dir_all(&dir).unwrap();
    let original = b"{\"name\":\"keep\"}\n";
    std::fs::write(dir.join("package.json"), original).unwrap();
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    for _ in 0..20 {
        send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    }
    send_paste(&mut app, &dir.display().to_string());
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::NewPrompt { path, .. }) => {
            assert!(path.ends_with("welcome-2"), "{path}");
        }
        other => panic!("expected NewPrompt, got {other:?}"),
    }
    assert!(app.template.is_none());
    assert_eq!(std::fs::read(dir.join("package.json")).unwrap(), original);
    assert!(!dir.join("template.json").exists());
    assert!(
        app.toasts
            .iter()
            .any(|toast| toast.message.contains("package.json"))
    );
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(app.template.is_some());
    assert!(parent.join("welcome-2").join("template.json").is_file());
    assert_eq!(std::fs::read(dir.join("package.json")).unwrap(), original);
    let _ = std::fs::remove_dir_all(&parent);
}

#[test]
fn dirty_n_confirms_before_new_prompt() {
    let mut app = app_with_template();
    app.dirty = true;
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::ConfirmPrompt {
            on_confirm: ConfirmKind::NewUnsaved,
            ..
        }) => {}
        other => panic!("expected NewUnsaved confirm, got {other:?}"),
    }
    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::NewPrompt { .. })));
    assert!(app.dirty);
}

#[test]
fn o_opens_existing_template() {
    let dir = unique_temp("open");
    let json = crate::starters::init_template_dir(&dir, crate::starters::StarterKind::Promo)
        .expect("init");
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('o'), KeyModifiers::NONE);
    send_paste(&mut app, &json.display().to_string());
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(app.template.is_some());
    assert_eq!(app.path.as_ref(), Some(&json));
    let slug = crate::starters::folder_slug(&dir);
    assert_eq!(
        app.template.as_ref().map(|t| t.name.as_str()),
        Some(slug.as_str())
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn paste_into_formedit_one_line_field() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_paste(&mut app, "pasted\nsecond-line");
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(state.get("name"), "welcomepasted");
        }
        other => panic!("expected FormEdit, got {other:?}"),
    }
}

#[test]
fn undo_then_redo_restores_insert() {
    let mut app = app_with_one_column();
    let col = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column");
    app.selected_row = col;
    let before = app.template.clone();
    app.insert_kind(super::component_kind::ComponentKind::MjText);
    let after = app.template.clone();
    assert_ne!(before, after);
    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    assert_eq!(app.template, before);
    send_key(&mut app, KeyCode::Char('U'), KeyModifiers::NONE);
    assert_eq!(app.template, after);
}

#[test]
fn ctrl_r_redoes() {
    let mut app = app_with_one_column();
    let col = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-column"))
        .expect("column");
    app.selected_row = col;
    let before = app.template.clone();
    app.insert_kind(super::component_kind::ComponentKind::MjText);
    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    assert_ne!(app.template, before);
}

#[test]
fn f3_enter_jumps_to_head_name() {
    let mut t = crate::model::Template::minimal();
    t.name.clear();
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(t),
        None,
    );
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { cursor, state, .. }) => {
            assert!(matches!(cursor, super::tree::TreeId::Head));
            assert_eq!(state.form.fields[state.focused_field].id, "name");
        }
        other => panic!("expected FormEdit on Head name, got {other:?}"),
    }
}

#[test]
fn f3_report_fits_one_error_and_five_warnings_at_80x24() {
    let mut t = crate::model::Template::minimal();
    t.name.clear();
    t.head.fonts.push(crate::model::WebFont {
        name: "Beryl".to_string(),
        href: "https://fonts.googleapis.com/css2?family=Beryl&display=swap".to_string(),
        extra: Default::default(),
    });
    t.head.json_ld = r#"{"name":"x"}"#.to_string();
    t.body.nodes.push(crate::model::BodyNode::MjSection(
        crate::model::MjSection {
            children: vec![crate::model::SectionChild::MjColumn(crate::model::MjColumn {
                components: vec![
                    crate::model::ColumnChild::MjNavbar(crate::model::MjNavbar::default()),
                    crate::model::ColumnChild::MjAccordion(crate::model::MjAccordion::default()),
                    crate::model::ColumnChild::MjCarousel(crate::model::MjCarousel::default()),
                ],
                ..Default::default()
            })],
            ..Default::default()
        },
    ));
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(t),
        None,
    );
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    let font_message =
        "font 'Beryl' is registered but not used in brand.font_family or any node font_family";
    assert_eq!(font_message.chars().count(), 84);
    let text = frame_text_sized(&mut app, 80, 24);
    assert!(text.contains("Check — 1 error, 5 warnings"), "{text}");
    assert!(text.contains("Not ready to preview or export."), "{text}");
    assert!(text.contains("error  Head → Name"), "{text}");
    assert!(text.contains("warning  Head"), "{text}");
    assert!(text.contains("warning  Block"), "{text}");
    assert!(text.contains("Enter: jump"), "{text}");
    assert!(text.contains("j/k: select"), "{text}");
    assert!(text.contains("Esc: close"), "{text}");
    assert!(text.contains("name is empty"), "{text}");
    let messages = [
        "head.json_ld has no @type at the root",
        "mj-navbar has no mj-navbar-link children",
        "mj-accordion has no mj-accordion-element children",
        "mj-carousel has no mj-carousel-image children",
        font_message,
    ];
    for message in messages {
        send_key(&mut app, KeyCode::Down, KeyModifiers::NONE);
        let text = frame_text_sized(&mut app, 80, 24);
        if message == font_message {
            assert!(
                !text.contains(font_message),
                "wrapped warning should not stay on one row"
            );
            assert!(
                text.contains("font 'Beryl' is registered but not used"),
                "{text}"
            );
            assert!(
                text.lines()
                    .any(|line| line.contains("t_family") && !line.contains("brand.font_family")),
                "{text}"
            );
        } else {
            assert!(text.contains(message), "{text}");
        }
    }
}

#[test]
fn f3_fix_returns_to_the_next_issue() {
    let mut t = crate::model::Template::minimal();
    t.name.clear();
    t.head.json_ld = r#"{"name":"x"}"#.to_string();
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(t),
        None,
    );
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    for ch in "Spring".chars() {
        send_key(&mut app, KeyCode::Char(ch), KeyModifiers::NONE);
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.modal {
        Some(Modal::ValidationErrors {
            issues,
            scroll_offset,
            status,
        }) => {
            assert_eq!(status, "Ready to preview. Ready to export.");
            assert_eq!(*scroll_offset, 0);
            assert_eq!(issues.len(), 1);
            assert!(issues[0].message.contains("head.json_ld has no @type"));
            assert!(!issues.iter().any(|issue| issue.contains("name is empty")));
        }
        other => panic!("expected the check report, got {other:?}"),
    }
    assert_eq!(app.template.as_ref().unwrap().name, "Spring");
    assert!(
        !app.toasts
            .iter()
            .any(|t| matches!(t.level, ToastLevel::Warning))
    );
}

#[test]
fn f3_groups_relative_images_for_export() {
    let mut t = crate::model::Template::minimal();
    t.body
        .nodes
        .push(crate::model::BodyNode::MjSection(crate::model::MjSection {
            children: vec![crate::model::SectionChild::MjColumn(
                crate::model::MjColumn {
                    components: vec![
                        crate::model::ColumnChild::MjImage(crate::model::MjImage {
                            src: "images/hero.png".to_string(),
                            alt: "Hero".to_string(),
                            ..Default::default()
                        }),
                        crate::model::ColumnChild::MjImage(crate::model::MjImage {
                            src: "images/logo.png".to_string(),
                            alt: "Logo".to_string(),
                            ..Default::default()
                        }),
                    ],
                    ..Default::default()
                },
            )],
            ..Default::default()
        }));
    let mut app = App::new(
        AppTheme::default(),
        "default".to_string(),
        None,
        Some(t),
        None,
    );
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::ValidationErrors { issues, status, .. }) => {
            assert_eq!(status, "Ready to preview. Not ready to export.");
            assert_eq!(issues.len(), 1);
            assert_eq!(issues[0].place(), "Head → Base URL");
            assert!(issues[0].message.contains("images/hero.png"));
            assert!(issues[0].message.contains("images/logo.png"));
            assert!(matches!(
                issues[0].level,
                crate::validate::IssueLevel::Error
            ));
        }
        other => panic!("expected one grouped export issue, got {other:?}"),
    }
    assert!(
        !app.toasts
            .iter()
            .any(|t| matches!(t.level, ToastLevel::Warning))
    );
}

fn section_widths_of(app: &App, node: usize) -> Vec<String> {
    let crate::model::BodyNode::MjSection(s) = &app.template.as_ref().unwrap().body.nodes[node]
    else {
        panic!("expected mj-section");
    };
    s.children
        .iter()
        .map(|c| match c {
            crate::model::SectionChild::MjColumn(col) => col.width.clone().unwrap_or_default(),
            _ => panic!("expected column"),
        })
        .collect()
}

fn select_section_row(app: &mut App) {
    let idx = app
        .tree_rows()
        .iter()
        .position(|r| r.label.contains("mj-section"))
        .expect("section row");
    app.selected_row = idx;
}

fn set_widths(app: &mut App, widths: &[&str]) {
    let crate::model::BodyNode::MjSection(s) = &mut app.template.as_mut().unwrap().body.nodes[0]
    else {
        panic!("expected mj-section");
    };
    s.children = widths
        .iter()
        .map(|w| {
            crate::model::SectionChild::MjColumn(crate::model::MjColumn {
                width: Some((*w).to_string()),
                ..Default::default()
            })
        })
        .collect();
}

#[test]
fn c_keeps_custom_widths_30_70() {
    let mut app = app_with_one_column();
    set_widths(&mut app, &["30%", "70%"]);
    select_section_row(&mut app);
    send_key(&mut app, KeyCode::Char('C'), KeyModifiers::SHIFT);
    assert_eq!(section_widths_of(&app, 0), vec!["20%", "46.67%", "33.33%"]);
}

#[test]
fn c_keeps_equal_split_when_widths_are_default() {
    let mut app = app_with_one_column();
    set_widths(&mut app, &["50%", "50%"]);
    select_section_row(&mut app);
    send_key(&mut app, KeyCode::Char('C'), KeyModifiers::SHIFT);
    assert_eq!(section_widths_of(&app, 0), vec!["33%", "33%", "34%"]);
}

#[test]
fn v_redistributes_removed_width_proportionally() {
    let mut app = app_with_one_column();
    set_widths(&mut app, &["20%", "46.67%", "33.33%"]);
    // Select the third column and remove it.
    let idx = app
        .tree_rows()
        .iter()
        .enumerate()
        .filter(|(_, r)| r.label.contains("mj-column"))
        .nth(2)
        .map(|(i, _)| i)
        .expect("third column row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Char('V'), KeyModifiers::SHIFT);
    assert_eq!(section_widths_of(&app, 0), vec!["30%", "70%"]);
}

#[test]
fn new_section_from_insert_starts_with_one_full_column() {
    use super::component_kind::ComponentKind;
    let mut app = app_with_one_column();
    select_section_row(&mut app);
    app.insert_kind(ComponentKind::MjSection);
    let nodes = &app.template.as_ref().unwrap().body.nodes;
    assert_eq!(nodes.len(), 2);
    assert_eq!(section_widths_of(&app, 1), vec!["100%"]);
    // The new section validates as-is (an empty mj-section would not).
    let report = crate::validate::validate_template(app.template.as_ref().unwrap());
    assert!(
        !report
            .errors
            .iter()
            .any(|e| e.contains("mj-section has no children")),
        "{:?}",
        report.errors
    );
    // The first C on it gives two equal columns.
    send_key(&mut app, KeyCode::Char('C'), KeyModifiers::SHIFT);
    assert_eq!(section_widths_of(&app, 1), vec!["50%", "50%"]);
}

#[test]
fn autosave_does_not_replace_a_newer_file() {
    let dir = unique_temp("save-conflict");
    std::fs::create_dir_all(&dir).unwrap();
    let json = dir.join("template.json");
    let mut template = crate::model::Template::minimal();
    template.name = "first".into();
    crate::storage::save_template(&json, &template).unwrap();
    let mut app = App::new(
        AppTheme::default(),
        "default".into(),
        None,
        Some(template),
        Some(json.clone()),
    );
    let mut external = crate::storage::load_template(&json).unwrap();
    external.name = "from-disk".into();
    crate::storage::save_template(&json, &external).unwrap();
    let on_disk = std::fs::read(&json).unwrap();
    app.template.as_mut().unwrap().subject = "local edit".into();
    app.dirty = true;
    app.dirty_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(5));
    assert!(app.tick_autosave(std::time::Instant::now()));
    assert_eq!(std::fs::read(&json).unwrap(), on_disk);
    assert!(matches!(app.modal, Some(Modal::SaveConflict)));
    assert!(app.save_conflict);
    assert!(app.dirty);
    assert!(!app.tick_autosave(std::time::Instant::now()));
    send_key(&mut app, KeyCode::Char('c'), KeyModifiers::NONE);
    assert_eq!(std::fs::read(&json).unwrap(), on_disk);
    let copy = std::fs::read_to_string(dir.join("template-copy.json")).unwrap();
    assert!(copy.contains("local edit"), "{copy}");
    assert!(matches!(app.modal, Some(Modal::SaveConflict)));
    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::NONE);
    assert_eq!(app.template.as_ref().unwrap().name, "from-disk");
    assert!(!app.dirty);
    assert!(app.modal.is_none());
    assert!(!app.save_conflict);
    app.template.as_mut().unwrap().subject = "overwrite me".into();
    app.dirty = true;
    app.dirty_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(5));
    let mut newer = crate::storage::load_template(&json).unwrap();
    newer.name = "newer".into();
    crate::storage::save_template(&json, &newer).unwrap();
    assert!(app.tick_autosave(std::time::Instant::now()));
    assert!(
        std::fs::read_to_string(&json)
            .unwrap()
            .contains("\"name\": \"newer\"")
    );
    send_key(&mut app, KeyCode::Char('o'), KeyModifiers::NONE);
    let written = std::fs::read_to_string(&json).unwrap();
    assert!(written.contains("overwrite me"), "{written}");
    assert!(!written.contains("\"name\": \"newer\""), "{written}");
    assert!(app.modal.is_none());
    assert!(!app.dirty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failed_autosave_keeps_dirty_and_waits() {
    let dir = unique_temp("save-fail");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::new(
        AppTheme::default(),
        "default".into(),
        None,
        Some(crate::model::Template::minimal()),
        Some(dir.clone()),
    );
    app.dirty = true;
    app.dirty_since = Some(std::time::Instant::now() - std::time::Duration::from_secs(5));
    let now = std::time::Instant::now();
    let before = app.selected_row;
    assert!(app.tick_autosave(now));
    assert!(app.dirty);
    assert!(
        app.save_error
            .as_deref()
            .unwrap_or("")
            .contains("Autosave failed")
    );
    assert!(
        !app.toasts
            .iter()
            .any(|toast| toast.level == ToastLevel::Success)
    );
    app.prune_toasts();
    assert!(
        app.save_error.is_some(),
        "the save error expires with the toasts"
    );
    assert!(app.modal.is_none());
    send_key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    assert_ne!(app.selected_row, before);
    assert!(app.modal.is_none());
    let frame = frame_text(&mut app);
    assert!(frame.contains("save failed"), "{frame}");
    assert!(frame.contains("r Retry"), "{frame}");
    assert!(frame.contains("c Save a copy"), "{frame}");
    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::NONE);
    assert!(app.save_error.is_some());
    assert!(
        !app.toasts
            .iter()
            .any(|toast| toast.level == ToastLevel::Success)
    );
    assert!(!app.tick_autosave(now));
    let wake = app.next_wake(now).expect("retry is scheduled");
    assert_ne!(wake, std::time::Duration::ZERO);
    assert!(wake >= std::time::Duration::from_secs(1), "{wake:?}");
    send_key(&mut app, KeyCode::Char('c'), KeyModifiers::NONE);
    assert!(app.save_error.is_none());
    assert!(frame_text(&mut app).contains("unsaved"));
    let copy_name = format!("{}-copy.json", dir.file_name().unwrap().to_str().unwrap());
    assert!(dir.parent().unwrap().join(copy_name).is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn undo_back_to_saved_clears_dirty_and_quit() {
    use crate::model::{BodyNode, EmailHeader};
    let mut template = crate::model::Template::minimal();
    template.body.nodes.push(BodyNode::EmailHeader(EmailHeader {
        logo_src: String::new(),
        logo_alt: String::new(),
        logo_href: None,
        logo_width: "160px".into(),
        background_color: None,
        extra: Default::default(),
    }));
    let mut app = App::new(
        AppTheme::default(),
        "default".into(),
        None,
        Some(template),
        None,
    );
    let row = app
        .tree_rows()
        .iter()
        .position(|row| row.label.contains("email-header"))
        .expect("header row");
    app.selected_row = row;
    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    app.mark_dirty_if_changed();
    assert!(app.dirty);
    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    app.mark_dirty_if_changed();
    assert!(!app.dirty);
    assert!(app.dirty_since.is_none());
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(app.should_quit);
    assert!(!matches!(app.modal, Some(Modal::QuitPrompt)));
}

#[test]
fn applying_a_field_is_not_a_disk_save() {
    let mut app = app_with_template();
    app.header_copy = "PINNED HEADER".into();
    app.selected_row = 1;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    form_state_mut(&mut app).set("font_family", "Raleway, Arial, sans-serif");
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    app.mark_dirty_if_changed();
    assert!(
        app.toasts
            .iter()
            .any(|toast| toast.message.contains("Applied brand"))
    );
    assert!(
        app.toasts
            .iter()
            .all(|toast| !toast.message.contains("template.json"))
    );
    let frame = frame_text(&mut app);
    assert!(frame.contains("applied in form"), "{frame}");
    assert!(!frame.contains("PINNED HEADER"), "{frame}");
}

#[test]
fn empty_screen_keeps_the_header_quote() {
    let mut app = chrome_app();
    app.header_copy = "PINNED HEADER".into();
    let frame = frame_text(&mut app);
    assert!(frame.contains("PINNED HEADER"), "{frame}");
}

#[test]
fn manual_save_mentions_the_backup_only_after_both_writes() {
    let dir = unique_temp("manual-save");
    std::fs::create_dir_all(&dir).unwrap();
    let json = dir.join("template.json");
    let template = crate::model::Template::minimal();
    crate::storage::save_template(&json, &template).unwrap();
    let mut app = App::new(
        AppTheme::default(),
        "default".into(),
        None,
        Some(template),
        Some(json.clone()),
    );
    app.template.as_mut().unwrap().subject = "Changed subject".into();
    app.mark_dirty_if_changed();
    std::fs::create_dir(dir.join("template.json.backup")).unwrap();
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::NONE);
    assert!(
        app.toasts
            .iter()
            .all(|toast| toast.level != ToastLevel::Success)
    );
    assert!(app.save_error.is_some());
    assert!(frame_text(&mut app).contains("save failed"));
    let _ = std::fs::remove_dir(dir.join("template.json.backup"));
    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::NONE);
    let backup = dir.join("template.json.backup");
    assert!(json.is_file());
    assert!(backup.is_file());
    assert!(app.toasts.iter().any(|toast| {
        toast.level == ToastLevel::Success
            && toast.message.contains(&json.display().to_string())
            && toast.message.contains(&backup.display().to_string())
    }));
    let frame = frame_text(&mut app);
    assert!(frame.contains("backup written"), "{frame}");
    assert!(
        frame.contains(dir.file_name().unwrap().to_str().unwrap()),
        "{frame}"
    );
    app.save_writing = true;
    assert!(frame_text(&mut app).contains("writing JSON"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn untouched_form_quits_without_a_prompt() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(app.should_quit);
    assert!(!matches!(app.modal, Some(Modal::QuitPrompt)));
}

#[test]
fn quit_keeps_an_unapplied_form_until_discard() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('Q'), KeyModifiers::SHIFT);
    if let Some(Modal::FormEdit {
        state,
        drill_stack,
        cursor_pos,
        scroll_offset,
        ..
    }) = &mut app.modal
    {
        let parent = state.clone();
        drill_stack.push(super::modals::DrillFrame {
            parent_state: parent,
            parent_cursor_pos: 3,
            parent_scroll_offset: 2,
            subform_field_id: "fonts".into(),
            item_idx: 0,
        });
        state.set("name", "draft-name");
        *cursor_pos = 9;
        *scroll_offset = 4;
    } else {
        panic!("expected a form");
    }
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(!app.should_quit);
    assert!(matches!(app.modal, Some(Modal::QuitPrompt)));
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit {
            state,
            drill_stack,
            cursor_pos,
            scroll_offset,
            ..
        }) => {
            assert_eq!(state.get("name"), "draft-name");
            assert_eq!(drill_stack.len(), 1);
            assert_eq!(*cursor_pos, 9);
            assert_eq!(*scroll_offset, 4);
            assert_eq!(drill_stack[0].parent_cursor_pos, 3);
            assert_eq!(drill_stack[0].parent_scroll_offset, 2);
        }
        other => panic!("expected the form back, got {other:?}"),
    }
    assert!(!app.should_quit);
}

#[test]
fn save_and_quit_writes_the_open_form() {
    let dir = unique_temp("save-quit");
    std::fs::create_dir_all(&dir).unwrap();
    let json = dir.join("template.json");
    let template = crate::model::Template::minimal();
    crate::storage::save_template(&json, &template).unwrap();
    let mut app = App::new(
        AppTheme::default(),
        "default".into(),
        None,
        Some(template),
        Some(json.clone()),
    );
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('Q'), KeyModifiers::SHIFT);
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::NONE);
    assert!(app.should_quit, "save and quit should leave");
    let written = std::fs::read_to_string(&json).unwrap();
    assert!(written.contains("welcomeQ"), "{written}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failed_save_and_quit_restores_the_form() {
    let dir = unique_temp("save-quit-fail");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::new(
        AppTheme::default(),
        "default".into(),
        None,
        Some(crate::model::Template::minimal()),
        Some(dir.clone()),
    );
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('Q'), KeyModifiers::SHIFT);
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::NONE);
    assert!(!app.should_quit);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => assert_eq!(state.get("name"), "welcomeQ"),
        other => panic!("expected the form back, got {other:?}"),
    }
    assert!(app.save_error.is_some());
    assert!(frame_text(&mut app).contains("save failed"));
    assert!(
        app.toasts
            .iter()
            .all(|toast| toast.level != ToastLevel::Success)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_error_waits_until_the_form_closes() {
    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let (tx, rx) = std::sync::mpsc::channel();
    app.export_rx = Some(rx);
    tx.send(super::export::ExportJobResult::Err(
        crate::mjml::MjmlError::Compile {
            stderr: "boom".into(),
        },
    ))
    .unwrap();
    assert!(app.drain_export());
    assert!(
        matches!(app.modal, Some(Modal::FormEdit { .. })),
        "compile error must not replace the form"
    );
    assert!(!app.flush_pending_notices());
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.flush_pending_notices());
    match &app.modal {
        Some(Modal::MjmlCompileError { stderr, .. }) => assert!(stderr.contains("boom")),
        other => panic!("expected the queued compile error, got {other:?}"),
    }
    assert!(
        app.toasts
            .iter()
            .any(|toast| { toast.message.contains("welcome") && toast.message.contains("MJML") })
    );
}

#[test]
fn quit_restores_an_image_picker_over_a_draft() {
    let dir = unique_temp("quit-picker");
    std::fs::create_dir_all(dir.join("images")).unwrap();
    let json = dir.join("template.json");
    let mut template = crate::model::Template::minimal();
    template
        .body
        .nodes
        .push(crate::model::BodyNode::EmailHeader(
            crate::model::EmailHeader {
                logo_src: String::new(),
                logo_alt: String::new(),
                logo_href: None,
                logo_width: "160px".into(),
                background_color: None,
                extra: Default::default(),
            },
        ));
    crate::storage::save_template(&json, &template).unwrap();
    let mut app = App::new(
        AppTheme::default(),
        "default".into(),
        None,
        Some(template),
        Some(json),
    );
    let idx = app
        .tree_rows()
        .iter()
        .position(|row| row.label.contains("email-header"))
        .expect("header row");
    app.selected_row = idx;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('x'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::ImagePicker { .. })));
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::QuitPrompt)));
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::ImagePicker { .. })));
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => assert_eq!(state.get("logo_src"), "x"),
        other => panic!("expected the draft form, got {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn form_cursor(app: &App) -> usize {
    match &app.modal {
        Some(Modal::FormEdit { cursor_pos, .. }) => *cursor_pos,
        other => panic!("expected FormEdit, got {other:?}"),
    }
}

fn field_row_text(app: &mut App, width: u16, height: u16, field_idx: usize) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|frame| app.draw(frame)).expect("draw");
    let hit = app
        .form_line_hits
        .borrow()
        .iter()
        .find(|hit| hit.field_idx == field_idx)
        .copied()
        .unwrap_or_else(|| panic!("no line hit for field {field_idx}"));
    let buf = terminal.backend().buffer();
    let mut row = String::new();
    for x in hit.rect.x..hit.rect.x.saturating_add(hit.rect.width) {
        row.push_str(buf[(x, hit.rect.y)].symbol());
    }
    row
}

#[test]
fn long_url_keeps_its_caret_in_the_field() {
    let prefix = "https://example.com/";
    let tail = "?utm=END99";
    let url = format!(
        "{prefix}{}{tail}",
        "a".repeat(200 - prefix.len() - tail.len())
    );
    assert!(url.len() >= 200, "{}", url.len());
    let mut app = app_with_template();
    app.template.as_mut().unwrap().name = url;
    app.selected_row = 0;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    for width in [80u16, 100] {
        let row = field_row_text(&mut app, width, 24, 0);
        assert!(row.contains("END99"), "{width}: {row}");
        assert!(
            !row.contains("https://example.com"),
            "{width} still shows the start of the url: {row}"
        );
    }
}

#[test]
fn grapheme_edits_keep_real_letters_together() {
    let emoji = "👩🏽‍💻";
    let marked = format!("東京{emoji}e\u{0301}");
    let kept = format!("東京{emoji}");
    let mut app = app_with_template();
    app.template.as_mut().unwrap().name = marked;
    app.selected_row = 0;
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    assert_eq!(form_state(&app).get("name"), kept);
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    assert_eq!(form_cursor(&app), "東京".len());
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.template.as_ref().unwrap().name, kept);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(form_state(&app).get("name"), kept);
    let hit = {
        let _ = field_row_text(&mut app, 80, 24, 0);
        app.form_line_hits
            .borrow()
            .iter()
            .find(|hit| hit.field_idx == 0)
            .copied()
            .expect("name field hit")
    };
    send_mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        hit.rect.x + 1,
        hit.rect.y,
    );
    assert_eq!(form_cursor(&app), 0);
}

#[test]
fn path_prompts_edit_with_the_same_keys() {
    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    let text = frame_text_sized(&mut app, 80, 24);
    assert!(text.contains("Ctrl+U: clear"), "{text}");
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('X'), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::NewPrompt { path, .. }) => assert_eq!(path, "./welcoXme"),
        other => panic!("expected NewPrompt, got {other:?}"),
    }
    send_key(&mut app, KeyCode::Home, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('Z'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::End, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);
    match &app.modal {
        Some(Modal::NewPrompt { path, cursor, .. }) => {
            assert_eq!(path, "");
            assert_eq!(*cursor, 0);
        }
        other => panic!("expected NewPrompt, got {other:?}"),
    }

    let mut app = chrome_app();
    send_key(&mut app, KeyCode::Char('o'), KeyModifiers::NONE);
    let text = frame_text_sized(&mut app, 80, 24);
    assert!(text.contains("Ctrl+U: clear"), "{text}");
    assert!(text.contains("Enter: open"), "{text}");

    let mut app = app_with_template();
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::NONE);
    let text = frame_text_sized(&mut app, 80, 24);
    assert!(text.contains("Ctrl+U: clear"), "{text}");
    assert!(text.contains("Enter or Ctrl+S: save"), "{text}");
}
