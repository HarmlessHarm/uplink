//! Parser for WoW SavedVariables files (copied from Emporion's emporion-core, same author).
//!
//! A SavedVariables file is a series of Lua assignments of table literals:
//! `UplinkDB = { ["v"] = 1, ["outbox"] = { ... }, }`.
//! This parser understands exactly that subset of Lua and never executes code.
//! The file is read as raw bytes, so `\ddd` escapes and UTF-8 text both survive;
//! strings are decoded as UTF-8 (invalid sequences become U+FFFD).

use indexmap::IndexMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Num(f64),
    Str(String),
    Table(Table),
}

/// A table key. Integral numbers become `Int`, so `[5]` and `5` match.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Int(i64),
    Str(String),
    /// non-integral number or boolean, kept as its JS string form
    Other(String),
}

impl Key {
    /// The key as a JavaScript property name (`String(k)`).
    pub fn js(&self) -> String {
        match self {
            Key::Int(i) => i.to_string(),
            Key::Str(s) | Key::Other(s) => s.clone(),
        }
    }
}

/// A Lua table, in source order. A repeated key overwrites in place.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub map: IndexMap<Key, Value>,
}

impl Table {
    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// True when the keys are exactly 1..n (n > 0): what the Node app turns into a JS array.
    pub fn is_array(&self) -> bool {
        let n = self.map.len();
        n > 0 && (1..=n as i64).all(|i| self.map.contains_key(&Key::Int(i)))
    }

    /// Array elements 1..n (only meaningful when `is_array`).
    pub fn array(&self) -> Vec<&Value> {
        (1..=self.map.len() as i64)
            .filter_map(|i| self.map.get(&Key::Int(i)))
            .collect()
    }

    /// Look up by a JavaScript property name: `"5"` finds `[5]`.
    pub fn get(&self, key: &str) -> Option<&Value> {
        if let Some(i) = js_index(key) {
            if let Some(v) = self.map.get(&Key::Int(i)) {
                return Some(v);
            }
        }
        self.map
            .get(&Key::Str(key.to_string()))
            .or_else(|| self.map.get(&Key::Other(key.to_string())))
    }

    pub fn get_int(&self, i: i64) -> Option<&Value> {
        self.map.get(&Key::Int(i))
    }

    /// Entries in JavaScript object order (`Object.entries` of the Node app's
    /// converted table): array-index keys ascending, then the rest in source order.
    pub fn js_entries(&self) -> Vec<(String, &Value)> {
        let mut idx: Vec<(i64, &Value)> = Vec::new();
        let mut rest: Vec<(String, &Value)> = Vec::new();
        for (k, v) in &self.map {
            match k {
                Key::Int(i) if (0..4_294_967_295).contains(i) => idx.push((*i, v)),
                _ => rest.push((k.js(), v)),
            }
        }
        idx.sort_by_key(|(i, _)| *i);
        let mut out: Vec<(String, &Value)> =
            idx.into_iter().map(|(i, v)| (i.to_string(), v)).collect();
        out.extend(rest);
        out
    }

    /// `asList` in the Node app: the array part, or the values of an object in JS order.
    pub fn as_list(&self) -> Vec<&Value> {
        if self.is_array() {
            self.array()
        } else {
            self.js_entries().into_iter().map(|(_, v)| v).collect()
        }
    }
}

fn js_index(s: &str) -> Option<i64> {
    if s.is_empty()
        || s.len() > 10
        || (s.len() > 1 && s.starts_with('0'))
        || !s.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    s.parse().ok()
}

impl Value {
    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Value::Table(t) => Some(t),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    /// A finite number (`num()` in the Node app).
    pub fn as_num(&self) -> Option<f64> {
        match self {
            Value::Num(n) if n.is_finite() => Some(*n),
            _ => None,
        }
    }

    /// JavaScript truthiness of the value after conversion.
    pub fn truthy(&self) -> bool {
        match self {
            Value::Nil => false,
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0 && !n.is_nan(),
            Value::Str(s) => !s.is_empty(),
            Value::Table(_) => true,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_table().and_then(|t| t.get(key))
    }

    /// `String(v)` for scalars.
    pub fn js_string(&self) -> String {
        match self {
            Value::Nil => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => js_number(*n),
            Value::Str(s) => s.clone(),
            Value::Table(_) => "[object Object]".into(),
        }
    }
}

/// Number formatting for ids built from numbers (integral values without ".0").
pub fn js_number(n: f64) -> String {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e21 {
        format!("{}", n as i64)
    } else if n.is_nan() {
        "NaN".into()
    } else if n.is_infinite() {
        if n > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        }
    } else {
        format!("{n}")
    }
}

#[derive(Debug)]
pub struct ParseError {
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SavedVariables parse error at line {}: {}",
            self.line, self.msg
        )
    }
}

impl std::error::Error for ParseError {}

/// Parse a whole file: `name = value` assignments, in order.
pub fn parse_saved_variables(src: &[u8]) -> Result<IndexMap<String, Value>, ParseError> {
    let mut p = Parser { s: src, pos: 0 };
    let mut globals = IndexMap::new();
    // a UTF-8 byte order mark is not Lua, but editors add one
    if p.s.starts_with(&[0xEF, 0xBB, 0xBF]) {
        p.pos = 3;
    }
    p.skip()?;
    while !p.eof() {
        let name = p.name()?;
        p.skip()?;
        p.expect(b'=')?;
        let v = p.value()?;
        globals.insert(name, v);
        p.skip()?;
        if p.peek() == Some(b';') {
            p.pos += 1;
            p.skip()?;
        }
    }
    Ok(globals)
}

struct Parser<'a> {
    s: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn eof(&self) -> bool {
        self.pos >= self.s.len()
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    fn at(&self, i: usize) -> Option<u8> {
        self.s.get(i).copied()
    }

    fn fail<T>(&self, msg: impl Into<String>) -> Result<T, ParseError> {
        let end = self.pos.min(self.s.len());
        let line = self.s[..end].iter().filter(|&&b| b == b'\n').count() + 1;
        Err(ParseError {
            line,
            msg: msg.into(),
        })
    }

    fn expect(&mut self, ch: u8) -> Result<(), ParseError> {
        if self.peek() != Some(ch) {
            let found = self
                .peek()
                .map(|b| (b as char).to_string())
                .unwrap_or_else(|| "end of file".into());
            return self.fail(format!("expected '{}', found '{}'", ch as char, found));
        }
        self.pos += 1;
        Ok(())
    }

    /// whitespace and comments
    fn skip(&mut self) -> Result<(), ParseError> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\r' | b'\n') => self.pos += 1,
                Some(b'-') if self.at(self.pos + 1) == Some(b'-') => {
                    self.pos += 2;
                    if let Some(level) = self.long_bracket_level() {
                        self.long_string(level)?;
                        continue;
                    }
                    while let Some(c) = self.peek() {
                        if c == b'\n' {
                            break;
                        }
                        self.pos += 1;
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    /// At `[` followed by `=`* and `[`: the level. Position unchanged.
    fn long_bracket_level(&self) -> Option<usize> {
        if self.peek() != Some(b'[') {
            return None;
        }
        let mut i = self.pos + 1;
        let mut level = 0;
        while self.at(i) == Some(b'=') {
            level += 1;
            i += 1;
        }
        (self.at(i) == Some(b'[')).then_some(level)
    }

    fn long_string(&mut self, level: usize) -> Result<Vec<u8>, ParseError> {
        self.pos += level + 2;
        if self.peek() == Some(b'\r') {
            self.pos += 1;
        }
        if self.peek() == Some(b'\n') {
            self.pos += 1;
        }
        let mut close = vec![b']'];
        close.extend(std::iter::repeat_n(b'=', level));
        close.push(b']');
        let rest = &self.s[self.pos..];
        match rest
            .windows(close.len())
            .position(|w| w == close.as_slice())
        {
            Some(end) => {
                let out = rest[..end].to_vec();
                self.pos += end + close.len();
                Ok(out)
            }
            None => self.fail("unterminated long string"),
        }
    }

    fn name(&mut self) -> Result<String, ParseError> {
        let start = self.pos;
        match self.peek() {
            Some(c) if c.is_ascii_alphabetic() || c == b'_' => self.pos += 1,
            _ => return self.fail("expected a name"),
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(String::from_utf8_lossy(&self.s[start..self.pos]).into_owned())
    }

    fn value(&mut self) -> Result<Value, ParseError> {
        self.skip()?;
        match self.peek() {
            Some(b'{') => return self.table().map(Value::Table),
            Some(b'"' | b'\'') => {
                let bytes = self.quoted()?;
                return Ok(Value::Str(String::from_utf8_lossy(&bytes).into_owned()));
            }
            Some(b'[') => {
                if let Some(level) = self.long_bracket_level() {
                    let bytes = self.long_string(level)?;
                    return Ok(Value::Str(String::from_utf8_lossy(&bytes).into_owned()));
                }
            }
            Some(c) if c == b'-' || c == b'.' || c.is_ascii_digit() => {
                return self.number().map(Value::Num)
            }
            None => return self.fail("unexpected end of file"),
            _ => {}
        }
        let word = self.name()?;
        match word.as_str() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            "nil" => Ok(Value::Nil),
            "inf" => Ok(Value::Num(f64::INFINITY)),
            "nan" => Ok(Value::Num(f64::NAN)),
            _ => self.fail(format!("unexpected '{word}'")),
        }
    }

    fn number(&mut self) -> Result<f64, ParseError> {
        let start = self.pos;
        let mut i = self.pos;
        let neg = self.at(i) == Some(b'-');
        if neg {
            i += 1;
            while matches!(self.at(i), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                i += 1;
            }
        }
        let body_start = i;

        let v = if self.at(i) == Some(b'0')
            && matches!(self.at(i + 1), Some(b'x' | b'X'))
            && self.at(i + 2).is_some_and(|c| c.is_ascii_hexdigit())
        {
            i += 2;
            let hs = i;
            while self.at(i).is_some_and(|c| c.is_ascii_hexdigit()) {
                i += 1;
            }
            let hex = std::str::from_utf8(&self.s[hs..i]).unwrap_or("0");
            u128::from_str_radix(hex, 16)
                .map(|x| x as f64)
                .unwrap_or(f64::INFINITY)
        } else if self.s[i..].starts_with(b"inf") {
            i += 3;
            f64::INFINITY
        } else if self.s[i..].starts_with(b"nan") {
            i += 3;
            f64::NAN
        } else {
            let mut digits = 0;
            while self.at(i).is_some_and(|c| c.is_ascii_digit()) {
                i += 1;
                digits += 1;
            }
            if self.at(i) == Some(b'.')
                && (digits > 0 || self.at(i + 1).is_some_and(|c| c.is_ascii_digit()))
            {
                i += 1;
                while self.at(i).is_some_and(|c| c.is_ascii_digit()) {
                    i += 1;
                    digits += 1;
                }
            }
            if digits == 0 {
                self.pos = start;
                return self.fail("bad number");
            }
            if matches!(self.at(i), Some(b'e' | b'E')) {
                let mut j = i + 1;
                if matches!(self.at(j), Some(b'+' | b'-')) {
                    j += 1;
                }
                if self.at(j).is_some_and(|c| c.is_ascii_digit()) {
                    while self.at(j).is_some_and(|c| c.is_ascii_digit()) {
                        j += 1;
                    }
                    i = j;
                }
            }
            let text = std::str::from_utf8(&self.s[body_start..i]).unwrap_or("0");
            text.parse::<f64>().unwrap_or(f64::NAN)
        };
        self.pos = i;
        Ok(if neg { -v } else { v })
    }

    fn quoted(&mut self) -> Result<Vec<u8>, ParseError> {
        let q = self.s[self.pos];
        self.pos += 1;
        let mut out = Vec::new();
        loop {
            let Some(c) = self.peek() else {
                return self.fail("unterminated string");
            };
            self.pos += 1;
            if c == q {
                return Ok(out);
            }
            if c != b'\\' {
                out.push(c);
                continue;
            }
            let Some(e) = self.peek() else {
                return self.fail("unterminated string");
            };
            self.pos += 1;
            match e {
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'r' => out.push(b'\r'),
                b'a' => out.push(0x07),
                b'b' => out.push(0x08),
                b'f' => out.push(0x0c),
                b'v' => out.push(0x0b),
                b'\n' => out.push(b'\n'),
                b'\r' => {
                    out.push(b'\n');
                    if self.peek() == Some(b'\n') {
                        self.pos += 1;
                    }
                }
                b'0'..=b'9' => {
                    let mut n = (e - b'0') as u32;
                    for _ in 0..2 {
                        match self.peek() {
                            Some(d @ b'0'..=b'9') => {
                                n = n * 10 + (d - b'0') as u32;
                                self.pos += 1;
                            }
                            _ => break,
                        }
                    }
                    out.push((n & 0xff) as u8);
                }
                other => out.push(other),
            }
        }
    }

    fn table(&mut self) -> Result<Table, ParseError> {
        self.expect(b'{')?;
        let mut t = Table::default();
        let mut array_index: i64 = 1;
        loop {
            self.skip()?;
            match self.peek() {
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                None => return self.fail("unterminated table"),
                _ => {}
            }
            if self.peek() == Some(b'[') && self.long_bracket_level().is_none() {
                self.pos += 1;
                let key = self.value()?;
                self.skip()?;
                self.expect(b']')?;
                self.skip()?;
                self.expect(b'=')?;
                let v = self.value()?;
                t.map.insert(to_key(&key), v);
            } else if self
                .peek()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
            {
                let save = self.pos;
                let word = self.name()?;
                self.skip()?;
                if self.peek() == Some(b'=') && self.at(self.pos + 1) != Some(b'=') {
                    self.pos += 1;
                    let v = self.value()?;
                    t.map.insert(Key::Str(word), v);
                } else {
                    self.pos = save;
                    let v = self.value()?;
                    t.map.insert(Key::Int(array_index), v);
                    array_index += 1;
                }
            } else {
                let v = self.value()?;
                t.map.insert(Key::Int(array_index), v);
                array_index += 1;
            }
            self.skip()?;
            if matches!(self.peek(), Some(b',' | b';')) {
                self.pos += 1;
            }
        }
        Ok(t)
    }
}

fn to_key(v: &Value) -> Key {
    match v {
        Value::Num(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.0e15 => {
            Key::Int(*n as i64)
        }
        Value::Str(s) => Key::Str(s.clone()),
        other => Key::Other(other.js_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> IndexMap<String, Value> {
        parse_saved_variables(s.as_bytes()).unwrap()
    }

    #[test]
    fn parses_wow_style_tables() {
        let g = parse(
            "\nEmporionDB = {\n[\"v\"] = 1,\n[\"items\"] = {\n[2589] = {\n[\"n\"] = \"Linen Cloth\",\n[\"q\"] = 1,\n},\n[2] = {\n},\n},\n[\"scans\"] = {\n{\n[\"id\"] = \"1-1-1\",\n[\"t\"] = 1795548554,\n[\"partial\"] = true,\n}, -- [1]\n},\n}\nOther = nil\n",
        );
        let db = g["EmporionDB"].as_table().unwrap();
        assert_eq!(db.get("v").unwrap().as_num(), Some(1.0));
        let items = db.get("items").unwrap().as_table().unwrap();
        assert!(!items.is_array());
        assert_eq!(
            items
                .js_entries()
                .iter()
                .map(|(k, _)| k.as_str())
                .collect::<Vec<_>>(),
            vec!["2", "2589"]
        );
        assert_eq!(
            items.get("2589").unwrap().get("n").unwrap().as_str(),
            Some("Linen Cloth")
        );
        let scans = db.get("scans").unwrap().as_table().unwrap();
        assert!(scans.is_array());
        assert_eq!(scans.array()[0].get("partial"), Some(&Value::Bool(true)));
        assert_eq!(g["Other"], Value::Nil);
    }

    #[test]
    fn strings_and_escapes() {
        let g = parse(
            r#"A = { "a\"b", 'it''s', "caf\195\169", "x\
y", [==[long ]] string]==], "\65\066" }"#,
        );
        let a = g["A"].as_table().unwrap().array();
        let s: Vec<&str> = a.iter().map(|v| v.as_str().unwrap_or("?")).collect();
        assert_eq!(
            s,
            vec!["a\"b", "it", "s", "café", "x\ny", "long ]] string", "AB"]
        );
    }

    #[test]
    fn numbers_and_comments() {
        let g = parse("-- header\nN = { 1, -2.5, 0x1F, 1e3, - 4, .5, inf, [\"k\"] = 3 } --[[ block\n comment ]] M = 2;");
        let n = g["N"].as_table().unwrap();
        let v: Vec<f64> = n
            .array()
            .iter()
            .map(|v| match v {
                Value::Num(x) => *x,
                _ => f64::NAN,
            })
            .collect();
        assert_eq!(&v[..6], &[1.0, -2.5, 31.0, 1000.0, -4.0, 0.5]);
        assert!(v[6].is_infinite());
        assert_eq!(n.len(), 8);
        assert!(!n.is_array());
        assert_eq!(g["M"].as_num(), Some(2.0));
    }

    #[test]
    fn invalid_utf8_is_replaced() {
        let g = parse_saved_variables(b"S = \"a\xffb\"").unwrap();
        assert_eq!(g["S"].as_str(), Some("a\u{fffd}b"));
    }

    #[test]
    fn reports_line_of_error() {
        let e = parse_saved_variables(b"A = {\n1,\n2 3 = }").unwrap_err();
        assert_eq!(e.line, 3);
    }
}
