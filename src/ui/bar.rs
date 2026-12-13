use std::io::{self, Write};
use std::ops::Range;
use std::{fmt, iter};

use crossterm::cursor::MoveTo;
use crossterm::queue;
use crossterm::style::{Attribute, SetAttribute};
use crossterm::terminal::{Clear, ClearType};
use unicode_segmentation::UnicodeSegmentation;

use crate::text::{Style, apply_style};
use crate::ui::status::{StatusContext, StatusLine};
use crate::ui::{Ui, display_width, glyph_width};

/// Content displayed on the bottom line of the pager.
pub enum BarContent<'a> {
  Status(&'a StatusContext<'a>),
  Message(&'a str),
  // for stuff that isnt a static str
  Fmt(fmt::Arguments<'a>),
}

impl Ui {
  /// Render a formatted bottom bar to `out` at `row`, clamped to `width` columns.
  ///
  /// # Errors
  ///
  /// Returns an error if writing to `out` fails.
  pub fn render_bar(
    &self,
    out: &mut impl Write,
    row: u16,
    width: usize,
    content: &BarContent<'_>,
    buf: &mut StatusLine,
  ) -> anyhow::Result<()> {
    buf.clear();
    match content {
      BarContent::Status(ctx) => self.status.render(ctx, buf)?,
      BarContent::Message(msg) => buf.text.push_str(msg),
      BarContent::Fmt(args) => fmt::Write::write_fmt(&mut buf.text, *args)?,
    }

    let split = buf.split.unwrap_or(buf.text.len());
    let right = buf.text.get(split..).unwrap_or_default();
    let right_width = display_width(right).min(width);
    let left_width = width.saturating_sub(right_width);
    let base = Style {
      fg: Some(self.theme.status_fg),
      bg: Some(self.theme.status_bg),
      ..Style::default()
    };

    queue!(out, MoveTo(0, row), Clear(ClearType::CurrentLine))?;
    draw(out, buf, base, 0..split, left_width)?;
    draw(out, buf, base, split..buf.text.len(), right_width)?;
    queue!(out, SetAttribute(Attribute::Reset))?;
    Ok(())
  }
}

/// Draw the `range` of `buf.text` into exactly `width` columns, styled by `buf.runs` over `base`.
/// Text that does not fit is cut off, and unused columns are filled in `base`.
fn draw(
  out: &mut impl Write,
  buf: &StatusLine,
  base: Style,
  range: Range<usize>,
  width: usize,
) -> anyhow::Result<()> {
  // A style opened before the range is still in effect at its start.
  let first = buf.runs.partition_point(|&(at, _)| at <= range.start);
  let mut style = buf
    .runs
    .get(..first)
    .and_then(<[_]>::last)
    .map_or_else(Style::default, |&(_, style)| style);
  let mut pos = range.start;
  let mut columns = width;

  // Each later run ends the segment before it, and the end of the range ends the last one.
  let end_of_range = (range.end, Style::default());
  let ends = buf
    .runs
    .iter()
    .skip(first)
    .take_while(|&&(at, _)| at < range.end)
    .chain(iter::once(&end_of_range));

  for &(end, next) in ends {
    let segment = buf.text.get(pos..end).unwrap_or_default();
    if !segment.is_empty() {
      apply_style(out, base.overlay(style))?;
      let (used, fit) = write_clipped(out, segment, columns)?;
      columns -= used;
      if !fit {
        break;
      }
    }
    (pos, style) = (end, next);
  }

  apply_style(out, base)?;
  write!(out, "{:columns$}", "")?;
  Ok(())
}

/// Write as much of `text` as fits in `max` columns, with control characters shown as spaces.
/// Returns the columns used and whether all of `text` fit.
fn write_clipped(out: &mut impl Write, text: &str, max: usize) -> io::Result<(usize, bool)> {
  let mut used = 0;
  for grapheme in text.graphemes(true) {
    let width = glyph_width(grapheme);
    if used + width > max {
      return Ok((used, false));
    }
    let shown = if grapheme.chars().any(char::is_control) {
      " "
    } else {
      grapheme
    };
    out.write_all(shown.as_bytes())?;
    used += width;
  }
  Ok((used, true))
}
