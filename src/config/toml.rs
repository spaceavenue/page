use std::collections::{BTreeMap, btree_map};
use std::error::Error;
use std::fmt::Display;

/// A TOML table entry.
#[derive(Debug, PartialEq)]
pub struct Entry {
  pub line: usize,
  pub value: Value,
}

impl Entry {
  const fn new(line: usize, value: Value) -> Self {
    Self { line, value }
  }
}

/// A TOML table.
pub type Table = BTreeMap<String, Entry>;

/// A TOML value.
#[derive(Debug, PartialEq)]
pub enum Value {
  Str(String),
  Bool(bool),
  Int(i64),
  Array(Vec<Self>),
}

impl Value {
  /// Get the TOML value as an int
  pub const fn num(&self) -> Option<i64> {
    match self {
      Self::Int(num) => Some(*num),
      _ => None,
    }
  }
  /// Get the TOML value as a string
  pub fn str(&self) -> Option<&str> {
    match self {
      Self::Str(string) => Some(string),
      _ => None,
    }
  }
  /// Get the TOML value as a boolean
  pub const fn boolean(&self) -> Option<bool> {
    match self {
      Self::Bool(boolean) => Some(*boolean),
      _ => None,
    }
  }
  /// Get the TOML value as an array
  // currently nothing calls this
  #[allow(dead_code)]
  pub const fn array(&self) -> Option<&Vec<Self>> {
    match self {
      Self::Array(array) => Some(array),
      _ => None,
    }
  }
}

/// The error message when failing to parse a TOML string.
#[derive(Clone, Debug)]
pub struct TomlError {
  pub line: usize,
  pub msg: String,
}

impl Display for TomlError {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "line {}: {}", self.line, self.msg)
  }
}

impl Error for TomlError {}

/// Parse TOML data.
pub fn parse(data: &str) -> Result<Table, TomlError> {
  let mut table = Table::new();
  let mut section = String::new();
  for (idx, raw) in data.lines().enumerate() {
    let line_no = idx + 1;
    let at = |msg: String| TomlError { line: line_no, msg };

    let line = raw.trim();
    if line.is_empty() || line.starts_with('#') {
      continue;
    }
    if let Some(rest) = line.strip_prefix('[') {
      section = parse_section(rest).map_err(at)?;
    } else {
      let (key, value) = parse_key_value(line).map_err(at)?;
      let full_key = if section.is_empty() {
        key
      } else {
        format!("{section}.{key}")
      };
      match table.entry(full_key) {
        btree_map::Entry::Vacant(v) => v.insert(Entry::new(line_no, value)),
        btree_map::Entry::Occupied(o) => {
          return Err(TomlError {
            line: line_no,
            msg: format!("`{}` already set on line {}", o.key(), o.get().line),
          });
        },
      };
    }
  }
  Ok(table)
}

fn valid_key(k: &str) -> bool {
  !k.is_empty()
    && k
      .chars()
      .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn parse_section(s: &str) -> Result<String, String> {
  let (name, rest) = s.split_once(']').ok_or("not a section")?;
  let name = name.trim();
  if name.split('.').all(valid_key) && at_end(rest) {
    return Ok(name.into());
  }
  Err("bad section name".into())
}

fn parse_key_value(s: &str) -> Result<(String, Value), String> {
  let Some((k, v)) = s.split_once('=') else {
    return Err("could not find '='".into());
  };
  let (key, val) = (k.trim(), v.trim());
  if key.is_empty() || val.is_empty() {
    return Err("key or val is empty".into());
  }
  if !valid_key(key) {
    return Err(format!("invalid key `{key}`"));
  }
  let (val, rest) = parse_value(val)?;
  if !at_end(rest) {
    return Err("unexpected text after value".into());
  }
  Ok((key.into(), val))
}

fn parse_value(s: &str) -> Result<(Value, &str), String> {
  let Some(c) = s.chars().next() else {
    return Err("empty value".into());
  };

  match c {
    '\'' => parse_literal(s),
    '"' => parse_str(s),
    '[' => parse_array(s),
    _ => {
      let end = s
        .find(|c: char| c.is_whitespace() || matches!(c, ',' | ']' | '#'))
        .unwrap_or(s.len());
      let (tok, rest) = s.split_at_checked(end).unwrap_or((s, ""));
      match tok {
        "true" => return Ok((Value::Bool(true), rest)),
        "false" => return Ok((Value::Bool(false), rest)),
        _ => {
          if let Ok(num) = tok.parse::<i64>() {
            return Ok((Value::Int(num), rest));
          }
        },
      }
      Err("could not parse value".into())
    },
  }
}

fn parse_array(s: &str) -> Result<(Value, &str), String> {
  let mut body = s.strip_prefix('[').ok_or("not an array")?;
  let mut out = Vec::new();
  loop {
    body = body.trim_start();
    if body.is_empty() {
      return Err("unterminated array".into());
    }
    if let Some(after) = body.strip_prefix(']') {
      return Ok((Value::Array(out), after));
    }
    let (val, rest) = parse_value(body)?;
    out.push(val);
    body = rest.trim_start();
    if body.is_empty() {
      return Err("unterminated array".into());
    }
    if let Some(after) = body.strip_prefix(',') {
      body = after;
    } else if !body.starts_with(']') {
      return Err("expected ',' or ']'".into());
    }
  }
}

fn parse_literal(s: &str) -> Result<(Value, &str), String> {
  let body = s.strip_prefix('\'').ok_or("not a literal")?;
  let it = body.char_indices();
  let mut out = String::new();
  for (i, c) in it {
    match c {
      '\'' => return Ok((Value::Str(out), body.get(i + 1..).unwrap_or(""))),
      c => out.push(c),
    }
  }

  Err("unterminated literal".into())
}

fn parse_str(s: &str) -> Result<(Value, &str), String> {
  let body = s.strip_prefix('"').ok_or("not a string")?;
  let mut it = body.char_indices();
  let mut out = String::new();
  while let Some((i, c)) = it.next() {
    match c {
      '"' => return Ok((Value::Str(out), body.get(i + 1..).unwrap_or(""))),
      '\\' => match it.next() {
        Some((_, '\\')) => out.push('\\'),
        Some((_, '"')) => out.push('"'),
        Some((_, 'n')) => out.push('\n'),
        Some((_, 't')) => out.push('\t'),
        Some((_, 'r')) => out.push('\r'),
        _ => return Err("bad escape".into()),
      },
      c => out.push(c),
    }
  }

  Err("unterminated string".into())
}

fn at_end(rest: &str) -> bool {
  let rest = rest.trim();
  rest.is_empty() || rest.starts_with('#')
}
