use std::fmt;
use std::io::Write;

use crossterm::cursor::MoveTo;
use crossterm::queue;
use crossterm::style::{Colors, Print, ResetColor, SetColors};
use crossterm::terminal::{Clear, ClearType};
use unicode_segmentation::UnicodeSegmentation;

use crate::ui::status::StatusContext;
use crate::ui::{Ui, glyph_width};

/// Content displayed on the bottom line of the pager.
pub enum BarContent<'a> {
  Status(&'a StatusContext<'a>),
  Message(&'a str),
  // for stuff that isnt a static str
  Fmt(fmt::Arguments<'a>),
}

/// Clamps text to a display-column width, replaces controls, and pads spaces.
struct PaddedLine<'a> {
  text: &'a str,
  width: usize,
}

impl<'a> PaddedLine<'a> {
  const fn new(text: &'a str, width: usize) -> Self {
    Self { text, width }
  }
}

impl fmt::Display for PaddedLine<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut used = 0usize;

    for grapheme in self.text.graphemes(true) {
      let control = grapheme.chars().any(char::is_control);
      let glyph_width = glyph_width(grapheme);
      if used + glyph_width > self.width {
        break;
      }
      if control {
        f.write_str(" ")?;
      } else {
        f.write_str(grapheme)?;
      }
      used += glyph_width;
    }

    for _ in used..self.width {
      f.write_str(" ")?;
    }
    Ok(())
  }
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
    buf: &mut String,
  ) -> anyhow::Result<()> {
    buf.clear();
    match content {
      BarContent::Status(ctx) => self.status.render(ctx, buf)?,
      BarContent::Message(msg) => buf.push_str(msg),
      BarContent::Fmt(args) => fmt::Write::write_fmt(&mut *buf, *args)?,
    }
    queue!(
      out,
      MoveTo(0, row),
      Clear(ClearType::CurrentLine),
      SetColors(Colors::new(self.theme.status_fg, self.theme.status_bg)),
      Print(PaddedLine::new(buf, width)),
      ResetColor
    )?;
    Ok(())
  }
}
