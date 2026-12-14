//! Just enough JSON to be honest about it: string quoting + a tiny pretty writer.
//!
//! The bridge emits JSON for the HTML control plane to `fetch`, so the syntax has
//! to be exact. Rather than take a serde dependency on a 2-minute build, this
//! escapes the five characters that matter and refuses to do anything clever.

/// Quote and escape a string as a JSON literal.
pub fn q(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// A float that JSON can read. `NaN` and infinities become `null`, because a
/// `NaN` in a JSON document is a lie the parser will believe.
pub fn n(v: f64) -> String {
    if v.is_finite() { format!("{v:.6}") } else { "null".into() }
}

/// Join key/value fragments into an object.
pub fn obj(fields: &[(&str, String)]) -> String {
    let body = fields
        .iter()
        .map(|(k, v)| format!("{}:{}", q(k), v))
        .collect::<Vec<_>>()
        .join(",");
    format!("{{{body}}}")
}

/// Join pre-rendered values into an array.
pub fn arr(items: &[String]) -> String {
    format!("[{}]", items.join(","))
}
