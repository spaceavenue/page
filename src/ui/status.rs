use std::fmt::{self, Display, Formatter, Write as _};

use crossterm::style::Attribute;

use crate::text::{Reader, Style};
use crate::ui::theme::parse_color;

const DEFAULT_LEFT: &str = " {#bold}{filename}{#fg=dark_green}{ follow}{ filter}{#}";

const DEFAULT_RIGHT: &str =
  " {#fg=dark_yellow,bold}{notice }{#}{state }{lines}{plus} lines {percent}% ";

/// Values available to the status-bar template.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusContext<'a> {
  pub filename: &'a str,
  pub lines: usize,
  pub percent: usize,
  pub reading: bool,
  pub follow: &'a str,
  pub filter: bool,
  pub notice: &'a str,
}

impl<'a> StatusContext<'a> {
  #[must_use]
  pub const fn new(
    filename: &'a str,
    lines: usize,
    percent: usize,
    reading: bool,
    follow: &'a str,
    filter: bool,
    notice: &'a str,
  ) -> Self {
    Self {
      filename,
      lines,
      percent,
      reading,
      follow,
      filter,
      notice,
    }
  }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusLine {
  pub text: String,
  pub runs: Vec<(usize, Style)>,
  pub split: Option<usize>,
}

impl StatusLine {
  pub fn clear(&mut self) {
    self.text.clear();
    self.runs.clear();
    self.split = None;
  }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
  Literal(Box<str>),
  Token {
    kind: TokenKind,
    spec: FormatSpec,
    prefix: usize,
    suffix: usize,
  },
  Style(Style),
}

/// Compiled status-bar template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusTemplate {
  left: Vec<Piece>,
  right: Vec<Piece>,
}

macro_rules! define_tokens {
  (($ctx:ident) => {
   $($variant:ident => $name:literal => $value:expr),* $(,)?
  }) => {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TokenKind {
      $($variant,)*
    }
    impl TokenKind {
      fn parse(name: &str) -> Option<Self> {
        match name {
          $($name => Some(Self::$variant),)*
          _ => None
        }
      }
      fn value<'a>(self, $ctx: &StatusContext<'a>) -> Value<'a> {
        match self {
          $(Self::$variant => Value::from($value),)*
        }
      }
    }
  };
}

define_tokens! {
  (ctx) => {
    Filename => "filename" => ctx.filename,
    Lines => "lines" =>  ctx.lines,
    Plus => "plus" => if ctx.reading {"+"} else {""},
    Percent => "percent" =>  ctx.percent,
    State => "state" => if ctx.reading {"[reading...]"} else {""},
    Follow => "follow" => ctx.follow,
    Filter => "filter" => if ctx.filter {"[filtered]"} else {""},
    Notice => "notice" => ctx.notice,
  }
}

#[derive(Clone, Copy, Debug)]
enum Value<'a> {
  Text(&'a str),
  Number(usize),
}

impl<'a> From<&'a str> for Value<'a> {
  fn from(value: &'a str) -> Self {
    Self::Text(value)
  }
}

impl From<usize> for Value<'_> {
  fn from(value: usize) -> Self {
    Self::Number(value)
  }
}

impl Value<'_> {
  const fn is_count(self) -> bool {
    matches!(self, Self::Number(_))
  }

  fn width(self) -> usize {
    match self {
      Self::Text(text) => super::display_width(text),
      Self::Number(number) => count_digits(number),
    }
  }

  fn write(self, out: &mut String) -> fmt::Result {
    match self {
      Self::Text(text) => {
        out.push_str(text);
        Ok(())
      },
      Self::Number(number) => write!(out, "{number}"),
    }
  }
}

/// Formatting applied to one token.
///
/// Only alignment is supported for now. `width` is the minimum number of display columns; values
/// wider than the width are not truncated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct FormatSpec {
  align: Option<Align>,
  width: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Align {
  Left,
  Right,
  Center,
}

impl Align {
  const fn parse(ch: char) -> Option<Self> {
    match ch {
      '<' => Some(Self::Left),
      '>' => Some(Self::Right),
      '^' => Some(Self::Center),
      _ => None,
    }
  }
}

/// An error produced while compiling a status template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusError {
  offset: usize,
  message: String,
}

impl StatusError {
  fn new(offset: usize, message: impl Into<String>) -> Self {
    Self {
      offset,
      message: message.into(),
    }
  }

  /// Byte offset in the template where the error starts.
  #[must_use]
  pub const fn offset(&self) -> usize {
    self.offset
  }

  /// Human-readable error message.
  #[must_use]
  pub fn message(&self) -> &str {
    &self.message
  }
}

impl Display for StatusError {
  fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
    write!(f, "{} at byte {}", self.message(), self.offset())
  }
}

impl std::error::Error for StatusError {}

impl Default for StatusTemplate {
  fn default() -> Self {
    Self {
      left: Self::compile(DEFAULT_LEFT).unwrap_or_else(|e| unreachable!("got {e}")),
      right: Self::compile(DEFAULT_RIGHT).unwrap_or_else(|e| unreachable!("got {e}")),
    }
  }
}

fn err<T>(offset: usize, msg: &str) -> Result<T, StatusError> {
  Err(StatusError::new(offset, msg))
}

impl StatusTemplate {
  /// Compile the left side of the status template.
  ///
  /// # Errors
  ///
  /// Returns [`StatusError`] for an unknown token, an unclosed `{`, a lone `}`, an invalid format
  /// spec, or a control character in literal text.
  pub fn set_left(&mut self, source: &str) -> Result<(), StatusError> {
    self.left = Self::compile(source)?;
    Ok(())
  }

  /// Compile the right side of the status template.
  ///
  /// # Errors
  ///
  /// Returns [`StatusError`] for an unknown token, an unclosed `{`, a lone `}`, an invalid format
  /// spec, or a control character in literal text.
  pub fn set_right(&mut self, source: &str) -> Result<(), StatusError> {
    self.right = Self::compile(source)?;
    Ok(())
  }

  /// Compile a status template side into literal and token pieces.
  ///
  /// # Errors
  ///
  /// Returns [`StatusError`] for an unknown token, an unclosed `{`, a lone `}`, an invalid format
  /// spec, or a control character in literal text.
  fn compile(source: &str) -> Result<Vec<Piece>, StatusError> {
    let mut pieces = Vec::new();
    let mut literal = String::new();
    let mut reader = Reader::new(source);

    let offset_of = |reader: &Reader<'_>| source.len() - reader.remaining().len();

    while !reader.remaining().is_empty() {
      let chunk = reader.read_while(|ch| ch != '{' && ch != '}' && !ch.is_control());
      literal.push_str(chunk);

      let Some(ch) = reader.peek() else {
        break;
      };

      let offset = offset_of(&reader);
      match ch {
        '{' => {
          reader.bump();
          if reader.eat('{') {
            literal.push('{');
            continue;
          }

          flush_literal(&mut pieces, &mut literal);
          let start = offset_of(&reader);

          let body = reader.read_while(|ch| ch != '{' && ch != '}');

          if reader.peek() == Some('{') {
            return err(offset_of(&reader), "nested `{` in token");
          }

          if !reader.eat('}') {
            return err(offset, "unclosed `{}`");
          }

          let trimmed = body.trim_start_matches(' ');
          let prefix = body.len() - trimmed.len();
          let inner = trimmed.trim_end_matches(' ');
          let suffix = trimmed.len() - inner.len();

          if let Some(tag) = inner.strip_prefix('#') {
            pieces.push(Piece::Style(parse_style(tag, start + prefix)?));
            continue;
          }

          let (name, spec) = inner
            .split_once(':')
            .map_or((inner, None), |(name, spec)| (name, Some(spec)));

          if name.is_empty() {
            return err(start + prefix, "empty token name");
          }

          let Some(kind) = TokenKind::parse(name) else {
            return err(start + prefix, &format!("unknown token `{name}`"));
          };

          let spec = match spec {
            Some(spec) => parse_spec(spec, start + prefix + name.len() + 1)?,
            None => FormatSpec::default(),
          };
          pieces.push(Piece::Token {
            kind,
            spec,
            prefix,
            suffix,
          });
        },
        '}' => {
          reader.bump();
          if reader.eat('}') {
            literal.push('}');
          } else {
            return err(offset, "unexpected `}`");
          }
        },
        ch if ch.is_control() => {
          return err(offset, "control character in literal text");
        },
        _ => return err(offset_of(&reader), "unknown symbol reached, somehow."),
      }
    }

    flush_literal(&mut pieces, &mut literal);
    Ok(pieces)
  }

  /// Render this template into `out`.
  ///
  /// # Errors
  ///
  /// Returns a formatting error if writing to `out` fails. Writing to a `String` cannot fail in
  /// practice.
  pub fn render(&self, context: &StatusContext<'_>, out: &mut StatusLine) -> fmt::Result {
    render_pieces(out, context, &self.left)?;
    let split = out.text.len();
    out.split = Some(split);
    out.runs.push((split, Style::default()));
    render_pieces(out, context, &self.right)?;
    Ok(())
  }
}

fn render_pieces(
  out: &mut StatusLine,
  context: &StatusContext<'_>,
  pieces: &[Piece],
) -> fmt::Result {
  for piece in pieces {
    match piece {
      Piece::Literal(text) => out.text.push_str(text),
      Piece::Token {
        kind,
        spec,
        prefix,
        suffix,
      } => {
        let value = kind.value(context);
        if matches!(value, Value::Text("")) {
          continue;
        }
        out.text.extend(std::iter::repeat_n(' ', *prefix));
        write_value(&mut out.text, value, *spec)?;
        out.text.extend(std::iter::repeat_n(' ', *suffix));
      },
      Piece::Style(style) => out.runs.push((out.text.len(), *style)),
    }
  }
  Ok(())
}

fn flush_literal(pieces: &mut Vec<Piece>, literal: &mut String) {
  if literal.is_empty() {
    return;
  }
  pieces.push(Piece::Literal(std::mem::take(literal).into_boxed_str()));
}

/// Parse the part of a style tag after `#`, such as `fg=red,bold`. An empty tag is the default
/// style so `{#}` ends the previous one.
fn parse_style(tag: &str, offset: usize) -> Result<Style, StatusError> {
  let mut style = Style::default();

  for part in tag
    .split(',')
    .map(str::trim)
    .filter(|part| !part.is_empty())
  {
    if let Some((key, name)) = part.split_once('=') {
      let slot = match key {
        "fg" => &mut style.fg,
        "bg" => &mut style.bg,
        _ => return err(offset, &format!("unknown style key `{key}`")),
      };
      let Some(color) = parse_color(name) else {
        return err(offset, &format!("unknown color `{name}`"));
      };
      *slot = Some(color);
    } else {
      style.attrs.set(match part {
        "bold" => Attribute::Bold,
        "dim" => Attribute::Dim,
        "italic" => Attribute::Italic,
        "underline" => Attribute::Underlined,
        _ => return err(offset, &format!("unknown style attribute `{part}`")),
      });
    }
  }

  Ok(style)
}

fn parse_spec(spec: &str, offset: usize) -> Result<FormatSpec, StatusError> {
  if spec.is_empty() {
    return Ok(FormatSpec::default());
  }

  let mut chars = spec.chars();
  let align = chars.next().and_then(Align::parse);
  let rest = if align.is_some() {
    chars.as_str()
  } else {
    spec
  };

  if rest.is_empty() {
    return Ok(FormatSpec { align, width: None });
  }

  if !rest.bytes().all(|byte| byte.is_ascii_digit()) {
    return err(offset, "invalid format spec");
  }

  let Ok(width) = rest.parse() else {
    return err(offset, "format width is too large");
  };

  if width == 0 {
    return err(offset, "format width must be positive");
  }

  Ok(FormatSpec {
    align,
    width: Some(width),
  })
}

fn write_value(out: &mut String, value: Value<'_>, spec: FormatSpec) -> fmt::Result {
  let width = value.width();
  let default_align = if value.is_count() {
    Align::Right
  } else {
    Align::Left
  };
  let align = spec.align.unwrap_or(default_align);
  let pad = spec.width.unwrap_or(0).saturating_sub(width);
  let (left, right) = match align {
    Align::Left => (0, pad),
    Align::Right => (pad, 0),
    Align::Center => (pad / 2, pad - pad / 2),
  };
  out.extend(std::iter::repeat_n(' ', left));
  value.write(out)?;
  out.extend(std::iter::repeat_n(' ', right));
  Ok(())
}

fn count_digits(number: usize) -> usize {
  number
    .checked_ilog10()
    .and_then(|digits| usize::try_from(digits).ok())
    .map_or(1, |d| d + 1)
}

#[cfg(test)]
mod tests {

  #![allow(clippy::literal_string_with_formatting_args)] // status templates are not Rust format strings

  use super::*;
  use crate::ui::status::{StatusContext, StatusLine};

  fn context(reading: bool) -> StatusContext<'static> {
    StatusContext {
      filename: "file.txt",
      lines: 123,
      percent: 42,
      reading,
      follow: "",
      filter: false,
      notice: "",
    }
  }

  fn render(status: &StatusTemplate, context: &StatusContext<'_>) -> StatusLine {
    let mut out = StatusLine::default();
    assert!(status.render(context, &mut out).is_ok());
    out
  }

  fn compiled(left: &str, right: &str) -> StatusTemplate {
    let mut res = StatusTemplate::default();
    assert!(
      res.set_left(left).is_ok(),
      "left template should compile: {left}"
    );
    assert!(
      res.set_right(right).is_ok(),
      "right template should compile: {right}"
    );
    res
  }

  #[test]
  fn default_status_template_matches() {
    let status = StatusTemplate::default();
    // the text left and right of the split
    let expect = |context: &StatusContext<'_>, left: &str, right: &str| {
      let out = render(&status, context);
      let halves = out.split.and_then(|at| out.text.split_at_checked(at));
      assert_eq!(halves, Some((left, right)));
    };

    expect(&context(false), " file.txt", " 123 lines 42% ");
    expect(&context(true), " file.txt", " [reading...] 123+ lines 42% ");

    let paused = StatusContext {
      follow: "[paused]",
      ..context(false)
    };
    expect(&paused, " file.txt [paused]", " 123 lines 42% ");

    let noticed = StatusContext {
      notice: "[search]: wrapped around document",
      ..context(false)
    };
    expect(
      &noticed,
      " file.txt",
      " [search]: wrapped around document 123 lines 42% ",
    );
  }

  #[test]
  fn unknown_and_unclosed_tokens_are_rejected() {
    for source in ["{filename} {unknown}", "{filename", "{}", "a\nb"] {
      assert!(StatusTemplate::compile(source).is_err());
    }
  }

  #[test]
  fn escaped_braces_are_literal() {
    let source = "{{filename}} {filename}";
    let status = compiled(source, "");
    assert_eq!(render(&status, &context(false)).text, "{filename} file.txt");
  }

  #[test]
  fn alignment_pads_values() {
    let source = "{percent:>4}|{percent:<4}|{percent:^4}|{percent:4}";
    let status = compiled(source, "");
    assert_eq!(render(&status, &context(false)).text, "  42|42  | 42 |  42");
  }

  #[test]
  fn text_defaults_left_and_counts_default_right() {
    let source = "{filename:10}|{percent:4}";
    let status = compiled(source, "");
    assert_eq!(render(&status, &context(false)).text, "file.txt  |  42");
  }

  #[test]
  fn invalid_format_specs_are_rejected() {
    for source in ["{percent:>0}", "{percent:x}", "{percent:>>4}"] {
      assert!(StatusTemplate::compile(source).is_err());
    }
  }

  #[test]
  fn token_like_filename_not_expanded() {
    let source = "{filename}";
    let filename = "{percent}";
    let status = compiled(source, "");
    let context = StatusContext {
      filename,
      ..StatusContext::default()
    };
    assert_eq!(render(&status, &context).text, "{percent}");
  }
}
