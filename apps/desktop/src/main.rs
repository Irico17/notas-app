//! Notas — quick notes for Windows and macOS (Dioxus desktop).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod ai;
mod bus;
mod disk;
mod docs;
mod editor;
mod history;
mod i18n;
mod icons;
mod instance;
mod js;
mod logging;
mod obsidian;
mod palette;
mod prefs;
mod review;
mod shell;
mod state;
mod sync;
mod system;
mod tray;
mod ui;
mod update;
mod voice;
mod ws_bridge;

use std::sync::{LazyLock, OnceLock};

use base64::Engine;
use dioxus::desktop::tao::window::{Icon, Theme as TaoTheme};
use dioxus::desktop::{Config, LogicalPosition, LogicalSize, WindowBuilder, WindowCloseBehaviour};
use notas_core::{Appearance, FichaTone, Lang, Settings, Theme};

pub const ICON_32: &[u8] = include_bytes!("../assets/icons/32x32.png");
const ICON_256: &[u8] = include_bytes!("../assets/icons/256x256.png");
const ICON_128: &[u8] = include_bytes!("../assets/icons/128x128.png");

pub static ICON_DATA_URL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(ICON_128)
    )
});

const THEMES_CSS: &str = include_str!("../assets/themes.css");
const APP_CSS: &str = include_str!("../assets/app.css");
const DESKTOP_CSS: &str = include_str!("../assets/desktop.css");
const PALETTE_CSS: &str = include_str!("../assets/palette.css");
const DRAW_CSS: &str = include_str!("../assets/draw.css");
const EDITOR_JS: &str = include_str!("../assets/editor.js");

/// Values computed before the window exists.
#[derive(Clone)]
pub struct Boot {
    pub settings: Settings,
    pub system_dark: bool,
    pub system_lang: Lang,
    pub draft: (String, String, Vec<String>),
}

static BOOT: OnceLock<Boot> = OnceLock::new();

static T0: OnceLock<std::time::Instant> = OnceLock::new();

/// Logs a startup milestone with the time since the process started (once per label).
pub fn startup_mark(label: &'static str) {
    static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    if let Ok(mut seen) = SEEN.lock() {
        if seen.contains(&label) {
            return;
        }
        seen.push(label);
    }
    let ms = T0.get().map_or(0, |t| t.elapsed().as_millis());
    log::info!("startup: {label} at {ms} ms");
}

pub fn boot() -> Boot {
    BOOT.get().cloned().unwrap_or_else(|| Boot {
        settings: Settings::default(),
        system_dark: false,
        system_lang: Lang::Es,
        draft: Default::default(),
    })
}

/// Background color of the first frame (avoids a white flash in dark themes).
fn first_frame_bg(theme: Theme, tone: FichaTone, dark: bool) -> (u8, u8, u8, u8) {
    match (theme, dark) {
        (Theme::Habitual, false) => (0xff, 0xff, 0xff, 0xff),
        (Theme::Habitual, true) => (0x1e, 0x1e, 0x1e, 0xff),
        (Theme::Ficha, false) => (0xff, 0xfb, 0xf3, 0xff),
        (Theme::Ficha, true) => match tone {
            FichaTone::Carbon => (0x16, 0x16, 0x16, 0xff),
            FichaTone::Negro => (0, 0, 0, 0xff),
            FichaTone::Pizarra => (0x20, 0x20, 0x20, 0xff),
        },
        (Theme::Bitacora, false) => (0xfb, 0xfb, 0xf8, 0xff),
        (Theme::Bitacora, true) => (0x0b, 0x13, 0x0f, 0xff),
    }
}

fn main() {
    // `notas --quit`: closes the running app saving everything (used by the install script).
    if std::env::args().any(|a| a == "--quit") {
        instance::notify_running("quit");
        return;
    }
    T0.get_or_init(std::time::Instant::now);
    logging::init(prefs::config_dir().join("notas.log"));
    log::info!("Notas {} starting", env!("CARGO_PKG_VERSION"));

    let Some(_primary) = instance::acquire() else {
        log::info!("another instance is running; asked it to show up");
        return;
    };

    let mut settings = prefs::load_settings();
    // The login entry is only read here (see `verify_autostart`). If it was removed outside
    // Notas, the switch in Settings shows it as off.
    if settings.start_with_system {
        match system::verify_autostart() {
            Ok(true) => {}
            Ok(false) => {
                log::info!("autostart: the login entry was removed; leaving it off");
                settings.start_with_system = false;
                prefs::save_settings(&settings);
            }
            Err(e) => log::warn!("autostart check: {e}"),
        }
    }
    let system_dark = system::system_prefers_dark();
    let system_lang = Lang::from_locale(&sys_locale::get_locale().unwrap_or_else(|| "es".into()));
    let draft = actions::load_draft();
    let hidden = std::env::args().any(|a| a == "--hidden");

    // Background work that must not delay the first window. The speech model (~700 MB in
    // memory) is loaded by the first dictation and freed when idle, unless the user asked to
    // keep it loaded.
    let _ = std::thread::Builder::new()
        .name("notas-warmup".into())
        .spawn(move || {
            let dir = notas_voice::models_dir();
            let status = notas_voice::model_status(&dir);
            log::info!(
                "voice models in {}: ready={} ({} of {} bytes)",
                dir.display(),
                status.ready,
                status.present_bytes,
                status.total_bytes
            );
        });
    voice::set_keep_loaded(settings.voice.keep_loaded);
    voice::start_idle_unload();

    let dark = match settings.appearance {
        Appearance::Light => false,
        Appearance::Dark => true,
        Appearance::System => system_dark,
    };
    let lang_code = match settings
        .lang
        .resolve(&sys_locale::get_locale().unwrap_or_default())
    {
        Lang::Es => "es",
        Lang::En => "en",
    };

    // Window geometry: the core default (720×520, no position) means "never saved".
    let w = &settings.window;
    let fresh = w.x.is_none() && (w.width - 720.0).abs() < 1.0 && (w.height - 520.0).abs() < 1.0;
    let (width, height) = if fresh {
        (1120.0, 740.0)
    } else {
        (w.width.max(420.0), w.height.max(460.0))
    };
    let mut window = WindowBuilder::new()
        .with_title("Notas")
        .with_inner_size(LogicalSize::new(width, height))
        .with_min_inner_size(LogicalSize::new(420.0, 460.0))
        .with_visible(!hidden)
        .with_theme(match settings.appearance {
            Appearance::System => None,
            _ => Some(if dark {
                TaoTheme::Dark
            } else {
                TaoTheme::Light
            }),
        });
    if let (Some(x), Some(y)) = (w.x, w.y) {
        // Ignore positions far off-screen (monitor unplugged).
        if (-200.0..10_000.0).contains(&x) && (-50.0..10_000.0).contains(&y) {
            window = window.with_position(LogicalPosition::new(x, y));
        }
    }
    match dioxus::desktop::icon_from_memory::<Icon>(ICON_256) {
        Ok(icon) => window = window.with_window_icon(Some(icon)),
        Err(e) => log::warn!("window icon: {e}"),
    }

    let theme = actions::theme_name(settings.theme);
    let tone = actions::tone_name(settings.ficha_tone);
    let appearance = if dark { "dark" } else { "light" };
    let head = format!(
        "<meta name=\"color-scheme\" content=\"light dark\">\
         <script>document.documentElement.dataset.theme='{theme}';document.documentElement.dataset.appearance='{appearance}';document.documentElement.dataset.tone='{tone}';\
         document.documentElement.lang='{lang_code}';document.documentElement.style.colorScheme='{appearance}';</script>\
         <style>{THEMES_CSS}</style><style>{APP_CSS}</style><style>{DESKTOP_CSS}</style><style>{PALETTE_CSS}</style><style>{DRAW_CSS}</style>\
         <script>{EDITOR_JS}</script>"
    );

    // WebView2 profile: follows $NOTAS_CONFIG_DIR when set, so a test / portable instance
    // never shares (and fights over) the installed app's profile.
    let data_dir = match std::env::var_os("NOTAS_CONFIG_DIR").filter(|p| !p.is_empty()) {
        Some(_) => prefs::config_dir().join("webview"),
        None => dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("notas")
            .join("webview"),
    };
    let mut cfg = Config::new()
        .with_window(window)
        .with_custom_head(head)
        .with_background_color(first_frame_bg(settings.theme, settings.ficha_tone, dark))
        .with_close_behaviour(WindowCloseBehaviour::WindowHides)
        .with_exits_when_last_window_closes(false)
        .with_data_directory(data_dir)
        .with_disable_context_menu(!cfg!(debug_assertions))
        // Native HTML drag and drop, so images dropped from the file manager reach the editor
        // with their bytes (Dioxus' own handler replaces them with a placeholder on Windows).
        .with_disable_drag_drop_handler(true);
    // Debug builds: optional DevTools protocol port for automated UI checks.
    #[cfg(all(debug_assertions, windows))]
    if let Ok(port) = std::env::var("NOTAS_DEVTOOLS_PORT") {
        cfg = cfg.with_windows_browser_args(format!("--remote-debugging-port={port}"));
    }
    if !cfg!(target_os = "macos") {
        // Windows/Linux: no menu bar (macOS keeps the default Edit menu for copy/paste).
        cfg = cfg.with_menu(None);
    }

    sync::set_targets(settings.sync.clone());
    sync::start_scheduler();
    let _ = BOOT.set(Boot {
        settings,
        system_dark,
        system_lang,
        draft,
    });
    startup_mark("launching window");
    dioxus::LaunchBuilder::desktop()
        .with_cfg(cfg)
        .launch(ui::app::App);
}
