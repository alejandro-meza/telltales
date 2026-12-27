use super::state::{Menu, Page};
use super::text::Lang;
use super::view::draw;
use crate::manage::Context;
use console::Key;
use unicode_width::UnicodeWidthStr;

fn context(backend: &'static str, project: &std::path::Path) -> Context {
    Context {
        backend,
        project: project.to_owned(),
        // Everything, the registration included, stays inside the temporary project.
        project_registration: true,
        plain: true,
        numbered: false,
    }
}

/// A menu that finds every tool, whatever this machine has installed.
fn open(ctx: &mut Context, lang: Lang) -> Menu<'_> {
    let mut menu = Menu::new(ctx, lang);
    menu.shown = menu.ctx.sections().to_vec();
    menu
}

fn text(menu: &Menu<'_>, width: usize) -> Vec<String> {
    let (rows, _) = draw(menu, width);
    rows.iter()
        .map(|row| row.iter().map(|span| span.text.as_str()).collect())
        .collect()
}

fn press(menu: &mut Menu<'_>, keys: &[Key]) {
    for key in keys {
        menu.press(key.clone());
    }
}

#[test]
fn every_page_fits_in_80_by_24_in_both_languages() {
    let tmp = tempfile::tempdir().unwrap();
    for lang in [Lang::En, Lang::Es] {
        for backend in crate::manage::BACKENDS {
            let mut ctx = context(backend, tmp.path());
            let mut menu = open(&mut ctx, lang);
            for page in menu.items() {
                if matches!(page, "language" | "quit") {
                    continue;
                }
                menu.focus = page;
                menu.press(Key::Enter);
                // Something pending makes the longest help.
                menu.press(Key::Tab);
                if matches!(menu.page, Page::Sections | Page::Options) {
                    menu.press(Key::Char(' '));
                }
                let rows = text(&menu, 80);
                let filled = rows.iter().filter(|row| !row.is_empty()).count();
                assert!(filled <= 24, "{backend} {page}: {filled} rows");
                for row in rows {
                    // The screen clips paths, item lists and the line itself.
                    let clipped = ["/", "\\", " | ", ", "]
                        .iter()
                        .any(|part| row.contains(part));
                    assert!(row.width() < 80 || clipped, "{row}");
                }
                menu.press(Key::Escape);
                if menu.page == Page::Discard {
                    press(&mut menu, &[Key::ArrowDown, Key::Enter]);
                }
                assert!(menu.page == Page::Home);
            }
        }
    }
}

#[test]
fn several_sections_are_saved_together_where_the_title_says() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join(".claude/telltales.yaml");
    let mut ctx = context("claude", tmp.path());
    let mut menu = open(&mut ctx, Lang::En);
    menu.focus = "sections";
    menu.press(Key::Enter);
    for name in ["kimi", "duration", "pi"] {
        menu.focus = name;
        menu.press(Key::Char(' '));
    }
    menu.press(Key::Char(' ')); // pi goes back to how it was
    assert_eq!(menu.pending.len(), 2);
    assert!(!file.exists());

    menu.press(Key::Enter);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains("kimi: false") && saved.contains("duration: false"));
    assert!(!saved.contains("pi: "));
    assert!(menu.pending.is_empty());
    assert_eq!(menu.focus, "pi");
    assert!(menu.notice[0].1.starts_with("✓ Saved 2 changes to"));
}

#[test]
fn leaving_with_changes_asks_and_a_failed_save_keeps_them() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join(".claude/telltales.yaml");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "- not a mapping\n").unwrap();
    let mut ctx = context("claude", tmp.path());
    let mut menu = open(&mut ctx, Lang::En);
    menu.focus = "options";
    press(&mut menu, &[Key::Enter, Key::ArrowRight, Key::Enter]);
    assert_eq!(menu.pending.len(), 1);
    assert!(menu.notice[0].1.starts_with('✗'));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "- not a mapping\n");

    menu.press(Key::Escape);
    assert_eq!((menu.page, menu.focus), (Page::Discard, "keep"));
    menu.press(Key::Enter);
    assert_eq!(menu.page, Page::Options);
    press(&mut menu, &[Key::Escape, Key::ArrowDown, Key::Enter]);
    assert_eq!(menu.page, Page::Home);
    assert!(menu.pending.is_empty());
}

#[test]
fn installing_shows_the_plan_and_never_replaces_another_tool() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join(".claude/settings.json");
    let mut ctx = context("claude", tmp.path());
    let mut menu = open(&mut ctx, Lang::En);
    assert_eq!(menu.focus, "install");
    menu.press(Key::Enter);
    assert!(!file.exists());
    menu.press(Key::Enter);
    assert!(std::fs::read_to_string(&file).unwrap().contains(" render"));
    assert_eq!((menu.page, menu.focus), (Page::Home, "sections"));

    menu.focus = "uninstall";
    menu.press(Key::Enter);
    assert_eq!(menu.focus, "cancel");
    press(&mut menu, &[Key::ArrowDown, Key::Enter]);
    assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), "{}");

    let foreign = r#"{"statusLine":{"type":"command","command":"other"}}"#;
    std::fs::write(&file, foreign).unwrap();
    let mut menu = open(&mut ctx, Lang::En);
    menu.press(Key::Enter);
    assert_eq!(menu.items(), ["back"]);
    menu.press(Key::Enter);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), foreign);
}

#[test]
fn the_preview_follows_the_changes_before_they_are_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ctx = context("claude", tmp.path());
    let mut menu = open(&mut ctx, Lang::En);
    menu.focus = "sections";
    menu.press(Key::Enter);
    let line = |menu: &Menu<'_>| text(menu, 80)[4..7].join("\n");
    assert!(line(&menu).contains("Opus 5"));
    menu.focus = "model";
    menu.press(Key::Char(' '));
    assert!(!line(&menu).contains("Opus 5"));
    menu.focus = "lumo";
    assert!(line(&menu).contains("lumo"));
    menu.press(Key::Char(' '));
    assert!(!line(&menu).contains("lumo"));
}

#[test]
fn the_focus_moves_in_the_order_shown() {
    let tmp = tempfile::tempdir().unwrap();
    for backend in crate::manage::BACKENDS {
        let mut ctx = context(backend, tmp.path());
        let mut menu = open(&mut ctx, Lang::En);
        for page in menu.items() {
            if matches!(page, "language" | "quit" | "sections") {
                continue;
            }
            menu.focus = page;
            menu.press(Key::Enter);
            let mut last = 0;
            for item in menu.items() {
                menu.focus = item;
                let (_, row) = draw(&menu, 80);
                assert!(row > last, "{backend} {page} {item}");
                last = row;
            }
            menu.press(Key::Escape);
        }
    }
}

#[test]
fn tools_that_are_not_installed_stay_out() {
    let tmp = tempfile::tempdir().unwrap();
    let mut ctx = context("claude", tmp.path());
    let mut menu = Menu::new(&mut ctx, Lang::En);
    menu.shown = vec!["prompt", "model", "codex", "skills"];
    assert!(text(&menu, 80).iter().any(|row| row.contains("4 of 4 on")));
    menu.focus = "sections";
    menu.press(Key::Enter);
    assert_eq!(menu.items(), ["prompt", "model", "skills", "codex"]);
    let page = text(&menu, 80).join("\n");
    assert!(page.contains("codex") && !page.contains("kimi") && !page.contains("handoff"));

    menu.shown = vec!["prompt", "skills"];
    menu.press(Key::ArrowRight); // nothing on that side
    assert_eq!(menu.focus, "prompt");
    assert!(!text(&menu, 80).join("\n").contains("Plugins"));
}

#[test]
fn the_codex_footer_offers_handoff_only_with_its_kit() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = context("codex-mcp", tmp.path());
    assert!(!ctx.installed_sections().contains(&"handoff"));
    let hooks = tmp.path().join(".codex/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    for script in ["load_handoff.py", "precompact_check.py"] {
        std::fs::write(hooks.join(script), "").unwrap();
    }
    assert_eq!(ctx.installed_sections(), ctx.sections());
}
