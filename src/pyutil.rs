//! Small Python-compatibility helpers (whitespace, repr, rounding, `:g` formatting,
//! `str.splitlines`, casefold, Path.stem, errno messages) used across the crate.

use crate::json::py_float_repr;

/// Python `str.isspace()`-compatible whitespace predicate.
pub fn py_is_space(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// Python `str.strip()` (no arguments): strips Unicode whitespace from both ends.
pub fn py_strip(text: &str) -> &str {
    text.trim_matches(py_is_space)
}

/// Python `repr(str)`: single-quoted unless the text contains `'` and no `"`.
pub fn py_repr_str(text: &str) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || (c as u32) == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// Python `str(float)` / `repr(float)`.
pub fn py_str_float(value: f64) -> String {
    py_float_repr(value)
}

/// Python `round(x)` with no digits: banker's rounding (round half to even).
pub fn py_round_int(value: f64) -> i64 {
    value.round_ties_even() as i64
}

/// Round to `digits` decimal places (Python `round(x, digits)` equivalent).
pub fn round_digits(value: f64, digits: usize) -> f64 {
    let text = format!("{:.*}", digits, value);
    text.parse::<f64>().unwrap_or(value)
}

/// Python `format(value, "g")` with the default precision of 6 significant digits.
pub fn py_format_g(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 {
            "inf".to_string()
        } else {
            "-inf".to_string()
        };
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let abs = value.abs();
    if abs == 0.0 {
        return format!("{}0", sign);
    }
    // 6 significant digits in scientific form: d.ddddde±XX
    let sci = format!("{:.5e}", abs);
    let (mant, exp_text) = sci.split_once('e').unwrap();
    let exp: i32 = exp_text.parse().unwrap_or(0);
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    // strip trailing zeros of the 6-digit significand
    let trimmed = digits.trim_end_matches('0');
    let trimmed = if trimmed.is_empty() { "0" } else { trimmed };
    if !(-4..6).contains(&exp) {
        // scientific notation: d[.ddd]e±XX (exponent at least two digits)
        let mut out = String::new();
        out.push_str(sign);
        let chars: Vec<char> = trimmed.chars().collect();
        out.push(chars[0]);
        if chars.len() > 1 {
            out.push('.');
            for c in &chars[1..] {
                out.push(*c);
            }
        }
        out.push('e');
        out.push(if exp < 0 { '-' } else { '+' });
        out.push_str(&format!("{:02}", exp.abs()));
        out
    } else {
        // fixed notation
        let mut out = String::new();
        out.push_str(sign);
        if exp >= 0 {
            let int_len = (exp + 1) as usize;
            let chars: Vec<char> = trimmed.chars().collect();
            if chars.len() <= int_len {
                for c in &chars {
                    out.push(*c);
                }
                for _ in 0..(int_len - chars.len()) {
                    out.push('0');
                }
            } else {
                for c in &chars[..int_len] {
                    out.push(*c);
                }
                out.push('.');
                for c in &chars[int_len..] {
                    out.push(*c);
                }
            }
        } else {
            out.push_str("0.");
            for _ in 0..(-exp - 1) {
                out.push('0');
            }
            out.push_str(trimmed);
        }
        out
    }
}

/// Python `str.splitlines()` (no argument): split on all Unicode line boundaries.
pub fn py_splitlines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let is_break = matches!(
            ch,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if is_break {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            lines.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Approximate Python `str.casefold()` (full Unicode lowercase plus the common folds).
pub fn casefold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'ß' | 'ẞ' => out.push_str("ss"),
            'ς' => out.push('σ'),
            'ſ' => out.push('s'),
            'µ' => out.push('μ'),
            'ﬃ' => out.push_str("ffi"),
            'ﬀ' => out.push_str("ff"),
            'ﬁ' => out.push_str("fi"),
            'ﬂ' => out.push_str("fl"),
            'ﬄ' => out.push_str("ffl"),
            c => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// Python `int(text)` (optional whitespace, sign, digits, underscores between digits).
pub fn py_int_parse(text: &str) -> Option<i64> {
    let s = py_strip(text);
    let (neg, rest) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    if rest.is_empty() {
        return None;
    }
    let mut digits = String::new();
    let mut prev_underscore = false;
    for ch in rest.chars() {
        if ch == '_' {
            if digits.is_empty() || prev_underscore {
                return None;
            }
            prev_underscore = true;
        } else if ch.is_ascii_digit() {
            digits.push(ch);
            prev_underscore = false;
        } else {
            return None;
        }
    }
    if digits.is_empty() || prev_underscore {
        return None;
    }
    let value: i64 = digits.parse().ok()?;
    Some(if neg { -value } else { value })
}

/// Python `float(text)` for the forms that appear in benchmark tables.
pub fn py_float_parse(text: &str) -> Option<f64> {
    let s = py_strip(text);
    if s.is_empty() {
        return None;
    }
    // Underscores are allowed between digits in Python float literals.
    if s.contains('_') {
        let chars: Vec<char> = s.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            if *c == '_' {
                let prev_ok = i > 0 && chars[i - 1].is_ascii_digit();
                let next_ok = i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
                if !prev_ok || !next_ok {
                    return None;
                }
            }
        }
        let cleaned: String = chars.into_iter().filter(|c| *c != '_').collect();
        return cleaned.parse::<f64>().ok();
    }
    s.parse::<f64>().ok()
}

/// Python `Path(path).stem`.
pub fn path_stem(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    let name = match trimmed.rfind('/') {
        Some(pos) => &trimmed[pos + 1..],
        None => trimmed,
    };
    if name == "/" || name.is_empty() {
        return name.to_string();
    }
    let chars: Vec<char> = name.chars().collect();
    if let Some(pos) = name.rfind('.') {
        let i = name[..pos].chars().count();
        if i > 0 && i < chars.len() - 1 {
            return name[..pos].to_string();
        }
    }
    name.to_string()
}

/// Python `os.strerror` for common errno values.
pub fn strerror(code: i32) -> String {
    match code {
        1 => "Operation not permitted".to_string(),
        2 => "No such file or directory".to_string(),
        13 => "Permission denied".to_string(),
        17 => "File exists".to_string(),
        20 => "Not a directory".to_string(),
        21 => "Is a directory".to_string(),
        28 => "No space left on device".to_string(),
        30 => "Read-only file system".to_string(),
        36 => "File name too long".to_string(),
        _ => format!("Unknown error {}", code),
    }
}

/// Python `str(OSError)`: `[Errno N] message: 'filename'`.
pub fn py_os_error(err: &std::io::Error, path: &str) -> String {
    match err.raw_os_error() {
        Some(code) => format!("[Errno {}] {}: {}", code, strerror(code), py_repr_str(path)),
        None => err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_and_repr() {
        assert_eq!(py_strip("\u{a0} hi \t\n"), "hi");
        assert_eq!(py_repr_str("abc"), "'abc'");
        assert_eq!(py_repr_str("it's"), "\"it's\"");
        assert_eq!(py_repr_str("a\nb"), "'a\\nb'");
    }

    #[test]
    fn format_g_cases() {
        let cases: &[(f64, &str)] = &[
            (10.5, "10.5"),
            (11.0, "11"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (123456.0, "123456"),
            (1234567.0, "1.23457e+06"),
            (100000.0, "100000"),
            (1.5e-7, "1.5e-07"),
            (0.0, "0"),
            (-2.5, "-2.5"),
        ];
        for (value, expected) in cases {
            assert_eq!(py_format_g(*value), *expected, "value {}", value);
        }
    }

    #[test]
    fn splitlines_variants() {
        assert_eq!(py_splitlines("a\nb\r\nc\rd"), vec!["a", "b", "c", "d"]);
        assert_eq!(py_splitlines("a\n"), vec!["a"]);
        assert_eq!(py_splitlines(""), Vec::<String>::new());
        assert_eq!(py_splitlines("a\u{2028}b\u{85}c"), vec!["a", "b", "c"]);
    }

    #[test]
    fn int_and_float_parse() {
        assert_eq!(py_int_parse(" 42 "), Some(42));
        assert_eq!(py_int_parse("+7"), Some(7));
        assert_eq!(py_int_parse("1_000"), Some(1000));
        assert_eq!(py_int_parse("abc"), None);
        assert_eq!(py_int_parse("1.5"), None);
        assert_eq!(py_float_parse(" 0.5 "), Some(0.5));
        assert_eq!(py_float_parse("1_000.5"), Some(1000.5));
        assert_eq!(py_float_parse(".5"), Some(0.5));
        assert_eq!(py_float_parse("nan").map(|v| v.is_nan()), Some(true));
        assert_eq!(py_float_parse("inf"), Some(f64::INFINITY));
        assert_eq!(py_float_parse("abc"), None);
    }

    #[test]
    fn stem_and_casefold() {
        assert_eq!(path_stem("examples/OFold-High.csv"), "OFold-High");
        assert_eq!(path_stem("a.b.json"), "a.b");
        assert_eq!(path_stem(".hidden"), ".hidden");
        assert_eq!(path_stem("noext"), "noext");
        assert_eq!(path_stem("dir/file."), "file.");
        assert_eq!(casefold("Fab"), "fab");
        assert_eq!(casefold("Straße"), "strasse");
    }
}
