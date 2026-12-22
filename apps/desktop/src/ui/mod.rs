//! Components. The markup and class names follow `assets/preview.html` / `assets/app.css`.

pub mod app;
pub mod clone_sheet;
pub mod doc_pane;
pub mod editor_pane;
pub mod folder_menu;
pub mod history_sheet;
pub mod list;
pub mod palette;
pub mod review_sheet;
pub mod settings;
pub mod sidebar;
pub mod sync_sheet;
pub mod templates;
pub mod toast;
pub mod update_banner;

/// `base` plus each class whose flag is set.
pub fn cls(base: &str, extra: &[(bool, &str)]) -> String {
    let mut s = base.to_string();
    for (on, c) in extra {
        if *on {
            s.push(' ');
            s.push_str(c);
        }
    }
    s
}

/// Shortcut label adapted to the OS (`Ctrl` → `⌘` on macOS).
pub fn display_keys(k: &str) -> String {
    if cfg!(target_os = "macos") {
        k.replace("Ctrl+", "⌘")
            .replace("Alt+", "⌥")
            .replace("Shift+", "⇧")
    } else {
        k.to_string()
    }
}

pub fn mod_key(k: &str) -> String {
    display_keys(&format!("Ctrl+{k}"))
}

pub fn kbd(k: &str) -> dioxus::prelude::Element {
    use dioxus::prelude::*;
    let label = display_keys(k);
    rsx! { span { class: "kbd", "{label}" } }
}
