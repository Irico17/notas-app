//! Inline SVG icons (one family: 24×24 viewBox, 1.7 stroke, no fill — see `.icon` in app.css).
//! Paths come from the approved symbol set in `assets/preview.html`, plus a few in the same style.

use dioxus::prelude::*;

fn paths(name: &str) -> &'static str {
    match name {
        "folder" => {
            r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#
        }
        "template" => {
            r#"<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 7h8M8 11h3M8 15h3M13.5 11h2.5v6h-2.5z"/>"#
        }
        "table" => {
            r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 10h18M3 15h18M9 5v14M15 5v14"/>"#
        }
        "theme" => {
            r#"<path d="M12 3a9 9 0 1 0 9 9c0-1.7-1.3-2.4-2.6-2.1l-1.6.4A2.5 2.5 0 0 1 14 7.8V7a4 4 0 0 0-2-4z"/><circle cx="7.5" cy="12" r="1"/><circle cx="10" cy="8" r="1"/><circle cx="12" cy="16.5" r="1"/>"#
        }
        "contrast" => {
            r#"<circle cx="12" cy="12" r="8"/><path d="M12 4v16"/><path d="M12 7h3M12 11h4.5M12 15h4M12 19h2"/>"#
        }
        "folder-plus" => {
            r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M12 10.5v5M9.5 13h5"/>"#
        }
        "inbox" => r#"<path d="M4 13h4l2 3h4l2-3h4M4 13l2-8h12l2 8v6H4z"/>"#,
        "cal" => {
            r#"<rect x="4" y="5" width="16" height="15" rx="2"/><path d="M8 3v4M16 3v4M4 10h16"/>"#
        }
        "pin" => {
            r#"<path d="M15 4l5 5-3 1-3 3 .5 4.5L13 19l-3.5-3.5L5 20l-1-1 4.5-4.5L5 11l1.5-1.5L11 10l3-3z"/>"#
        }
        "notes" => {
            r#"<rect x="5" y="3" width="14" height="18" rx="2"/><path d="M9 8h6M9 12h6M9 16h3"/>"#
        }
        "history" => {
            r#"<path d="M3.5 12a8.5 8.5 0 1 0 2.5-6"/><path d="M3 4v4h4"/><path d="M12 8v4.5l3 2"/>"#
        }
        "search" => r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/>"#,
        "edit" => r#"<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>"#,
        "mic" => {
            r#"<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/>"#
        }
        "voice-note" => {
            r#"<rect x="3" y="5" width="18" height="14" rx="3"/><path d="M7 10.5v3M10 8.5v7M13 10v4M16 9v6"/>"#
        }
        "draw" => {
            r#"<rect x="3" y="4" width="8" height="6" rx="1.5"/><circle cx="17" cy="16" r="4"/><path d="M7 10v4a2 2 0 0 0 2 2h4"/>"#
        }
        "cards" => {
            r#"<rect x="3" y="7" width="13" height="13" rx="2"/><path d="M8 4h11a2 2 0 0 1 2 2v10"/><path d="M6.5 13.5l2 2 4-4"/>"#
        }
        "book" => {
            r#"<path d="M5 5a2 2 0 0 1 2-2h12v18H7a2 2 0 0 1-2-2z"/><path d="M5 17a2 2 0 0 1 2-2h12M9.5 7.5h5"/>"#
        }
        "check" => r#"<path d="M9 6h11M9 12h11M9 18h11M4 6l1 1 2-2M4 12l1 1 2-2M4 18l1 1 2-2"/>"#,
        "document" => {
            r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M9 13h6M9 17h4"/>"#
        }
        "external" => {
            r#"<path d="M14 4h6v6M20 4l-9 9"/><path d="M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4"/>"#
        }
        "photo" => {
            r#"<rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="9" cy="10" r="2"/><path d="M21 16l-5-5-9 8"/>"#
        }
        "spark" => {
            r#"<path d="M12 3l1.8 4.7 4.7 1.8-4.7 1.8L12 16l-1.8-4.7L5.5 9.5l4.7-1.8z"/><path d="M19 15l.8 2.2L22 18l-2.2.8L19 21l-.8-2.2L16 18l2.2-.8z"/>"#
        }
        "gear" => {
            r#"<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M4.2 4.2l2.1 2.1M17.7 17.7l2.1 2.1M2 12h3M19 12h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1"/>"#
        }
        "down" => r#"<path d="M6 9l6 6 6-6"/>"#,
        "ok" => r#"<path d="M5 12l5 5L20 7"/>"#,
        "share" => {
            r#"<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>"#
        }
        "sidebar" => r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>"#,
        "close" => r#"<path d="M6 6l12 12M18 6L6 18"/>"#,
        "download" => r#"<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>"#,
        "trash" => r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>"#,
        "copy" => {
            r#"<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>"#
        }
        "replace" => r#"<path d="M4 7h12l-3-3M20 17H8l3 3"/>"#,
        "below" => r#"<path d="M5 5h14M5 10h14M12 14v6M9 17l3 3 3-3"/>"#,
        "alert" => r#"<path d="M12 4l9 16H3z"/><path d="M12 10v4M12 17v.5"/>"#,
        "info" => r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8v.5"/>"#,
        "send" => r#"<path d="M5 12h12M13 7l5 5-5 5"/>"#,
        "stop" => r#"<rect x="6" y="6" width="12" height="12" rx="2"/>"#,
        "wave" => r#"<path d="M4 12h2M8 8v8M12 5v14M16 9v6M20 12h0"/>"#,
        "globe" => {
            r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>"#
        }
        "key" => r#"<circle cx="8" cy="15" r="4"/><path d="M11 12l8-8M16 7l2 2"/>"#,
        "reveal" => {
            r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M10 13h6M13 10l3 3-3 3"/>"#
        }
        "cloud" => {
            r#"<path d="M7 18.5a4.5 4.5 0 0 1-.7-8.95A6 6 0 0 1 17.8 8.6 4.5 4.5 0 0 1 17.5 18.5z"/>"#
        }
        "cloud-check" => {
            r#"<path d="M7 18.5a4.5 4.5 0 0 1-.7-8.95A6 6 0 0 1 17.8 8.6 4.5 4.5 0 0 1 17.5 18.5z"/><path d="M9.5 13.8l1.9 1.9 3.6-3.6"/>"#
        }
        "cloud-up" => {
            r#"<path d="M7 18.5a4.5 4.5 0 0 1-.7-8.95A6 6 0 0 1 17.8 8.6 4.5 4.5 0 0 1 17.5 18.5z"/><path d="M12 16.2v-4.6M9.8 13.6l2.2-2.2 2.2 2.2"/>"#
        }
        "cloud-down" => {
            r#"<path d="M7 18.5a4.5 4.5 0 0 1-.7-8.95A6 6 0 0 1 17.8 8.6 4.5 4.5 0 0 1 17.5 18.5z"/><path d="M12 11.4v4.6M9.8 13.8l2.2 2.2 2.2-2.2"/>"#
        }
        "vault" => {
            r#"<path d="M12 3l7.5 4.5v9L12 21l-7.5-4.5v-9z"/><path d="M12 3v18M4.5 7.5L12 12l7.5-4.5"/>"#
        }
        "cloud-alert" => {
            r#"<path d="M7 18.5a4.5 4.5 0 0 1-.7-8.95A6 6 0 0 1 17.8 8.6 4.5 4.5 0 0 1 17.5 18.5z"/><path d="M12 11.2v2.6M12 16v.3"/>"#
        }
        "sync" => {
            r#"<path d="M19.5 9A8 8 0 0 0 5.2 7.2L4 8.5M4 4v4.5h4.5M4.5 15a8 8 0 0 0 14.3 1.8l1.2-1.3M20 20v-4.5h-4.5"/>"#
        }
        "repo" => {
            r#"<path d="M6 4h11a1 1 0 0 1 1 1v13H7.5A1.5 1.5 0 0 0 6 19.5zM6 19.5A1.5 1.5 0 0 0 7.5 21H18v-3"/><path d="M9.5 8h5"/>"#
        }
        "lock" => {
            r#"<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>"#
        }
        _ => "",
    }
}

/// `<svg class="icon {class}">` with the paths of `name`.
#[component]
pub fn Icon(name: &'static str, #[props(default = "")] class: &'static str) -> Element {
    let cls = if class.is_empty() {
        "icon".to_string()
    } else {
        format!("icon {class}")
    };
    rsx! {
        svg {
            class: "{cls}",
            view_box: "0 0 24 24",
            "aria-hidden": "true",
            dangerous_inner_html: paths(name),
        }
    }
}
