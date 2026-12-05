//! A deliberately tiny JSON reader for top-level object fields.
//!
//! The Go SDK uses tinyjson to unmarshal the env and try-call envelopes. Doing
//! the same here would mean pulling serde, which costs far more wasm than
//! everything else in this repo combined — and artifact size is the main
//! reason to write a contract in Rust at all.
//!
//! LIMITS, by design:
//!   * reads **top-level** fields of one object only (nested objects and
//!     arrays are skipped correctly, but not descended into);
//!   * [`field_raw`] returns the raw slice, so a caller that needs a nested
//!     structure can recurse into it by calling `field_raw` again;
//!   * `\uXXXX` escapes outside the Basic Latin range are passed through as
//!     the replacement character rather than decoded from surrogate pairs.
//!
//! If a contract needs real JSON, add serde and accept the size — but prefer
//! a compact payload format instead.

use alloc::string::String;

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    i
}

/// Index just past the JSON value starting at `i`, or None if malformed.
fn skip_value(b: &[u8], i: usize) -> Option<usize> {
    let i = skip_ws(b, i);
    match *b.get(i)? {
        b'"' => skip_string(b, i),
        b'{' => skip_container(b, i, b'{', b'}'),
        b'[' => skip_container(b, i, b'[', b']'),
        _ => {
            let mut j = i;
            while j < b.len()
                && !matches!(b[j], b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
            {
                j += 1;
            }
            if j == i {
                None
            } else {
                Some(j)
            }
        }
    }
}

/// Index just past the string literal starting at `i` (which must be `"`).
fn skip_string(b: &[u8], i: usize) -> Option<usize> {
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 2,
            b'"' => return Some(j + 1),
            _ => j += 1,
        }
    }
    None
}

fn skip_container(b: &[u8], i: usize, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut j = i;
    while j < b.len() {
        match b[j] {
            b'"' => {
                j = skip_string(b, j)?;
                continue;
            }
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(j + 1);
                }
            }
            _ => {}
        }
        j += 1;
    }
    None
}

/// Decode a JSON string literal (including its quotes) into an owned String.
fn decode_string(b: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 1; // skip opening quote
    while i < b.len() {
        match b[i] {
            b'"' => break,
            b'\\' => {
                i += 1;
                let c = match b.get(i) {
                    Some(c) => *c,
                    None => break,
                };
                match c {
                    b'n' => out.push('\n'),
                    b't' => out.push('\t'),
                    b'r' => out.push('\r'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'u' => {
                        let hex = b.get(i + 1..i + 5).unwrap_or(b"");
                        let mut v: u32 = 0;
                        let mut ok = hex.len() == 4;
                        for h in hex {
                            let d = match h {
                                b'0'..=b'9' => (h - b'0') as u32,
                                b'a'..=b'f' => (h - b'a' + 10) as u32,
                                b'A'..=b'F' => (h - b'A' + 10) as u32,
                                _ => {
                                    ok = false;
                                    0
                                }
                            };
                            v = v * 16 + d;
                        }
                        out.push(if ok {
                            char::from_u32(v).unwrap_or('\u{fffd}')
                        } else {
                            '\u{fffd}'
                        });
                        i += 4;
                    }
                    other => out.push(other as char),
                }
                i += 1;
            }
            _ => {
                // Copy a whole UTF-8 sequence at once.
                let start = i;
                i += 1;
                while i < b.len() && (b[i] & 0xC0) == 0x80 {
                    i += 1;
                }
                out.push_str(core::str::from_utf8(&b[start..i]).unwrap_or("\u{fffd}"));
            }
        }
    }
    out
}

/// Raw slice of the value of top-level `key`, with surrounding whitespace
/// trimmed. Strings keep their quotes — use [`field_str`] for the decoded
/// text. Returns None if the key is absent or the JSON is malformed.
pub fn field_raw<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let b = json.as_bytes();
    let mut i = skip_ws(b, 0);
    if *b.get(i)? != b'{' {
        return None;
    }
    i += 1;
    loop {
        i = skip_ws(b, i);
        match *b.get(i)? {
            b'}' => return None,
            b',' => {
                i += 1;
                continue;
            }
            b'"' => {}
            _ => return None,
        }
        let key_end = skip_string(b, i)?;
        let found = decode_string(&b[i..key_end]);
        i = skip_ws(b, key_end);
        if *b.get(i)? != b':' {
            return None;
        }
        i = skip_ws(b, i + 1);
        let val_end = skip_value(b, i)?;
        if found == key {
            return Some(json[i..val_end].trim());
        }
        i = val_end;
    }
}

/// Decoded text of a top-level string field. Returns None if the field is
/// absent or is not a string.
pub fn field_str(json: &str, key: &str) -> Option<String> {
    let raw = field_raw(json, key)?;
    if !raw.starts_with('"') {
        return None;
    }
    Some(decode_string(raw.as_bytes()))
}

/// A top-level unsigned integer field. Accepts a bare number or a quoted one,
/// since the node renders some numeric env values as strings.
pub fn field_u64(json: &str, key: &str) -> Option<u64> {
    let raw = field_raw(json, key)?;
    let t = raw.trim_matches('"');
    t.parse::<u64>().ok()
}

/// A top-level boolean field.
pub fn field_bool(json: &str, key: &str) -> Option<bool> {
    match field_raw(json, key)?.trim_matches('"') {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}
