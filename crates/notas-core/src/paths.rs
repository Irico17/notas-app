//! Dates in moment.js format, daily note paths and safe file names.

use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};

use crate::model::{Lang, VaultLayout};

const EN_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const EN_MONTHS_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const EN_DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const EN_DAYS_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const EN_DAYS_MIN: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

// Same strings as moment's "es" locale.
const ES_MONTHS: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];
const ES_MONTHS_SHORT: [&str; 12] = [
    "ene.", "feb.", "mar.", "abr.", "may.", "jun.", "jul.", "ago.", "sep.", "oct.", "nov.", "dic.",
];
const ES_DAYS: [&str; 7] = [
    "domingo",
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
];
const ES_DAYS_SHORT: [&str; 7] = ["dom.", "lun.", "mar.", "mié.", "jue.", "vie.", "sáb."];
const ES_DAYS_MIN: [&str; 7] = ["do", "lu", "ma", "mi", "ju", "vi", "sá"];

/// Supported tokens, longest first so that the greedy scan picks the right one.
const TOKENS: &[&str] = &[
    "YYYY", "GGGG", "gggg", "MMMM", "DDDD", "dddd", "DDDo", "MMM", "DDD", "ddd", "YY", "GG", "gg",
    "MM", "Mo", "DD", "Do", "dd", "do", "HH", "hh", "kk", "mm", "ss", "WW", "Wo", "ww", "wo", "Qo",
    "M", "D", "d", "e", "E", "H", "h", "k", "m", "s", "A", "a", "W", "w", "Q", "X", "x",
];

enum Piece<'a> {
    Lit(&'a str),
    Tok(&'static str),
}

/// Splits a moment format into literals and tokens (`[...]` and `\x` escapes are literals).
fn tokenize(fmt: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < fmt.len() {
        let rest = &fmt[i..];
        let c = rest.chars().next().unwrap_or_default();
        if c == '[' {
            if let Some(end) = rest.find(']') {
                out.push(Piece::Lit(&rest[1..end]));
                i += end + 1;
                continue;
            }
        }
        if c == '\\' && rest.len() > 1 {
            let n = rest[1..].chars().next().map_or(0, char::len_utf8);
            out.push(Piece::Lit(&rest[1..1 + n]));
            i += 1 + n;
            continue;
        }
        if let Some(t) = TOKENS.iter().find(|t| rest.starts_with(**t)) {
            out.push(Piece::Tok(t));
            i += t.len();
            continue;
        }
        out.push(Piece::Lit(&rest[..c.len_utf8()]));
        i += c.len_utf8();
    }
    out
}

fn ordinal(n: u32, lang: Lang) -> String {
    match lang {
        Lang::Es => format!("{n}º"),
        Lang::En => {
            let suffix = match (n % 10, n % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{n}{suffix}")
        }
    }
}

/// Week number and week-year following moment's algorithm for a locale week
/// (`dow` = first day of week, 0 = Sunday; `doy` = `7 + dow - janX`).
fn week_of_year(date: NaiveDate, dow: i32, doy: i32) -> (u32, i32) {
    fn offset(year: i32, dow: i32, doy: i32) -> i32 {
        let fwd = 7 + dow - doy;
        let first = NaiveDate::from_ymd_opt(year, 1, fwd as u32)
            .map_or(0, |d| d.weekday().num_days_from_sunday() as i32);
        let fwdlw = (7 + first - dow) % 7;
        -fwdlw + fwd - 1
    }
    fn weeks_in(year: i32, dow: i32, doy: i32) -> i32 {
        let days = if NaiveDate::from_ymd_opt(year, 2, 29).is_some() {
            366
        } else {
            365
        };
        (days - offset(year, dow, doy) + offset(year + 1, dow, doy)) / 7
    }
    let year = date.year();
    let week = (date.ordinal() as i32 - offset(year, dow, doy) - 1).div_euclid(7) + 1;
    if week < 1 {
        (weeks_in(year - 1, dow, doy) as u32, year - 1)
    } else if week > weeks_in(year, dow, doy) {
        ((week - weeks_in(year, dow, doy)) as u32, year + 1)
    } else {
        (week as u32, year)
    }
}

/// Formats a date with a moment.js format string using English names (moment's default locale).
///
/// Supported tokens: `YYYY YY M MM Mo MMM MMMM D DD Do DDD DDDD d do dd ddd dddd e E
/// H HH h hh k kk m mm s ss A a Q Qo w ww wo W WW Wo gg gggg GG GGGG X x`;
/// `[literal]` and `\x` escapes. Anything else is copied as is.
pub fn format_moment(fmt: &str, dt: NaiveDateTime) -> String {
    format_moment_lang(fmt, dt, Lang::En)
}

/// Like [`format_moment`] with month/day names, ordinals and week rules of `lang`
/// (same strings as moment's `es` / `en` locales).
pub fn format_moment_lang(fmt: &str, dt: NaiveDateTime, lang: Lang) -> String {
    let (months, months_short, days, days_short, days_min) = match lang {
        Lang::Es => (
            ES_MONTHS,
            ES_MONTHS_SHORT,
            ES_DAYS,
            ES_DAYS_SHORT,
            ES_DAYS_MIN,
        ),
        Lang::En => (
            EN_MONTHS,
            EN_MONTHS_SHORT,
            EN_DAYS,
            EN_DAYS_SHORT,
            EN_DAYS_MIN,
        ),
    };
    // moment "es" drops the dot of short months inside "-MMM-" formats.
    let es_no_dot = lang == Lang::Es && fmt.contains("-MMM-");
    let (dow, doy) = match lang {
        Lang::Es => (1, 4),
        Lang::En => (0, 6),
    };
    let date = dt.date();
    let wd = date.weekday().num_days_from_sunday();
    let m0 = date.month0() as usize;
    let h12 = match dt.hour() % 12 {
        0 => 12,
        h => h,
    };
    let mut out = String::with_capacity(fmt.len() + 8);
    for piece in tokenize(fmt) {
        let tok = match piece {
            Piece::Lit(s) => {
                out.push_str(s);
                continue;
            }
            Piece::Tok(t) => t,
        };
        let s = match tok {
            "YYYY" => format!("{:04}", date.year()),
            "YY" => format!("{:02}", date.year().rem_euclid(100)),
            "M" => date.month().to_string(),
            "MM" => format!("{:02}", date.month()),
            "Mo" => ordinal(date.month(), lang),
            "MMM" if es_no_dot => months_short[m0].trim_end_matches('.').to_string(),
            "MMM" => months_short[m0].to_string(),
            "MMMM" => months[m0].to_string(),
            "D" => date.day().to_string(),
            "DD" => format!("{:02}", date.day()),
            "Do" => ordinal(date.day(), lang),
            "DDD" => date.ordinal().to_string(),
            "DDDD" => format!("{:03}", date.ordinal()),
            "DDDo" => ordinal(date.ordinal(), lang),
            "d" => wd.to_string(),
            "do" => ordinal(wd, lang),
            "dd" => days_min[wd as usize].to_string(),
            "ddd" => days_short[wd as usize].to_string(),
            "dddd" => days[wd as usize].to_string(),
            "e" => ((wd as i32 - dow).rem_euclid(7)).to_string(),
            "E" => date.weekday().number_from_monday().to_string(),
            "H" => dt.hour().to_string(),
            "HH" => format!("{:02}", dt.hour()),
            "h" => h12.to_string(),
            "hh" => format!("{h12:02}"),
            "k" => (if dt.hour() == 0 { 24 } else { dt.hour() }).to_string(),
            "kk" => format!("{:02}", if dt.hour() == 0 { 24 } else { dt.hour() }),
            "m" => dt.minute().to_string(),
            "mm" => format!("{:02}", dt.minute()),
            "s" => dt.second().to_string(),
            "ss" => format!("{:02}", dt.second()),
            "A" => (if dt.hour() < 12 { "AM" } else { "PM" }).to_string(),
            "a" => (if dt.hour() < 12 { "am" } else { "pm" }).to_string(),
            "Q" => (m0 / 3 + 1).to_string(),
            "Qo" => ordinal(m0 as u32 / 3 + 1, lang),
            "w" => week_of_year(date, dow, doy).0.to_string(),
            "ww" => format!("{:02}", week_of_year(date, dow, doy).0),
            "wo" => ordinal(week_of_year(date, dow, doy).0, lang),
            "gg" => format!("{:02}", week_of_year(date, dow, doy).1.rem_euclid(100)),
            "gggg" => format!("{:04}", week_of_year(date, dow, doy).1),
            "W" => date.iso_week().week().to_string(),
            "WW" => format!("{:02}", date.iso_week().week()),
            "Wo" => ordinal(date.iso_week().week(), lang),
            "GG" => format!("{:02}", date.iso_week().year().rem_euclid(100)),
            "GGGG" => format!("{:04}", date.iso_week().year()),
            "X" => dt.and_utc().timestamp().to_string(),
            "x" => dt.and_utc().timestamp_millis().to_string(),
            other => other.to_string(),
        };
        out.push_str(&s);
    }
    out
}

/// Whether `s` could have been produced by the moment format `fmt` (any language).
///
/// Used to recognise daily notes by name. Numbers are matched by width, names by letters.
pub fn moment_matches(fmt: &str, s: &str) -> bool {
    enum P<'a> {
        Lit(&'a str),
        Num(usize, usize),
        Word,
        Ord,
    }
    let pieces: Vec<P> = tokenize(fmt)
        .into_iter()
        .map(|p| match p {
            Piece::Lit(l) => P::Lit(l),
            Piece::Tok(t) => match t {
                "YYYY" | "GGGG" | "gggg" => P::Num(4, 4),
                "YY" | "GG" | "gg" | "MM" | "DD" | "HH" | "hh" | "kk" | "mm" | "ss" | "WW"
                | "ww" => P::Num(2, 2),
                "DDDD" => P::Num(3, 3),
                "DDD" => P::Num(1, 3),
                "d" | "e" | "E" | "Q" => P::Num(1, 1),
                "X" | "x" => P::Num(1, 13),
                "Mo" | "Do" | "DDDo" | "do" | "wo" | "Wo" | "Qo" => P::Ord,
                "MMM" | "MMMM" | "dd" | "ddd" | "dddd" | "A" | "a" => P::Word,
                _ => P::Num(1, 2),
            },
        })
        .collect();

    fn go(p: &[P], s: &str) -> bool {
        let Some((first, rest)) = p.split_first() else {
            return s.is_empty();
        };
        match first {
            P::Lit(l) => s.strip_prefix(l).is_some_and(|r| go(rest, r)),
            P::Num(min, max) => {
                let digits = s.bytes().take_while(u8::is_ascii_digit).count().min(*max);
                (*min..=digits).rev().any(|n| go(rest, &s[n..]))
            }
            P::Word | P::Ord => {
                let ord = matches!(first, P::Ord);
                let lead = if ord {
                    s.bytes().take_while(u8::is_ascii_digit).count()
                } else {
                    0
                };
                if ord && lead == 0 {
                    return false;
                }
                let mut ends = Vec::new();
                for (i, c) in s[lead..].char_indices() {
                    if c.is_alphabetic() || c == 'º' {
                        ends.push(lead + i + c.len_utf8());
                    } else if c == '.' && i > 0 {
                        ends.push(lead + i + 1);
                        break;
                    } else {
                        break;
                    }
                }
                if ord {
                    ends.insert(0, lead);
                }
                ends.iter().rev().any(|&e| go(rest, &s[e..]))
            }
        }
    }
    go(&pieces, s)
}

/// Normalizes a vault-relative path: `/` separators, no leading `/`, no `.`/`..`/empty segments.
pub fn normalize_rel(path: &str) -> String {
    path.replace('\\', "/")
        .split('/')
        .map(str::trim)
        .filter(|seg| !seg.is_empty() && *seg != "." && *seg != "..")
        .collect::<Vec<_>>()
        .join("/")
}

/// Joins a vault folder and a file name (`""` folder = root).
pub fn join_rel(folder: &str, name: &str) -> String {
    let folder = normalize_rel(folder);
    if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}

/// Folder of a vault path (`""` at the root).
pub fn parent_rel(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(p, _)| p)
}

/// A folder path typed by the user, safe to create in the vault on any system; `None` when
/// empty, hidden (`.git`) or leading out of the vault.
pub fn clean_folder(typed: &str) -> Option<String> {
    let mut out = Vec::new();
    for seg in typed.split(['/', '\\']).map(str::trim) {
        if seg.is_empty() {
            continue;
        }
        let name = sanitize_filename(seg);
        if seg.starts_with('.') || name.is_empty() {
            return None;
        }
        out.push(name);
    }
    (!out.is_empty()).then(|| out.join("/"))
}

/// Adds `.md` if the path has no Markdown extension.
pub fn with_md(path: &str) -> String {
    if path.to_ascii_lowercase().ends_with(".md") {
        path.to_string()
    } else {
        format!("{path}.md")
    }
}

/// Path of the daily note for `date`, with English names (moment's default locale).
pub fn daily_note_path(layout: &VaultLayout, date: NaiveDate) -> String {
    daily_note_path_lang(layout, date, Lang::En)
}

/// Path of the daily note for `date`, with month/day names in `lang`.
pub fn daily_note_path_lang(layout: &VaultLayout, date: NaiveDate, lang: Lang) -> String {
    let fmt = if layout.daily_format.trim().is_empty() {
        "YYYY-MM-DD"
    } else {
        &layout.daily_format
    };
    let name = format_moment_lang(fmt, date.and_time(chrono::NaiveTime::MIN), lang);
    with_md(&join_rel(&layout.daily_folder, &normalize_rel(&name)))
}

/// Turns arbitrary text into a safe file name (without extension) for Windows, macOS and
/// Obsidian links: removes `\ / : * ? " < > | # ^ [ ]` and control characters, collapses
/// whitespace, trims dots/spaces, caps at 120 characters and avoids Windows reserved names.
/// May return `""`.
pub fn sanitize_filename(s: &str) -> String {
    let replaced: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|#^[]".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut name: String = collapsed
        .trim_matches(|c: char| c == '.' || c == ' ')
        .to_string();
    if name.chars().count() > 120 {
        name = name
            .chars()
            .take(120)
            .collect::<String>()
            .trim_end_matches([' ', '.'])
            .to_string();
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        name.push('_');
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(y: i32, m: u32, d: u32, h: u32, mi: u32, s: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, mi, s)
            .unwrap()
    }

    #[test]
    fn basic_tokens() {
        let t = dt(2026, 3, 5, 9, 7, 3);
        assert_eq!(format_moment("YYYY-MM-DD", t), "2026-03-05");
        assert_eq!(format_moment("YY/M/D H:m:s", t), "26/3/5 9:7:3");
        assert_eq!(format_moment("HH:mm:ss", t), "09:07:03");
        assert_eq!(
            format_moment("dddd, MMMM Do YYYY", t),
            "Thursday, March 5th 2026"
        );
        assert_eq!(format_moment("ddd MMM", t), "Thu Mar");
        assert_eq!(format_moment("h:mm A", dt(2026, 1, 1, 0, 5, 0)), "12:05 AM");
        assert_eq!(format_moment("h a", dt(2026, 1, 1, 15, 0, 0)), "3 pm");
        assert_eq!(format_moment("DDDD Q", t), "064 1");
    }

    #[test]
    fn spanish_names() {
        let t = dt(2026, 12, 17, 10, 30, 0);
        assert_eq!(
            format_moment_lang("dddd D [de] MMMM", t, Lang::Es),
            "jueves 17 de diciembre"
        );
        assert_eq!(format_moment_lang("ddd D MMM", t, Lang::Es), "jue. 17 dic.");
        assert_eq!(
            format_moment_lang("DD-MMM-YYYY", t, Lang::Es),
            "17-dic-2026"
        );
        assert_eq!(format_moment_lang("Do", t, Lang::Es), "17º");
        assert_eq!(
            format_moment_lang("dddd", dt(2026, 12, 19, 0, 0, 0), Lang::Es),
            "sábado"
        );
    }

    #[test]
    fn literals_and_escapes() {
        let t = dt(2026, 12, 17, 10, 30, 0);
        assert_eq!(format_moment("[Day] D [of] MMMM", t), "Day 17 of December");
        assert_eq!(format_moment("YYYY-[W]WW", t), "2026-W51");
        assert_eq!(format_moment("\\YYYY", t), "Y26Y");
        assert_eq!(format_moment("[unclosed", t), "[unclo044");
        assert_eq!(format_moment("YYYY/MM/YYYY-MM-DD", t), "2026/12/2026-12-17");
        assert_eq!(format_moment("ññ YYYY", t), "ññ 2026");
    }

    #[test]
    fn ordinals_en() {
        let o = |d| format_moment("Do", dt(2026, 1, d, 0, 0, 0));
        assert_eq!(
            [
                o(1),
                o(2),
                o(3),
                o(4),
                o(11),
                o(12),
                o(13),
                o(21),
                o(22),
                o(23)
            ]
            .join(" "),
            "1st 2nd 3rd 4th 11th 12th 13th 21st 22nd 23rd"
        );
    }

    #[test]
    fn weeks() {
        // 2027-01-01 is a Friday: ISO week 53 of 2026.
        let t = dt(2027, 1, 1, 0, 0, 0);
        assert_eq!(format_moment("GGGG-[W]WW", t), "2026-W53");
        // en locale week: weeks start on Sunday, Jan 1 is always in week 1.
        assert_eq!(format_moment("gggg-ww", t), "2027-01");
        // es locale week follows ISO rules.
        assert_eq!(format_moment_lang("gggg-ww", t, Lang::Es), "2026-53");
        assert_eq!(format_moment("w", dt(2026, 12, 27, 0, 0, 0)), "1");
        assert_eq!(format_moment("E e", dt(2026, 12, 20, 0, 0, 0)), "7 0");
        assert_eq!(
            format_moment_lang("e", dt(2026, 12, 20, 0, 0, 0), Lang::Es),
            "6"
        );
    }

    #[test]
    fn daily_paths() {
        let mut l = VaultLayout::default();
        let d = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        assert_eq!(daily_note_path(&l, d), "2026-12-17.md");
        l.daily_folder = "/Diario/".into();
        l.daily_format = "YYYY/MM-MMMM/YYYY-MM-DD dddd".into();
        assert_eq!(
            daily_note_path(&l, d),
            "Diario/2026/12-December/2026-12-17 Thursday.md"
        );
        assert_eq!(
            daily_note_path_lang(&l, d, Lang::Es),
            "Diario/2026/12-diciembre/2026-12-17 jueves.md"
        );
        l.daily_format = "  ".into();
        assert_eq!(daily_note_path(&l, d), "Diario/2026-12-17.md");
    }

    #[test]
    fn matches_formats() {
        assert!(moment_matches("YYYY-MM-DD", "2026-12-17"));
        assert!(!moment_matches("YYYY-MM-DD", "2026-12-1"));
        assert!(!moment_matches("YYYY-MM-DD", "Notas"));
        assert!(moment_matches("D MMMM YYYY", "7 diciembre 2026"));
        assert!(moment_matches("ddd D MMM", "jue. 17 dic."));
        assert!(moment_matches("dddd, MMMM Do", "Thursday, December 17th"));
        assert!(moment_matches("YYYY/MM/YYYY-MM-DD", "2026/12/2026-12-17"));
        assert!(moment_matches("[Diario] YYYY-MM-DD", "Diario 2026-12-17"));
        assert!(!moment_matches("[Diario] YYYY-MM-DD", "Journal 2026-12-17"));
    }

    #[test]
    fn sanitize() {
        assert_eq!(sanitize_filename("  Hola: ¿qué tal?  "), "Hola ¿qué tal");
        assert_eq!(sanitize_filename("a/b\\c|d#e^f[g]h"), "a b c d e f g h");
        assert_eq!(sanitize_filename("...hidden..."), "hidden");
        assert_eq!(sanitize_filename("con"), "con_");
        assert_eq!(sanitize_filename("COM1.txt"), "COM1.txt_");
        assert_eq!(sanitize_filename("tab\tand\nnewline"), "tab and newline");
        assert_eq!(sanitize_filename("???"), "");
        let long = "á".repeat(200);
        assert_eq!(sanitize_filename(&long).chars().count(), 120);
    }

    #[test]
    fn rel_paths() {
        assert_eq!(normalize_rel("/a\\b/../c/./d.md/"), "a/b/c/d.md");
        assert_eq!(join_rel("", "x.md"), "x.md");
        assert_eq!(join_rel("Notas/", "x.md"), "Notas/x.md");
        assert_eq!(with_md("a/b"), "a/b.md");
        assert_eq!(with_md("a/b.MD"), "a/b.MD");
    }
}
