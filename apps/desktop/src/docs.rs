//! Documents attached to notes (PDF, Word, spreadsheets...): their kinds, the document open
//! beside the note, and spreadsheets read as rows for the viewer.
//!
//! The viewer itself is `editor/src/docview` (PDF.js and docx-preview, which work in every
//! system webview), built into `assets/docview` and served from the binary only when a
//! document is opened.

use std::io::{Read, Seek};
use std::path::Path;

use calamine::{Data, Reader};
use serde_json::{json, Value};

include!(concat!(env!("OUT_DIR"), "/docview_files.rs"));

/// A file of the viewer (`docview.js`, `cmaps/…`).
pub fn viewer_file(name: &str) -> Option<&'static [u8]> {
    DOCVIEW_FILES
        .binary_search_by(|(n, _)| (*n).cmp(name))
        .ok()
        .map(|i| DOCVIEW_FILES[i].1)
}

/// Every type offered by the document picker and shown as a card.
pub const DOC_EXTS: &[&str] = &[
    "pdf", "docx", "xlsx", "xlsm", "xlsb", "xls", "ods", "csv", "tsv", "pptx", "doc", "ppt", "odt",
    "odp", "rtf", "epub",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    Pdf,
    Word,
    Sheet,
    /// Known document that opens in its own program.
    Other,
}

impl DocKind {
    /// Kind of the document a link points to (`informe.pdf#page=5|texto`).
    pub fn of(link: &str) -> Option<DocKind> {
        DocKind::of_file(link.split(['|', '#']).next().unwrap_or_default().trim())
    }

    /// Kind of a file by its name; `None` when it is not a document (an image, a program...).
    pub fn of_file(name: &str) -> Option<DocKind> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "pdf" => Some(DocKind::Pdf),
            "docx" => Some(DocKind::Word),
            "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" | "csv" | "tsv" => Some(DocKind::Sheet),
            e if DOC_EXTS.contains(&e) => Some(DocKind::Other),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            DocKind::Pdf => "pdf",
            DocKind::Word => "word",
            DocKind::Sheet => "sheet",
            DocKind::Other => "other",
        }
    }
}

/// The document open beside the note.
#[derive(Debug, Clone, PartialEq)]
pub struct DocView {
    pub rel: String,
    pub name: String,
    pub kind: DocKind,
    /// Page asked for; 0 goes on from where it was left.
    pub page: u32,
    /// Notes that link to it (`None` while they are looked up).
    pub used: Option<Vec<String>>,
    /// Changes on every open, so that the same document can jump to another page.
    pub seq: u64,
}

/// `#page=5` in a link; 0 when it names no page.
pub fn page_of(target: &str) -> u32 {
    target
        .split_once('#')
        .and_then(|(_, f)| f.split(['&', '|']).find_map(|p| p.strip_prefix("page=")))
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or(0)
}

/// Text taken from a document as a Markdown quote followed by its source.
pub fn quote(text: &str, link: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return link.to_string();
    }
    let body: String = lines.join("\n> ").chars().take(20_000).collect();
    format!("> {body}\n> — {link}\n")
}

pub const MAX_ROWS: usize = 5_000;
pub const MAX_COLS: usize = 200;
const MAX_CELLS: usize = 200_000;
const MAX_CELL_CHARS: usize = 1_000;
/// The old formats are read whole into memory, so they have a lower limit.
const MAX_SHEET_BYTES: u64 = 32 * 1024 * 1024;
const MAX_OLD_SHEET_BYTES: u64 = 8 * 1024 * 1024;

/// Rows being collected, inside the limits.
#[derive(Default)]
struct Grid {
    rows: Vec<Vec<Value>>,
    cells: usize,
    cut: bool,
}

impl Grid {
    /// `false` when no further row fits.
    fn put(&mut self, row: usize, col: usize, v: Value) -> bool {
        if v.is_null() {
            return true;
        }
        if row >= MAX_ROWS || self.cells >= MAX_CELLS {
            self.cut = true;
            return false;
        }
        if col >= MAX_COLS {
            self.cut = true;
            return true;
        }
        if self.rows.len() <= row {
            self.rows.resize(row + 1, Vec::new());
        }
        let r = &mut self.rows[row];
        if r.len() <= col {
            r.resize(col + 1, Value::Null);
        }
        r[col] = v;
        self.cells += 1;
        true
    }
}

fn text(s: &str) -> Value {
    if s.is_empty() {
        return Value::Null;
    }
    match s.char_indices().nth(MAX_CELL_CHARS) {
        Some((i, _)) => Value::from(format!("{}…", &s[..i])),
        None => Value::from(s),
    }
}

fn cell(d: &Data) -> Value {
    match d {
        Data::Empty => Value::Null,
        Data::Int(n) => json!(n),
        Data::Float(n) => json!(n),
        Data::Bool(b) => json!(b),
        Data::DateTime(t) if t.is_datetime() => {
            let (y, mo, d, h, mi, s, _) = t.to_ymd_hms_milli();
            let time = match (h, mi, s) {
                (0, 0, 0) => String::new(),
                (h, mi, 0) => format!("{h:02}:{mi:02}"),
                (h, mi, s) => format!("{h:02}:{mi:02}:{s:02}"),
            };
            // A value below 1 is a time of day without a date.
            if t.as_f64() < 1.0 && !time.is_empty() {
                return Value::from(time);
            }
            Value::from(format!("{y:04}-{mo:02}-{d:02} {time}").trim_end())
        }
        Data::DateTime(t) => {
            let secs = (t.as_f64() * 86_400.0).round() as i64;
            Value::from(format!(
                "{}:{:02}:{:02}",
                secs / 3600,
                (secs % 3600).abs() / 60,
                (secs % 60).abs()
            ))
        }
        other => text(&other.to_string()),
    }
}

/// One sheet as JSON: `{sheets, index, rows, cut}`. `Err` is a message for the log.
pub fn read_sheet(path: &Path, index: usize) -> Result<Value, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    let old = matches!(ext.as_str(), "xls" | "ods");
    if size
        > if old {
            MAX_OLD_SHEET_BYTES
        } else {
            MAX_SHEET_BYTES
        }
    {
        return Err("too large".into());
    }
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut grid = Grid::default();
    let sheets = match ext.as_str() {
        "csv" | "tsv" => {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            read_csv(&decode_text(&bytes), &mut grid);
            Vec::new()
        }
        // Read cell by cell: a sheet that declares millions of empty cells costs nothing.
        "xlsx" | "xlsm" => {
            let mut book: calamine::Xlsx<_> = open(file)?;
            let names = visible(&book);
            if let Some(name) = names.get(index) {
                let mut cells = book.worksheet_cells_reader(name).map_err(err)?;
                while let Some(c) = cells.next_cell().map_err(err)? {
                    let (r, col) = c.get_position();
                    let v = cell(&Data::from(c.get_value().clone()));
                    if !grid.put(r as usize, col as usize, v) {
                        break;
                    }
                }
            }
            names
        }
        "xlsb" => {
            let mut book: calamine::Xlsb<_> = open(file)?;
            let names = visible(&book);
            if let Some(name) = names.get(index) {
                let mut cells = book.worksheet_cells_reader(name).map_err(err)?;
                while let Some(c) = cells.next_cell().map_err(err)? {
                    let (r, col) = c.get_position();
                    let v = cell(&Data::from(c.get_value().clone()));
                    if !grid.put(r as usize, col as usize, v) {
                        break;
                    }
                }
            }
            names
        }
        "xls" => whole::<calamine::Xls<_>, _>(file, index, &mut grid)?,
        "ods" => whole::<calamine::Ods<_>, _>(file, index, &mut grid)?,
        _ => return Err("not a spreadsheet".into()),
    };
    Ok(json!({"sheets": sheets, "index": index, "rows": grid.rows, "cut": grid.cut}))
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn open<B: Reader<std::io::BufReader<std::fs::File>>>(file: std::fs::File) -> Result<B, String>
where
    B::Error: std::fmt::Display,
{
    B::new(std::io::BufReader::new(file)).map_err(err)
}

/// Names of the sheets with cells that the author did not hide.
fn visible<RS: Read + Seek, B: Reader<RS>>(book: &B) -> Vec<String> {
    book.sheets_metadata()
        .iter()
        .filter(|s| {
            s.visible == calamine::SheetVisible::Visible && s.typ == calamine::SheetType::WorkSheet
        })
        .map(|s| s.name.clone())
        .collect()
}

fn whole<B, E>(file: std::fs::File, index: usize, grid: &mut Grid) -> Result<Vec<String>, String>
where
    B: Reader<std::io::BufReader<std::fs::File>, Error = E>,
    E: std::fmt::Display + std::fmt::Debug,
{
    let mut book: B = open(file)?;
    let names = visible(&book);
    if let Some(name) = names.get(index) {
        let range = book.worksheet_range(name).map_err(err)?;
        let (r0, c0) = range.start().unwrap_or((0, 0));
        for (r, c, v) in range.used_cells() {
            if !grid.put(r0 as usize + r, c0 as usize + c, cell(v)) {
                break;
            }
        }
    }
    Ok(names)
}

/// UTF-8, UTF-16 with a mark, or else Windows-1252/Latin-1 (what Excel writes).
fn decode_text(b: &[u8]) -> String {
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| f(*c)).collect();
        String::from_utf16_lossy(&units)
    };
    match b {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(b) {
            Ok(s) => s.to_string(),
            Err(_) => b.iter().map(|&c| c as char).collect(),
        },
    }
}

/// CSV with quotes; the separator (`,` `;` or tab) is the most used in the first line.
fn read_csv(s: &str, grid: &mut Grid) {
    let first = s.lines().next().unwrap_or_default();
    let sep = [',', ';', '\t']
        .into_iter()
        .max_by_key(|c| (first.matches(*c).count(), *c == ','))
        .unwrap_or(',');
    let (mut row, mut col) = (0, 0);
    let mut field = String::new();
    let mut quoted = false;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            '\r' if !quoted => {}
            c if !quoted && (c == sep || c == '\n') => {
                if !grid.put(row, col, text(&field)) {
                    return;
                }
                field.clear();
                if c == '\n' {
                    row += 1;
                    col = 0;
                } else {
                    col += 1;
                }
            }
            c => field.push(c),
        }
    }
    grid.put(row, col, text(&field));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_pages() {
        assert_eq!(DocKind::of("Guía.PDF#page=3|x"), Some(DocKind::Pdf));
        assert_eq!(DocKind::of("a.docx"), Some(DocKind::Word));
        assert_eq!(DocKind::of("a.csv"), Some(DocKind::Sheet));
        assert_eq!(DocKind::of("a.pptx"), Some(DocKind::Other));
        assert_eq!(DocKind::of("a.exe"), None);
        assert_eq!(DocKind::of_file("Tema [a] #1.pdf"), Some(DocKind::Pdf));
        assert_eq!(DocKind::of("Nota sin extensión"), None);
        assert_eq!(page_of("a.pdf#page=12|x"), 12);
        assert_eq!(page_of("a.pdf#page=x"), 0);
        assert_eq!(page_of("a.pdf"), 0);
    }

    #[test]
    fn quotes_carry_their_source() {
        assert_eq!(
            quote(" uno \n\ndos", "[[a.pdf]]"),
            "> uno\n> dos\n> — [[a.pdf]]\n"
        );
        assert_eq!(quote("  \n", "[[a.pdf]]"), "[[a.pdf]]");
    }

    #[test]
    fn viewer_files_are_embedded_and_sorted() {
        assert!(DOCVIEW_FILES.windows(2).all(|w| w[0].0 < w[1].0));
        for f in [
            "docview.js",
            "pdf.js",
            "pdf.worker.js",
            "word.js",
            "docview.css",
        ] {
            assert!(viewer_file(f).is_some_and(|b| !b.is_empty()), "{f}");
        }
        assert!(viewer_file("../Cargo.toml").is_none());
    }

    #[test]
    fn csv_quotes_separator_and_encoding() {
        let mut g = Grid::default();
        read_csv("a;\"b;\"\"c\"\"\"\r\n;2\n", &mut g);
        assert_eq!(g.rows[0], [json!("a"), json!("b;\"c\"")]);
        assert_eq!(g.rows[1], [Value::Null, json!("2")]);
        assert_eq!(decode_text(b"a\xF1o"), "año");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'h', 0, b'i', 0]), "hi");
    }

    #[test]
    fn rows_stop_at_the_limits() {
        let mut g = Grid::default();
        assert!(g.put(0, 1_000_000, json!(1)));
        assert!(!g.put(1_048_575, 0, json!(1)));
        assert!(g.cut && g.rows.is_empty());
    }

    #[test]
    fn a_damaged_book_is_an_error() {
        let dir = std::env::temp_dir().join(format!("notas-docs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for ext in ["xlsx", "xlsb", "xls", "ods"] {
            let p = dir.join(format!("roto.{ext}"));
            std::fs::write(&p, b"PK\x03\x04 nada").unwrap();
            assert!(read_sheet(&p, 0).is_err(), "{ext}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
