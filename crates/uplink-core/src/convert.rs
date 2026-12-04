//! The fixed conversion rules between Lua tables and JSON (docs/architecture.md, section 5.1).
//!
//! Lua to JSON: a table whose keys are exactly 1..n becomes an array, any other table an object
//! with string keys (an empty table becomes an empty object); integral numbers stay integers,
//! NaN and infinities become null.
//! JSON to Lua: arrays become sequences, objects `["key"] = value` tables, null is left out of
//! objects and written as `nil` in arrays. The output is a plain table literal, never code.

use crate::lua::{Table, Value};
use serde_json::{Map, Number, Value as Json};

pub fn lua_to_json(v: &Value) -> Json {
    match v {
        Value::Nil => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Num(n) => number(*n),
        Value::Str(s) => Json::String(s.clone()),
        Value::Table(t) => table_to_json(t),
    }
}

fn number(n: f64) -> Json {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.0e15 {
        Json::Number(Number::from(n as i64))
    } else {
        Number::from_f64(n).map(Json::Number).unwrap_or(Json::Null)
    }
}

fn table_to_json(t: &Table) -> Json {
    if t.is_array() {
        Json::Array(t.array().into_iter().map(lua_to_json).collect())
    } else {
        let mut m = Map::new();
        for (k, v) in t.js_entries() {
            m.insert(k, lua_to_json(v));
        }
        Json::Object(m)
    }
}

/// Deepest nesting written to Inbound.lua; deeper values are replaced by nil.
const MAX_DEPTH: usize = 40;

/// A Lua literal for a JSON value.
pub fn json_to_lua(v: &Json) -> String {
    let mut out = String::new();
    write_value(&mut out, v, 0);
    out
}

fn write_value(out: &mut String, v: &Json, depth: usize) {
    if depth > MAX_DEPTH {
        out.push_str("nil");
        return;
    }
    match v {
        Json::Null => out.push_str("nil"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Number(n) => out.push_str(&lua_number(n)),
        Json::String(s) => write_string(out, s),
        Json::Array(items) => {
            out.push('{');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_value(out, item, depth + 1);
            }
            out.push('}');
        }
        Json::Object(map) => {
            out.push('{');
            let mut first = true;
            for (k, item) in map {
                if item.is_null() {
                    continue;
                }
                if !first {
                    out.push_str(", ");
                }
                first = false;
                out.push('[');
                write_string(out, k);
                out.push_str("] = ");
                write_value(out, item, depth + 1);
            }
            out.push('}');
        }
    }
}

fn lua_number(n: &Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    if let Some(u) = n.as_u64() {
        return u.to_string();
    }
    match n.as_f64() {
        Some(f) if f.is_finite() => {
            let s = format!("{f:?}");
            s
        }
        _ => "0".into(),
    }
}

/// A double-quoted Lua string. Quotes, backslashes and control bytes are escaped; other bytes
/// (UTF-8 text) pass through as they are.
pub fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\{:03}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua::parse_saved_variables;
    use serde_json::json;

    #[test]
    fn lua_tables_become_json() {
        let g = parse_saved_variables(
            br#"X = { ["a"] = { 1, 2, 3 }, ["b"] = {}, ["c"] = { [2] = "x" }, ["d"] = 1.5, ["e"] = 7 }"#,
        )
        .unwrap();
        assert_eq!(
            lua_to_json(&g["X"]),
            json!({ "a": [1, 2, 3], "b": {}, "c": { "2": "x" }, "d": 1.5, "e": 7 })
        );
    }

    #[test]
    fn json_round_trips_through_lua() {
        let v = json!({
            "text": "a \"quoted\" \\ line\nnext\u{1}",
            "list": [1, -2, 3.25, true, "é"],
            "skip": null,
            "nested": { "k": [ { "x": 1 } ] }
        });
        let src = format!("V = {}", json_to_lua(&v));
        let back = lua_to_json(&parse_saved_variables(src.as_bytes()).unwrap()["V"]);
        let mut expected = v.clone();
        expected.as_object_mut().unwrap().remove("skip");
        assert_eq!(back, expected);
    }
}
