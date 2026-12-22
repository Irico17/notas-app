//! Study: a review session over the vault's `term::meaning` cards (spaced repetition), and
//! sending words to the glossary note.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;

use dioxus::prelude::*;
use notas_core::{Card, CardProgress};

use crate::actions::{self, blocking, spawn_app, toast};
use crate::disk;
use crate::i18n::{tr, trf};
use crate::prefs::config_dir;
use crate::state::{AppState, ToastAction, ToastKind};

/// Cards per session.
const SESSION: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Note the card comes from.
    pub path: String,
    pub card: Card,
    /// Already missed in this session.
    pub missed: bool,
}

/// The open review sheet.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Review {
    pub loading: bool,
    /// Every card of the vault.
    pub all: usize,
    pub queue: VecDeque<Item>,
    /// Cards in this session, and how many were known at the first try.
    pub total: usize,
    pub knew: usize,
    pub shown: bool,
    /// Glossary note and how many of its words have no meaning yet.
    pub glossary: Option<String>,
    pub undefined: usize,
}

pub static REVIEW: GlobalSignal<Option<Review>> = Signal::global(|| None);

fn progress_path() -> PathBuf {
    config_dir().join("review.json")
}

fn load_progress() -> BTreeMap<String, CardProgress> {
    std::fs::read(progress_path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Progress follows the term, so rewriting a meaning or moving the note keeps it.
fn key(card: &Card) -> String {
    card.front.to_lowercase()
}

fn today() -> i64 {
    chrono::Local::now()
        .date_naive()
        .signed_duration_since(chrono::NaiveDate::default())
        .num_days()
}

pub fn close() {
    *REVIEW.write() = None;
}

pub fn open(state: AppState) {
    start(state, false);
}

/// Starts a session with the cards due today (`ahead`: with any, the soonest due first).
pub fn start(state: AppState, ahead: bool) {
    actions::close_popover(state);
    let Some(vault) = state.vault.peek().clone() else {
        return;
    };
    *REVIEW.write() = Some(Review {
        loading: true,
        ..Default::default()
    });
    let over = state.settings.peek().templates_folder.clone();
    spawn_app(async move {
        actions::flush_autosave(state).await;
        let res = blocking(move || {
            let skip = vault.templates_folder(&over);
            let mut seen = std::collections::HashSet::new();
            let cards: Vec<Item> = vault
                .cards(skip.as_deref())
                .unwrap_or_default()
                .into_iter()
                .filter(|(_, c)| seen.insert(key(c)))
                .map(|(path, card)| Item {
                    path,
                    card,
                    missed: false,
                })
                .collect();
            let all = cards.len();
            let progress = load_progress();
            let due = |i: &Item| progress.get(&key(&i.card)).map_or(i64::MIN, |p| p.due);
            let now = today();
            let mut queue: Vec<Item> = cards
                .into_iter()
                .filter(|i| ahead || due(i) <= now)
                .collect();
            queue.sort_by_key(due);
            queue.truncate(SESSION);
            let paths = vault.note_paths().unwrap_or_default();
            let glossary = notas_core::find_glossary(&paths).cloned();
            let undefined = glossary
                .as_ref()
                .and_then(|g| vault.read(g).ok())
                .map_or(0, |t| {
                    t.lines()
                        .filter_map(|l| l.trim().strip_prefix("- [ ]"))
                        .filter(|l| !l.trim().is_empty() && !l.contains("::"))
                        .count()
                });
            Review {
                loading: false,
                all,
                total: queue.len(),
                queue: queue.into(),
                knew: 0,
                shown: false,
                glossary,
                undefined,
            }
        })
        .await;
        // Closed meanwhile: leave it closed.
        if REVIEW.peek().is_some() {
            *REVIEW.write() = res;
        }
    });
}

pub fn show_answer() {
    if let Some(r) = REVIEW.write().as_mut() {
        r.shown = !r.queue.is_empty();
    }
}

/// Answer to the card on screen. A missed card comes back at the end of the session.
pub fn answer(knew: bool) {
    let item = {
        let mut g = REVIEW.write();
        let Some(r) = g.as_mut().filter(|r| r.shown) else {
            return;
        };
        let Some(mut item) = r.queue.pop_front() else {
            return;
        };
        r.shown = false;
        if knew {
            r.knew += usize::from(!item.missed);
        } else {
            item.missed = true;
            r.queue.push_back(item.clone());
        }
        item
    };
    // The schedule counts the first answer only.
    if knew && item.missed {
        return;
    }
    let mut all = load_progress();
    let p = all.entry(key(&item.card)).or_default();
    *p = p.answer(knew, today());
    match serde_json::to_vec(&all) {
        Ok(b) => {
            if let Err(e) = notas_core::atomic_write(&progress_path(), &b) {
                log::error!("saving review progress: {e}");
            }
        }
        Err(e) => log::error!("saving review progress: {e}"),
    }
}

/// Ctrl+Shift+G: the selection (or the word at the cursor) goes to the glossary's "to learn"
/// list; the glossary is created when the vault has none.
pub fn add_word(state: AppState) {
    spawn_app(async move {
        let word = crate::editor::get_word(state).await;
        let word = word.split_whitespace().collect::<Vec<_>>().join(" ");
        let lang = state.lang();
        if word.is_empty() || word.chars().count() > 80 {
            toast(state, ToastKind::Info, tr(lang, "gloss_none"), None);
            return;
        }
        let Some(vault) = state.vault.peek().clone() else {
            return;
        };
        // The glossary may be the open note.
        actions::flush_autosave(state).await;
        let (v, w) = (vault.clone(), word.clone());
        let res = blocking(move || -> Result<(String, bool), String> {
            let paths = v.note_paths().map_err(|e| e.to_string())?;
            if let Some(rel) = notas_core::find_glossary(&paths) {
                let text = v.read(rel).map_err(|e| e.to_string())?;
                return match notas_core::add_to_glossary(&text, &w, lang) {
                    Some(new) => v
                        .write(rel, &new)
                        .map(|()| (rel.clone(), true))
                        .map_err(|e| e.to_string()),
                    None => Ok((rel.clone(), false)),
                };
            }
            let text = notas_core::new_glossary(lang);
            let text = notas_core::add_to_glossary(&text, &w, lang).unwrap_or(text);
            let rel = notas_core::paths::join_rel(
                &v.layout.notes_folder,
                &format!("{}.md", notas_core::glossary_name(lang)),
            );
            v.create_note(&rel, &text)
                .map(|rel| (rel, true))
                .map_err(|e| e.to_string())
        })
        .await;
        match res {
            Some(Ok((rel, added))) => {
                if added && state.selected.peek().as_deref() == Some(rel.as_str()) {
                    if let Some((stamp, full)) = disk::read(&vault, &rel) {
                        actions::apply_disk_version(state, stamp, &full);
                    }
                }
                toast(
                    state,
                    if added {
                        ToastKind::Success
                    } else {
                        ToastKind::Info
                    },
                    trf(
                        lang,
                        if added { "gloss_added" } else { "gloss_exists" },
                        &[&word],
                    ),
                    Some((tr(lang, "open").to_string(), ToastAction::Open(rel))),
                );
                actions::reload(state);
            }
            Some(Err(e)) => {
                log::error!("glossary: {e}");
                toast(
                    state,
                    ToastKind::Error,
                    trf(lang, "gloss_failed", &[&e]),
                    None,
                );
            }
            None => {}
        }
    });
}
