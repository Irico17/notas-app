//! # notas-core
//!
//! Shared core of Notas, used by the desktop app and (compiled to wasm32) by the Obsidian
//! plugin. Everything is pure — no IO, no threads — except the [`fs`] module behind the
//! `fs` feature.
//!
//! Notes stay plain Markdown: [`plan_capture`] decides the file and the text (see
//! [`compose`] for the exact formats), [`note_meta`] reads a note back for the list, and
//! [`search`](search()) ranks notes for a query.

#![warn(missing_docs)]

pub mod attach;
pub mod cards;
pub mod compose;
pub mod diff;
pub mod fuzzy;
pub mod links;
pub mod meta;
pub mod model;
pub mod note;
pub mod paths;
pub mod search;
pub mod settings;
pub mod templates;
pub mod vault;

#[cfg(feature = "fs")]
pub mod fs;
#[cfg(feature = "fs")]
pub mod obsidian;

pub use attach::{
    document_link, embed_link, encode_link_path, join_within, link_style_from_obsidian,
    pasted_image_name, percent_decode, resolve_link, LinkFormat, LinkStyle,
};
pub use cards::{
    add_to_glossary, find_glossary, glossary_name, new_glossary, Card, Progress as CardProgress,
};
pub use compose::{
    append_block, append_separator, apply_append, auto_note_name, normalize_tags, plan_capture,
    render_template,
};
pub use diff::{line_diff, DiffKind, DiffLine};
pub use fuzzy::{fuzzy_match, fuzzy_match_words, rank_labels, rank_paths, FuzzyMatch, PathHit};
pub use links::{rename_wikilinks, LinkRename};
pub use meta::{clean_inline, note_meta, parse_frontmatter, split_frontmatter, Frontmatter};
pub use model::{
    Capture, Destination, Lang, NoteMeta, VaultInfo, VaultLayout, View, WriteMode, WritePlan,
};
pub use note::{
    block_times, frontmatter_created, frontmatter_tags, join_front_block, set_frontmatter_tags,
    split_front_block,
};
pub use paths::{
    daily_note_path, daily_note_path_lang, format_moment, format_moment_lang, moment_matches,
    normalize_rel, sanitize_filename,
};
pub use search::{find_in_text, fold, search, TextHit};
pub use settings::{
    AfterSave, AiProvider, AiSettings, Appearance, FichaTone, Settings, SyncTarget, Theme, UiLang,
    VoiceSettings, WindowSettings,
};
pub use templates::{
    detect_templates_folder, is_templates_folder_name, render_template_with, template_for_folder,
    template_name, templates_config_from_obsidian, TemplateConfig,
};
pub use vault::{daily_template_from_obsidian, layout_from_obsidian, parse_obsidian_vaults};

#[cfg(feature = "fs")]
pub use fs::{
    atomic_write, config_dir, default_notes_dir, detect_vaults, Error, Overview, Result, Vault,
    MAX_ATTACHMENT_BYTES,
};
#[cfg(feature = "fs")]
pub use obsidian::{
    ensure_obsidian_folder, obsidian_config_path, obsidian_path_uri, obsidian_vault_id,
    obsidian_vault_uri, register_obsidian_vault, register_obsidian_vault_in, ObsidianVault,
};

/// Re-export so callers build [`Capture::at`] with the same chrono version.
pub use chrono;
