//! Loading benchmark tables (CSV, TSV, JSON, JSONL) with only the standard library.
//!
//! Mirrors Python v0.1.0 `data.py`: UTF-8-sig decoding, `csv.Sniffer` delimiter detection
//! over `, ; \\t |`, `csv.reader` (default dialect) record semantics over `str.splitlines()`
//! lines, JSON array / wrapped-object / JSONL records, column auto-detection.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::json::{self, py_float_repr, JsonValue};
use crate::pyutil::{
    casefold, path_stem as _path_stem, py_is_space, py_os_error, py_splitlines, py_strip,
};

/// Raised for unreadable or malformed inputs (reported with exit code 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataError(pub String);

impl std::fmt::Display for DataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DataError {}

/// A rectangular table with string cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub path: String,
    pub fmt: String,
    pub columns: Vec<String>,
    /// One row per input record, aligned with `columns`.
    pub rows: Vec<Vec<String>>,
    pub warnings: Vec<String>,
}

impl Table {
    pub fn col_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == name)
    }

    pub fn row_value(&self, row_index: usize, col_index: Option<usize>) -> String {
        match col_index {
            Some(idx) => self.rows[row_index].get(idx).cloned().unwrap_or_default(),
            None => String::new(),
        }
    }

    pub fn stem(&self) -> String {
        _path_stem(&self.path)
    }
}

pub const ID_CANDIDATES: [&str; 10] = [
    "target_id",
    "targetid",
    "target",
    "pdb_id",
    "pdbid",
    "complex_id",
    "structure_id",
    "entry_id",
    "id",
    "name",
];

pub const SCORE_CANDIDATES: [&str; 7] = [
    "dockq",
    "dockq_score",
    "dockq_native",
    "dock_q",
    "score",
    "quality",
    "value",
];

/// Python `_to_cell(value)`: render a JSON scalar as a table cell string.
pub fn to_cell(value: &JsonValue) -> String {
    match value {
        JsonValue::Null => String::new(),
        JsonValue::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        JsonValue::Int(v) => v.to_string(),
        JsonValue::BigInt(digits) => digits.clone(),
        JsonValue::Float(v) => py_float_repr(*v),
        JsonValue::Str(s) => s.clone(),
        other => json::dump_compact(other),
    }
}

/// Path suffix as Python `Path(path).suffix` (includes the dot; `""` when none).
fn path_suffix(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    let name = match trimmed.rfind('/') {
        Some(pos) => &trimmed[pos + 1..],
        None => trimmed,
    };
    let chars: Vec<char> = name.chars().collect();
    if let Some(pos) = name.rfind('.') {
        let i = name[..pos].chars().count();
        if i > 0 && i < chars.len() - 1 {
            return name[pos..].to_string();
        }
    }
    String::new()
}

fn detect_format(path: &str) -> Result<&'static str, DataError> {
    let suffix = path_suffix(path).to_lowercase();
    match suffix.as_str() {
        ".tsv" | ".tab" => Ok("tsv"),
        ".jsonl" | ".ndjson" => Ok("jsonl"),
        ".json" => Ok("json"),
        ".csv" | ".txt" => Ok("csv"),
        _ => Err(DataError(format!(
            "unsupported file extension '{}' for {}; expected .csv, .tsv, .json or .jsonl",
            path_suffix(path),
            path
        ))),
    }
}

/// Decode UTF-8 (stripping a leading UTF-8 BOM) with Python's error wording on failure.
fn decode_utf8_sig(bytes: &[u8], path: &str) -> Result<String, DataError> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok(text.to_string()),
        Err(err) => {
            let pos = err.valid_up_to();
            let bad = bytes.get(pos).copied().unwrap_or(0);
            let reason = if err.error_len().is_none() {
                "unexpected end of data"
            } else if bad < 0x80 || (0xc2..=0xf4).contains(&bad) {
                "invalid continuation byte"
            } else {
                "invalid start byte"
            };
            Err(DataError(format!(
                "{}: not valid UTF-8 text ('utf-8' codec can't decode byte 0x{:02x} in position {}: {})",
                path, bad, pos, reason
            )))
        }
    }
}

fn read_text_file(path: &str) -> Result<String, DataError> {
    let bytes = fs::read(path)
        .map_err(|err| DataError(format!("cannot read {}: {}", path, py_os_error(&err, path))))?;
    decode_utf8_sig(&bytes, path)
}

/// `(columns, rows, warnings)` returned by the table loaders.
type LoadedTable = (Vec<String>, Vec<Vec<String>>, Vec<String>);

// --------------------------------------------------------------------------- CSV reader

#[derive(Clone, Copy, PartialEq, Eq)]
enum CsvState {
    StartRecord,
    StartField,
    InField,
    InQuoted,
    QuoteInQuoted,
}

/// Python `csv.reader(lines, delimiter=...)` with the default dialect, where `lines` is the
/// output of `str.splitlines()` (so a quoted field continues across elements without a
/// separator, exactly like CPython's reader fed a list of strings).
fn parse_csv_records(lines: &[String], delimiter: char) -> Vec<Vec<String>> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut state = CsvState::StartRecord;

    for line in lines {
        if state == CsvState::StartRecord && line.is_empty() {
            records.push(Vec::new());
            continue;
        }
        for c in line.chars() {
            match state {
                CsvState::StartRecord => {
                    if c == '"' {
                        state = CsvState::InQuoted;
                    } else if c == delimiter {
                        fields.push(String::new());
                        state = CsvState::StartField;
                    } else {
                        field.push(c);
                        state = CsvState::InField;
                    }
                }
                CsvState::StartField => {
                    if c == '"' {
                        state = CsvState::InQuoted;
                    } else if c == delimiter {
                        fields.push(std::mem::take(&mut field));
                    } else {
                        field.push(c);
                        state = CsvState::InField;
                    }
                }
                CsvState::InField => {
                    if c == delimiter {
                        fields.push(std::mem::take(&mut field));
                        state = CsvState::StartField;
                    } else {
                        field.push(c);
                    }
                }
                CsvState::InQuoted => {
                    if c == '"' {
                        state = CsvState::QuoteInQuoted;
                    } else {
                        field.push(c);
                    }
                }
                CsvState::QuoteInQuoted => {
                    if c == '"' {
                        field.push('"');
                        state = CsvState::InQuoted;
                    } else if c == delimiter {
                        fields.push(std::mem::take(&mut field));
                        state = CsvState::StartField;
                    } else {
                        // non-strict mode: characters after the closing quote are appended
                        field.push(c);
                        state = CsvState::InField;
                    }
                }
            }
        }
        // End of element: continue when inside a quoted field, else finish the record.
        if state == CsvState::InQuoted {
            continue;
        }
        if state != CsvState::StartRecord {
            fields.push(std::mem::take(&mut field));
        }
        records.push(std::mem::take(&mut fields));
        state = CsvState::StartRecord;
    }
    if state != CsvState::StartRecord {
        fields.push(field);
        records.push(fields);
    }
    records
}

// --------------------------------------------------------------------------- csv.Sniffer port

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_delimish(c: char) -> bool {
    !is_word_char(c) && c != '\n' && c != '"' && c != '\''
}

/// Try to match a quoted span starting at `start` (the opening quote), returning the index
/// of the closing quote (handling doubled quotes), or `None`.
fn scan_quoted_body(chars: &[char], start: usize, quote: char) -> Option<usize> {
    let mut k = start + 1;
    loop {
        if k >= chars.len() {
            return None;
        }
        if chars[k] == quote {
            if k + 1 < chars.len() && chars[k + 1] == quote {
                k += 2;
                continue;
            }
            return Some(k);
        }
        k += 1;
    }
}

struct QuoteDelimMatch {
    delim: char,
    quote: char,
}

fn find_quote_delimiter_matches(data: &str, delimiters: &str) -> Vec<QuoteDelimMatch> {
    let chars: Vec<char> = data.chars().collect();
    let n = chars.len();
    // Pattern 1: delim space? quote body quote delim
    let mut matches: Vec<QuoteDelimMatch> = Vec::new();
    let mut i = 0usize;
    while i < n {
        let d = chars[i];
        if !is_delimish(d) {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        if j < n && chars[j] == ' ' {
            j += 1;
        }
        if j < n && (chars[j] == '"' || chars[j] == '\'') {
            let q = chars[j];
            if let Some(close) = scan_quoted_body(&chars, j, q) {
                if close + 1 < n && chars[close + 1] == d {
                    // closing delim must equal opening delim (backreference)
                    let _ = delimiters;
                    matches.push(QuoteDelimMatch { delim: d, quote: q });
                    i = close + 2;
                    continue;
                }
            }
        }
        i += 1;
    }
    if !matches.is_empty() {
        return matches;
    }

    // Pattern 2: (^|\n) quote body quote delim space?
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(
            chars
                .iter()
                .enumerate()
                .filter(|(_, c)| **c == '\n')
                .map(|(idx, _)| idx + 1),
        )
        .collect();
    let mut start_idx = 0usize;
    while start_idx < line_starts.len() {
        let p = line_starts[start_idx];
        if p < n && (chars[p] == '"' || chars[p] == '\'') {
            let q = chars[p];
            if let Some(close) = scan_quoted_body(&chars, p, q) {
                if close + 1 < n && is_delimish(chars[close + 1]) {
                    let d = chars[close + 1];
                    let mut end = close + 2;
                    if end < n && chars[end] == ' ' {
                        end += 1;
                    }
                    matches.push(QuoteDelimMatch { delim: d, quote: q });
                    // continue at the next line start after the match
                    while start_idx < line_starts.len() && line_starts[start_idx] < end {
                        start_idx += 1;
                    }
                    continue;
                }
            }
        }
        start_idx += 1;
    }
    if !matches.is_empty() {
        return matches;
    }

    // Pattern 3: delim space? quote body quote ($|\n)
    let mut i = 0usize;
    while i < n {
        let d = chars[i];
        if !is_delimish(d) {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        if j < n && chars[j] == ' ' {
            j += 1;
        }
        if j < n && (chars[j] == '"' || chars[j] == '\'') {
            let q = chars[j];
            if let Some(close) = scan_quoted_body(&chars, j, q) {
                if close + 1 == n || chars[close + 1] == '\n' {
                    let end = if close + 1 < n { close + 2 } else { close + 1 };
                    matches.push(QuoteDelimMatch { delim: d, quote: q });
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }
    if !matches.is_empty() {
        return matches;
    }

    // Pattern 4: (^|\n) quote body quote ($|\n)
    let mut start_idx = 0usize;
    while start_idx < line_starts.len() {
        let p = line_starts[start_idx];
        if p < n && (chars[p] == '"' || chars[p] == '\'') {
            let q = chars[p];
            if let Some(close) = scan_quoted_body(&chars, p, q) {
                if close + 1 == n || chars[close + 1] == '\n' {
                    let end = if close + 1 < n { close + 2 } else { close + 1 };
                    matches.push(QuoteDelimMatch {
                        delim: '\0',
                        quote: q,
                    });
                    while start_idx < line_starts.len() && line_starts[start_idx] < end {
                        start_idx += 1;
                    }
                    continue;
                }
            }
        }
        start_idx += 1;
    }
    matches
}

/// Python `csv.Sniffer._guess_quote_and_delimiter` (only the delimiter matters here).
fn guess_quote_and_delimiter(data: &str, delimiters: &str) -> Option<char> {
    let matches = find_quote_delimiter_matches(data, delimiters);
    if matches.is_empty() {
        return None;
    }
    // Ordered count maps (insertion order = first occurrence, like Python dicts).
    let mut quotes: Vec<(char, usize)> = Vec::new();
    let mut delims: Vec<(char, usize)> = Vec::new();
    for m in &matches {
        if let Some(slot) = quotes.iter_mut().find(|(q, _)| *q == m.quote) {
            slot.1 += 1;
        } else {
            quotes.push((m.quote, 1));
        }
        if m.delim != '\0' && delimiters.contains(m.delim) {
            if let Some(slot) = delims.iter_mut().find(|(d, _)| *d == m.delim) {
                slot.1 += 1;
            } else {
                delims.push((m.delim, 1));
            }
        }
    }
    // max(quotes, key=quotes.get): first maximal entry; if quotes is empty Python raises
    // ValueError — fall back to no delimiter.
    if quotes.is_empty() {
        return None;
    }
    if delims.is_empty() {
        return None; // single column of quoted data -> no delimiter
    }
    let mut best: (char, usize) = delims[0];
    for &(d, count) in &delims[1..] {
        if count > best.1 {
            best = (d, count);
        }
    }
    Some(best.0)
}

/// Python `csv.Sniffer._guess_delimiter`.
fn guess_delimiter(data: &str, delimiters: &str) -> Option<char> {
    let lines: Vec<&str> = data.split('\n').filter(|s| !s.is_empty()).collect();
    if lines.is_empty() {
        return None;
    }
    let preferred = [',', '\t', ';', ' ', ':'];
    let chunk_length = std::cmp::min(10, lines.len());
    let mut iteration = 0usize;
    // charFrequency[ch] = ordered list of (freq, count); indexed by ASCII code 0..127
    let mut char_frequency: Vec<Vec<(usize, usize)>> = vec![Vec::new(); 127];
    // modes: (char, (freq, count)) in insertion order
    let mut modes: Vec<(char, (usize, i64))> = Vec::new();
    let mut delims: Vec<(char, (usize, i64))> = Vec::new();
    let mut start = 0usize;
    let mut end = chunk_length;
    while start < lines.len() {
        iteration += 1;
        let chunk_end = std::cmp::min(end, lines.len());
        for line in &lines[start..chunk_end] {
            for (code, entries) in char_frequency.iter_mut().enumerate() {
                let target = char::from_u32(code as u32).unwrap();
                let freq = line.chars().filter(|c| *c == target).count();
                if let Some(slot) = entries.iter_mut().find(|(f, _)| *f == freq) {
                    slot.1 += 1;
                } else {
                    entries.push((freq, 1));
                }
            }
        }
        for (code, items) in char_frequency.iter().enumerate() {
            if items.len() == 1 && items[0].0 == 0 {
                continue;
            }
            let ch = char::from_u32(code as u32).unwrap();
            let mode: (usize, i64) = if items.len() > 1 {
                let mut best = items[0];
                for &entry in &items[1..] {
                    if entry.1 > best.1 {
                        best = entry;
                    }
                }
                // items.remove(modes[char]) removes the first matching entry
                let mut removed = false;
                let mut others = 0i64;
                for e in items {
                    if !removed && e.0 == best.0 && e.1 == best.1 {
                        removed = true;
                        continue;
                    }
                    others += e.1 as i64;
                }
                (best.0, best.1 as i64 - others)
            } else {
                (items[0].0, items[0].1 as i64)
            };
            if let Some(slot) = modes.iter_mut().find(|(c, _)| *c == ch) {
                slot.1 = mode;
            } else {
                modes.push((ch, mode));
            }
        }
        let mode_list = modes.clone();
        let total = std::cmp::min(chunk_length * iteration, lines.len()) as f64;
        let mut consistency = 1.0f64;
        let threshold = 0.9f64;
        while delims.is_empty() && consistency >= threshold {
            for (k, v) in &mode_list {
                if v.0 > 0
                    && v.1 > 0
                    && ((v.1 as f64) / total) >= consistency
                    && delimiters.contains(*k)
                {
                    if let Some(slot) = delims.iter_mut().find(|(d, _)| d == k) {
                        slot.1 = *v;
                    } else {
                        delims.push((*k, *v));
                    }
                }
            }
            consistency -= 0.01;
        }
        if delims.len() == 1 {
            return Some(delims[0].0);
        }
        start = end;
        end += chunk_length;
    }
    if delims.is_empty() {
        return None;
    }
    if delims.len() > 1 {
        for d in preferred {
            if delims.iter().any(|(k, _)| *k == d) {
                return Some(d);
            }
        }
    }
    // items = [(v, k) for (k, v) in delims.items()]; items.sort(); items[-1][1]
    let mut items: Vec<((usize, i64), char)> = delims.into_iter().map(|(k, v)| (v, k)).collect();
    items.sort();
    Some(items[items.len() - 1].1)
}

/// Python `csv.Sniffer().sniff(sample, delimiters=delimiters).delimiter`.
pub fn sniff_delimiter(sample: &str, delimiters: &str) -> Option<char> {
    let normalized = sample.replace("\r\n", "\n").replace('\r', "\n");
    if let Some(d) = guess_quote_and_delimiter(&normalized, delimiters) {
        return Some(d);
    }
    guess_delimiter(&normalized, delimiters)
}

// --------------------------------------------------------------------------- loaders

fn read_delimited(path: &str, forced_delimiter: Option<char>) -> Result<LoadedTable, DataError> {
    let mut warnings: Vec<String> = Vec::new();
    let text = read_text_file(path)?;
    if py_strip(&text).is_empty() {
        return Err(DataError(format!("{} is empty", path)));
    }

    let delimiter = match forced_delimiter {
        Some(d) => d,
        None => {
            // Python slices text[:16384] by characters.
            let sample: String = text.chars().take(16384).collect();
            let sniffed = sniff_delimiter(&sample, ",;\t|").unwrap_or(',');
            if matches!(sniffed, ',' | ';' | '\t' | '|') {
                sniffed
            } else {
                ','
            }
        }
    };

    let lines = py_splitlines(&text);
    let records = parse_csv_records(&lines, delimiter);
    let mut record_iter = records.into_iter();
    let header = match record_iter.next() {
        Some(h) => h,
        None => return Err(DataError(format!("{} has no header row", path))),
    };
    let columns: Vec<String> = header.iter().map(|h| py_strip(h).to_string()).collect();
    if !columns.iter().any(|c| !c.is_empty()) {
        return Err(DataError(format!("{}: header row is empty", path)));
    }
    let mut seen: HashSet<String> = HashSet::new();
    for col in &columns {
        if !seen.insert(col.clone()) {
            return Err(DataError(format!(
                "{}: duplicate column name '{}'",
                path, col
            )));
        }
    }

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut skipped = 0usize;
    let mut extra_cells = 0usize;
    for raw in record_iter {
        if raw.is_empty() || raw.iter().all(|cell| py_strip(cell).is_empty()) {
            skipped += 1;
            continue;
        }
        if raw.len() > columns.len() {
            extra_cells += raw.len() - columns.len();
        }
        let mut row: Vec<String> = Vec::with_capacity(columns.len());
        for idx in 0..columns.len() {
            let cell = raw.get(idx).map(|s| py_strip(s)).unwrap_or("");
            row.push(cell.to_string());
        }
        rows.push(row);
    }
    if skipped > 0 {
        warnings.push(format!("{} blank line(s) skipped", skipped));
    }
    if extra_cells > 0 {
        warnings.push(format!(
            "{} extra cell(s) beyond the header were ignored",
            extra_cells
        ));
    }
    if rows.is_empty() {
        return Err(DataError(format!("{} has a header but no data rows", path)));
    }
    Ok((columns, rows, warnings))
}

fn records_to_table(data: JsonValue, path: &str) -> Result<LoadedTable, DataError> {
    let data = match data {
        JsonValue::Object(entries) => {
            let mut list_value: Option<JsonValue> = None;
            for key in ["results", "data", "rows", "predictions", "records", "items"] {
                if let Some(v) = entries.iter().find(|(k, _)| k == key).map(|(_, v)| v) {
                    if v.is_array() {
                        list_value = Some(v.clone());
                        break;
                    }
                }
            }
            if list_value.is_none() {
                for (_, value) in &entries {
                    if value.is_array() {
                        list_value = Some(value.clone());
                        break;
                    }
                }
            }
            match list_value {
                Some(v) => v,
                None => {
                    return Err(DataError(format!(
                        "{}: JSON object has no list of records",
                        path
                    )))
                }
            }
        }
        other => other,
    };
    let items = match data {
        JsonValue::Array(items) => items,
        _ => {
            return Err(DataError(format!(
                "{}: expected a JSON array of objects",
                path
            )))
        }
    };
    if items.is_empty() {
        return Err(DataError(format!("{}: JSON array is empty", path)));
    }

    let mut columns: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut normalized: Vec<Vec<String>> = Vec::new();
    // Pass 1: collect columns in first-seen order and map each record's key -> cell.
    let mut record_maps: Vec<HashMap<String, String>> = Vec::new();
    for (idx, item) in items.into_iter().enumerate() {
        let entries = match item {
            JsonValue::Object(entries) => entries,
            _ => {
                return Err(DataError(format!(
                    "{}: record {} is not a JSON object",
                    path,
                    idx + 1
                )))
            }
        };
        let mut row: HashMap<String, String> = HashMap::new();
        for (key, value) in entries {
            let key_str = py_strip(&key).to_string();
            if seen.insert(key_str.clone()) {
                columns.push(key_str.clone());
            }
            let cell = match &value {
                JsonValue::Str(s) => py_strip(s).to_string(),
                other => to_cell(other),
            };
            row.insert(key_str, cell);
        }
        record_maps.push(row);
    }
    for row in record_maps {
        let mut aligned: Vec<String> = Vec::with_capacity(columns.len());
        for col in &columns {
            aligned.push(row.get(col).cloned().unwrap_or_default());
        }
        normalized.push(aligned);
    }
    Ok((columns, normalized, Vec::new()))
}

fn read_json(path: &str) -> Result<LoadedTable, DataError> {
    let text = read_text_file(path)?;
    let data =
        json::parse(&text).map_err(|err| DataError(format!("{}: invalid JSON ({})", path, err)))?;
    records_to_table(data, path)
}

fn read_jsonl(path: &str) -> Result<LoadedTable, DataError> {
    let text = read_text_file(path)?;
    let lines = py_splitlines(&text);
    let mut records: Vec<JsonValue> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        if py_strip(line).is_empty() {
            continue;
        }
        let obj = json::parse(line)
            .map_err(|err| DataError(format!("{}:{}: invalid JSON ({})", path, idx + 1, err)))?;
        if !obj.is_object() {
            return Err(DataError(format!(
                "{}:{}: each JSONL line must be an object",
                path,
                idx + 1
            )));
        }
        records.push(obj);
    }
    if records.is_empty() {
        return Err(DataError(format!("{} has no JSONL records", path)));
    }
    records_to_table(JsonValue::Array(records), path)
}

/// Load a benchmark table from CSV, TSV, JSON or JSONL.
pub fn load_table(path: &str) -> Result<Table, DataError> {
    let p = Path::new(path);
    if !p.exists() {
        return Err(DataError(format!("file not found: {}", path)));
    }
    if p.is_dir() {
        return Err(DataError(format!(
            "expected a file but got a directory: {}",
            path
        )));
    }
    let fmt = detect_format(path)?;
    let (columns, rows, warnings) = match fmt {
        "csv" => read_delimited(path, None)?,
        "tsv" => read_delimited(path, Some('\t'))?,
        "json" => read_json(path)?,
        _ => read_jsonl(path)?,
    };
    Ok(Table {
        path: path.to_string(),
        fmt: fmt.to_string(),
        columns,
        rows,
        warnings,
    })
}

/// Resolve a column name: explicit (exact, then case-insensitive) or auto-detected.
pub fn resolve_column(
    table: &Table,
    requested: Option<&str>,
    role: &str,
    candidates: &[&str],
    flag: &str,
) -> Result<String, DataError> {
    let mut folded: Vec<(String, String)> = Vec::new();
    for col in &table.columns {
        let key = casefold(col);
        if let Some(slot) = folded.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = col.clone(); // later column wins, like a dict comprehension
        } else {
            folded.push((key, col.clone()));
        }
    }
    if let Some(req) = requested {
        if !req.is_empty() {
            if table.columns.iter().any(|c| c == req) {
                return Ok(req.to_string());
            }
            let key = casefold(req);
            if let Some((_, col)) = folded.iter().find(|(k, _)| *k == key) {
                return Ok(col.clone());
            }
            return Err(DataError(format!(
                "{}: --{} column '{}' not found. Available columns: {}",
                table.path,
                flag,
                req,
                table.columns.join(", ")
            )));
        }
    }
    for cand in candidates {
        let key = casefold(cand);
        if let Some((_, col)) = folded.iter().find(|(k, _)| *k == key) {
            return Ok(col.clone());
        }
    }
    Err(DataError(format!(
        "{}: could not auto-detect the {} column (tried: {}). Pass --{}. Available columns: {}",
        table.path,
        role,
        candidates.join(", "),
        flag,
        table.columns.join(", ")
    )))
}

// Keep py_is_space referenced (shared helper; also used by tests).
#[allow(dead_code)]
fn _is_space(c: char) -> bool {
    py_is_space(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_temp(name: &str, content: impl AsRef<[u8]>) -> String {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("cofold_data_test_{}_{}", std::process::id(), n));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, content.as_ref()).unwrap();
        path.to_str().unwrap().to_string()
    }

    #[test]
    fn load_csv_basic() {
        let path = write_temp("scores.csv", b"target_id,DockQ\nAAA_1,0.42\nBBB_1,0.81\n");
        let table = load_table(&path).unwrap();
        assert_eq!(table.fmt, "csv");
        assert_eq!(table.columns, vec!["target_id", "DockQ"]);
        assert_eq!(table.rows[0][0], "AAA_1");
        assert_eq!(table.rows[1][1], "0.81");
    }

    #[test]
    fn load_csv_strips_bom_and_whitespace() {
        let path = write_temp(
            "bom.csv",
            "\u{feff} target_id , DockQ \r\n A , 0.5 \r\n".as_bytes(),
        );
        let table = load_table(&path).unwrap();
        assert_eq!(table.columns, vec!["target_id", "DockQ"]);
        assert_eq!(table.rows, vec![vec!["A".to_string(), "0.5".to_string()]]);
    }

    #[test]
    fn load_csv_sniffs_semicolon_and_pipe() {
        let semi = write_temp(
            "semi.csv",
            b"target_id;DockQ;format\nA;0.5;Fab\nB;0.6;VHH\n",
        );
        assert_eq!(
            load_table(&semi).unwrap().columns,
            vec!["target_id", "DockQ", "format"]
        );
        let pipe = write_temp("pipe.csv", b"target_id|DockQ\nA|0.5\nB|0.6\n");
        let table = load_table(&pipe).unwrap();
        assert_eq!(table.columns, vec!["target_id", "DockQ"]);
        assert_eq!(table.rows[0][1], "0.5");
    }

    #[test]
    fn load_tsv() {
        let path = write_temp("scores.tsv", b"target_id\tDockQ\nA\t0.5\n");
        let table = load_table(&path).unwrap();
        assert_eq!(table.fmt, "tsv");
        assert_eq!(table.columns, vec!["target_id", "DockQ"]);
        assert_eq!(table.rows, vec![vec!["A".to_string(), "0.5".to_string()]]);
    }

    #[test]
    fn load_csv_skips_blank_lines_and_warns_on_extra_cells() {
        let path = write_temp("messy.csv", b"target_id,DockQ\n\nA,0.5,extra\n\nB,0.6\n");
        let table = load_table(&path).unwrap();
        assert_eq!(table.rows.len(), 2);
        assert!(table.warnings.iter().any(|w| w.contains("blank line")));
        assert!(table.warnings.iter().any(|w| w.contains("extra cell")));
    }

    #[test]
    fn csv_reader_multiline_quotes() {
        let lines: Vec<String> = vec!["a,\"b".into(), "c,d".into(), "e,f".into()];
        let records = parse_csv_records(&lines, ',');
        assert_eq!(records, vec![vec!["a".to_string(), "bc,de,f".to_string()]]);
        let records = parse_csv_records(&["\"a\"y,z".to_string()], ',');
        assert_eq!(records, vec![vec!["ay".to_string(), "z".to_string()]]);
        let records = parse_csv_records(&["".to_string()], ',');
        assert_eq!(records, vec![Vec::<String>::new()]);
    }

    #[test]
    fn load_json_variants() {
        let list_path = write_temp(
            "list.json",
            br#"[{"target_id": "A", "DockQ": 0.51, "notes": null}, {"target_id": "B", "DockQ": 0.77, "format": "VHH"}]"#,
        );
        let table = load_table(&list_path).unwrap();
        assert_eq!(table.fmt, "json");
        assert_eq!(table.columns, vec!["target_id", "DockQ", "notes", "format"]);
        assert_eq!(table.rows[0], vec!["A", "0.51", "", ""]);
        assert_eq!(table.rows[1], vec!["B", "0.77", "", "VHH"]);

        let wrapped = write_temp(
            "wrapped.json",
            br#"{"model": "x", "results": [{"target_id": "A", "DockQ": 0.4}]}"#,
        );
        assert_eq!(load_table(&wrapped).unwrap().rows, vec![vec!["A", "0.4"]]);
    }

    #[test]
    fn load_jsonl() {
        let path = write_temp(
            "scores.jsonl",
            b"{\"target_id\": \"A\", \"DockQ\": 0.5}\n\n{\"target_id\": \"B\", \"DockQ\": 0.7}\n",
        );
        let table = load_table(&path).unwrap();
        assert_eq!(table.fmt, "jsonl");
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0][0], "A");
        assert_eq!(table.rows[1][0], "B");
    }

    #[test]
    fn load_errors() {
        let base = std::env::temp_dir().join(format!("cofold_data_test_{}", std::process::id()));
        assert!(load_table(base.join("missing.csv").to_str().unwrap()).is_err());
        let empty = write_temp("empty.csv", b"");
        assert!(load_table(&empty).unwrap_err().0.contains("is empty"));
        let header_only = write_temp("header.csv", b"target_id,DockQ\n");
        assert!(load_table(&header_only)
            .unwrap_err()
            .0
            .contains("no data rows"));
        let dup = write_temp("dup.csv", b"target_id,DockQ,DockQ\nA,0.5,0.5\n");
        assert!(load_table(&dup).unwrap_err().0.contains("duplicate column"));
        let bad = write_temp("scores.xlsx", b"x");
        assert!(load_table(&bad)
            .unwrap_err()
            .0
            .contains("unsupported file extension"));
        let bad_json = write_temp("bad.json", b"{not json");
        assert!(load_table(&bad_json)
            .unwrap_err()
            .0
            .contains("invalid JSON"));
        let bad_line = write_temp("bad.jsonl", b"{\"a\": 1}\n[1, 2]\n");
        let msg = load_table(&bad_line).unwrap_err().0;
        assert!(
            msg.contains(":2:") && msg.contains("must be an object"),
            "{}",
            msg
        );
    }

    #[test]
    fn resolve_column_exact_ci_auto_and_errors() {
        let path = write_temp("cols.csv", b"Target_ID,DockQ,format\nA,0.5,Fab\n");
        let table = load_table(&path).unwrap();
        assert_eq!(
            resolve_column(
                &table,
                Some("Target_ID"),
                "target ID",
                &["target_id", "id"],
                "id-col"
            )
            .unwrap(),
            "Target_ID"
        );
        assert_eq!(
            resolve_column(
                &table,
                Some("target_id"),
                "target ID",
                &["target_id", "id"],
                "id-col"
            )
            .unwrap(),
            "Target_ID"
        );
        assert_eq!(
            resolve_column(&table, None, "target ID", &["target_id", "id"], "id-col").unwrap(),
            "Target_ID"
        );
        assert_eq!(
            resolve_column(&table, None, "score", &["dockq", "score"], "score-col").unwrap(),
            "DockQ"
        );
        let err =
            resolve_column(&table, Some("nope"), "score", &["dockq"], "score-col").unwrap_err();
        assert!(err.0.contains("not found"));
        let err = resolve_column(
            &table,
            None,
            "score",
            &["missing_a", "missing_b"],
            "score-col",
        )
        .unwrap_err();
        assert!(err.0.contains("could not auto-detect"));
    }

    #[test]
    fn sniffer_matches_python_cases() {
        assert_eq!(sniff_delimiter("a,b\n1,2\n", ",;\t|"), Some(','));
        assert_eq!(sniff_delimiter("a;b\n1;2\n", ",;\t|"), Some(';'));
        assert_eq!(sniff_delimiter("a\tb\n1\t2\n", ",;\t|"), Some('\t'));
        assert_eq!(sniff_delimiter("a|b\n1|2\n", ",;\t|"), Some('|'));
        assert_eq!(sniff_delimiter("a,b\n\"x,y\",2\n", ",;\t|"), Some(','));
        assert_eq!(sniff_delimiter("single\n", ",;\t|"), None);
    }
}
