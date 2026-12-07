use std::fs::File;
use std::io::ErrorKind::BrokenPipe;
use std::io::{self, Result, Write};

use crate::buffer::{Buffer, Input};
use crate::config::options::Options;
use crate::pager::render_gutter;
use crate::text::{ParsedLine, WrapMode};
use crate::ui::viewport::Viewport;

pub fn passthrough(input: &Input, out: &mut impl Write) -> Result<()> {
  let res = match input {
    Input::Stdin => io::copy(&mut io::stdin().lock(), out),
    Input::Path(path_buf) => {
      let mut file = File::open(path_buf)?;
      io::copy(&mut file, out)
    },
  };
  match res {
    Ok(_) => Ok(()),
    Err(e) if e.kind() == BrokenPipe => Ok(()),
    Err(e) => Err(e),
  }
}

pub fn fits(buffer: &mut Buffer, opts: &Options, viewport: Viewport) -> bool {
  let body_height = viewport.body_height();

  buffer.index_till_line(body_height);
  if !buffer.is_fully_indexed() || buffer.line_count() > body_height {
    return false;
  }
  if opts.wrap == WrapMode::None {
    return true;
  }
  let gutter = viewport.gutter_width(opts.line_numbers, buffer.line_count());
  let width = viewport.content_width(gutter);
  let mut parse_buf = ParsedLine::default();
  let mut acc = 0usize;
  for line in 0..buffer.line_count() {
    let raw = buffer.line_bytes(line).unwrap_or_default();
    parse_buf.parse(raw, opts.ansi, opts.tab_width);
    acc += parse_buf.count_rows(width, opts.wrap);
    if acc > body_height {
      return false;
    }
  }
  true
}
/// Print all of `buffer` to `out`, without entering the alternate terminal screen.
///
/// # Errors
///
/// Returns an error if writing to `out` fails.
#[allow(clippy::similar_names)]
pub fn print_screen(
  buffer: &Buffer,
  opts: &Options,
  viewport: Viewport,
  out: &mut impl Write,
) -> anyhow::Result<()> {
  let gutter = viewport.gutter_width(opts.line_numbers, buffer.line_count());
  let width = viewport.content_width(gutter);
  let gutter_fg = opts.ui.theme.gutter_fg;
  let gutter_bg = opts.ui.theme.gutter_bg;
  let mut parse_buf = ParsedLine::default();

  for line in 0..buffer.line_count() {
    let Some(raw) = buffer.line_bytes(line) else {
      break;
    };
    parse_buf.parse(raw, opts.ansi, opts.tab_width);

    if opts.wrap == WrapMode::None {
      render_gutter(out, line, true, gutter, gutter_fg, gutter_bg)?;
      parse_buf.render_range(out, 0..parse_buf.text().len(), &[])?;
      writeln!(out)?;
    } else {
      for (index, row) in parse_buf.rows(width, opts.wrap).enumerate() {
        render_gutter(out, line, index == 0, gutter, gutter_fg, gutter_bg)?;
        parse_buf.render_range(out, row, &[])?;
        writeln!(out)?;
      }
    }
  }

  out.flush()?;
  Ok(())
}
