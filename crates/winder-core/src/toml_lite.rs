//! TOML 부분 집합 읽기 · 쓰기 (U6 LC-54, tech-stack-decisions.md 2절).
//!
//! - 지원: 표 `[name]`, 표 배열 `[[name]]`, 키 = 값 (키 = 영문 · 숫자 · `_` · `-`), 기본 문자열 (`\\ \" \n \t
//!   \r \uXXXX`), 정수, 실수, `true` · `false`, 한 줄 배열 (문자열 · 수), `#` 주석
//! - 지원 안 함 (여러 줄 문자열, 리터럴 문자열, 인라인 표, 점 키, 날짜): 그 줄 = [`Doc::errors`] 에 기록하고
//!   건너뜀 (항목 단위 대체는 호출자, BR-G-03)
//! - 같은 표 안 같은 키 = 뒤의 값 무시 + 오류 기록

use std::fmt::Write as _;

/// 값.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// 문자열.
    Str(String),
    /// 정수.
    Int(i64),
    /// 실수.
    Float(f64),
    /// 참 · 거짓.
    Bool(bool),
    /// 한 줄 배열.
    Array(Vec<Value>),
}

impl Value {
    /// 문자열이면 그 값.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    /// 정수면 그 값.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(v) => Some(*v),
            _ => None,
        }
    }

    /// 수 (정수 포함) 면 실수 값.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(v) => Some(*v),
            #[allow(clippy::cast_precision_loss)]
            Value::Int(v) => Some(*v as f64),
            _ => None,
        }
    }

    /// 참 · 거짓이면 그 값.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(v) => Some(*v),
            _ => None,
        }
    }

    /// 배열이면 그 항목.
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(v) => Some(v),
            _ => None,
        }
    }
}

/// 키 · 값 모음 (순서 유지).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    /// 키 · 값 (넣은 순서).
    pub entries: Vec<(String, Value)>,
}

impl Table {
    /// 키의 값.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// 키 · 값 넣기 (이미 있으면 `false`, 넣지 않음).
    pub fn insert(&mut self, key: &str, value: Value) -> bool {
        if self.get(key).is_some() {
            return false;
        }
        self.entries.push((key.to_owned(), value));
        true
    }
}

/// 읽은 문서.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Doc {
    /// 맨 위 (표 머리 전) 키.
    pub root: Table,
    /// 표 `[name]` (이름 · 내용, 처음 나온 순서).
    pub tables: Vec<(String, Table)>,
    /// 표 배열 `[[name]]` (이름 · 항목들).
    pub arrays: Vec<(String, Vec<Table>)>,
    /// 읽지 못한 줄 (1부터 줄 번호, 진단 이유 = 영문, 로그용).
    pub errors: Vec<(usize, String)>,
}

impl Doc {
    /// 표 `[name]`.
    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.iter().find(|(n, _)| n == name).map(|(_, t)| t)
    }

    /// 표 배열 `[[name]]` 항목 (없으면 빈 목록).
    pub fn array(&self, name: &str) -> &[Table] {
        self.arrays
            .iter()
            .find(|(n, _)| n == name)
            .map_or(&[], |(_, t)| t.as_slice())
    }
}

#[derive(Clone, Copy)]
enum Target {
    Root,
    Table(usize),
    Array(usize),
}

/// 읽기 (실패 없음: 읽지 못한 줄은 [`Doc::errors`]).
pub fn parse(text: &str) -> Doc {
    let mut doc = Doc::default();
    let mut target = Target::Root;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("[[").and_then(|l| l.strip_suffix("]]")) {
            let name = name.trim();
            if !is_key(name) {
                doc.errors
                    .push((line_no, format!("bad array-of-tables name: {name}")));
                target = Target::Root;
                continue;
            }
            let at = match doc.arrays.iter().position(|(n, _)| n == name) {
                Some(at) => at,
                None => {
                    doc.arrays.push((name.to_owned(), Vec::new()));
                    doc.arrays.len() - 1
                }
            };
            doc.arrays[at].1.push(Table::default());
            target = Target::Array(at);
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let name = name.trim();
            if !is_key(name) {
                doc.errors
                    .push((line_no, format!("bad table name: {name}")));
                target = Target::Root;
                continue;
            }
            let at = match doc.tables.iter().position(|(n, _)| n == name) {
                Some(at) => at,
                None => {
                    doc.tables.push((name.to_owned(), Table::default()));
                    doc.tables.len() - 1
                }
            };
            target = Target::Table(at);
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            doc.errors.push((line_no, "missing =".to_owned()));
            continue;
        };
        let key = key.trim();
        if !is_key(key) {
            doc.errors.push((line_no, format!("bad key: {key}")));
            continue;
        }
        let value = match parse_value(value.trim()) {
            Ok(value) => value,
            Err(reason) => {
                doc.errors.push((line_no, format!("{key}: {reason}")));
                continue;
            }
        };
        let table = match target {
            Target::Root => &mut doc.root,
            Target::Table(at) => &mut doc.tables[at].1,
            Target::Array(at) => match doc.arrays[at].1.last_mut() {
                Some(table) => table,
                None => &mut doc.root,
            },
        };
        if !table.insert(key, value) {
            doc.errors.push((line_no, format!("{key}: duplicate key")));
        }
    }
    doc
}

fn is_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// 문자열 밖 `#` 부터 지움.
fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
        } else if c == '#' {
            return &line[..i];
        }
    }
    line
}

fn parse_value(text: &str) -> Result<Value, String> {
    let (value, rest) = parse_one(text)?;
    if rest.trim().is_empty() {
        Ok(value)
    } else {
        Err(format!("trailing text: {}", rest.trim()))
    }
}

/// 값 1개 읽고 남은 글자.
fn parse_one(text: &str) -> Result<(Value, &str), String> {
    let text = text.trim_start();
    if let Some(rest) = text.strip_prefix('"') {
        if rest.starts_with("\"\"") {
            return Err("multi-line string (unsupported)".to_owned());
        }
        return parse_string(rest).map(|(s, r)| (Value::Str(s), r));
    }
    if let Some(mut rest) = text.strip_prefix('[') {
        let mut items = Vec::new();
        loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix(']') {
                return Ok((Value::Array(items), after));
            }
            let (item, after) = parse_one(rest)?;
            if matches!(item, Value::Array(_)) {
                return Err("nested array (unsupported)".to_owned());
            }
            items.push(item);
            rest = after.trim_start();
            if let Some(after) = rest.strip_prefix(',') {
                rest = after;
            } else if !rest.starts_with(']') {
                return Err("missing , in array".to_owned());
            }
        }
    }
    let end = text.find([',', ']']).unwrap_or(text.len());
    let (word, rest) = text.split_at(end);
    let word = word.trim();
    let value = match word {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => parse_number(word)?,
    };
    Ok((value, rest))
}

fn parse_number(word: &str) -> Result<Value, String> {
    let clean: String = word.chars().filter(|&c| c != '_').collect();
    if clean.is_empty() {
        return Err("missing value".to_owned());
    }
    if let Ok(v) = clean.parse::<i64>() {
        return Ok(Value::Int(v));
    }
    let looks_number = clean
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'));
    match clean.parse::<f64>() {
        Ok(v) if looks_number && v.is_finite() => Ok(Value::Float(v)),
        _ => Err(format!("bad value: {word}")),
    }
}

fn parse_string(text: &str) -> Result<(String, &str), String> {
    let mut out = String::new();
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Ok((out, &text[i + 1..])),
            '\\' => {
                let Some((_, e)) = chars.next() else {
                    break;
                };
                match e {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'u' => {
                        let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                        let code = u32::from_str_radix(&hex, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .ok_or_else(|| format!("\\u{hex}"))?;
                        out.push(code);
                    }
                    other => return Err(format!("escape \\{other}")),
                }
            }
            c if (c as u32) < 0x20 && c != '\t' => return Err("control character".to_owned()),
            c => out.push(c),
        }
    }
    Err("unterminated string".to_owned())
}

// ---------- 쓰기 ----------

/// 쓰기 도우미 (키 순서 = 호출 순서).
#[derive(Debug, Default)]
pub struct Writer {
    out: String,
}

impl Writer {
    /// 빈 문서.
    pub fn new() -> Self {
        Self::default()
    }

    /// 주석 줄 (`# ...`).
    pub fn comment(&mut self, text: &str) -> &mut Self {
        for line in text.lines() {
            let _ = writeln!(self.out, "# {line}");
        }
        self
    }

    /// 표 머리 `[name]` (앞에 빈 줄).
    pub fn table(&mut self, name: &str) -> &mut Self {
        self.blank();
        let _ = writeln!(self.out, "[{name}]");
        self
    }

    /// 표 배열 항목 머리 `[[name]]` (앞에 빈 줄).
    pub fn array_item(&mut self, name: &str) -> &mut Self {
        self.blank();
        let _ = writeln!(self.out, "[[{name}]]");
        self
    }

    /// `key = value`.
    pub fn value(&mut self, key: &str, value: &Value) -> &mut Self {
        let _ = writeln!(self.out, "{key} = {}", format_value(value));
        self
    }

    /// 결과.
    pub fn finish(self) -> String {
        self.out
    }

    fn blank(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }
}

/// 값 → TOML 표기 (읽으면 같은 값).
pub fn format_value(value: &Value) -> String {
    match value {
        Value::Str(s) => quote(s),
        Value::Int(v) => v.to_string(),
        Value::Float(v) => {
            let text = format!("{v:?}");
            if text.contains(['.', 'e', 'E']) {
                text
            } else {
                format!("{text}.0")
            }
        }
        Value::Bool(v) => v.to_string(),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(format_value).collect();
            format!("[{}]", inner.join(", "))
        }
    }
}

/// 기본 문자열 표기.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
