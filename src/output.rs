use std::fs::File;
use std::io::ErrorKind::BrokenPipe;
use std::io::{self, Result, Write};

use crate::buffer::{Buffer, Input};
use crate::config::Options;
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
  let gutter = viewport.gutter_width(opts.line_numbers, buffer.line_count());
  let width = viewport.content_width(gutter);
  let mut parse_buf = ParsedLine::default();
  let mut acc = 0usize;
  for line in 0..buffer.line_count() {
    let raw = buffer.line_bytes(line).unwrap_or_default();
    parse_buf.parse(raw, opts.ansi, opts.tab_width);
    if opts.wrap == WrapMode::None && parse_buf.display_width() > width {
      return false;
    }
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

#[cfg(test)]
mod tests {
  use super::*;

  /// No status bar, so the body is exactly `height` rows.
  const fn screen(width: usize, height: usize) -> Viewport {
    Viewport::new(width, height, false)
  }

  fn options(wrap: WrapMode, line_numbers: bool) -> Options {
    Options {
      wrap,
      line_numbers,
      ..Options::default()
    }
  }

  fn check(doc: &str, opts: &Options, viewport: Viewport) -> bool {
    fits(&mut Buffer::from_bytes(doc.as_bytes()), opts, viewport)
  }

  fn printed_rows(doc: &str, opts: &Options, viewport: Viewport) -> usize {
    let mut buffer = Buffer::from_bytes(doc.as_bytes());
    buffer.index_till_line(usize::MAX);
    let mut out = Vec::new();
    print_screen(&buffer, opts, viewport, &mut out).unwrap();
    String::from_utf8_lossy(&out).lines().count()
  }

  #[test]
  fn chopped_width_is_measured_in_columns() {
    let opts = options(WrapMode::None, false);
    let view = screen(10, 5);
    // five wide glyphs: 15 bytes, 10 columns
    assert!(check("日本語日本\n", &opts, view));
    assert!(!check("short\n日本語日本a\n", &opts, view));
    // escape sequences take no columns, a tab expands to 8
    assert!(check("\x1b[31m0123456789\x1b[0m\n", &opts, view));
    assert!(!check("\tabc\n", &opts, view));
  }

  #[test]
  fn gutter_narrows_the_content_width() {
    // the gutter takes 4 of 10 columns, leaving 6
    let view = screen(10, 2);
    assert!(check("012345\n", &options(WrapMode::None, true), view));
    assert!(!check("0123456\n", &options(WrapMode::None, true), view));
    // two lines which only need two rows each once the gutter is there
    let doc = "0123456\n0123456\n";
    assert!(check(doc, &options(WrapMode::Hard, false), view));
    assert!(!check(doc, &options(WrapMode::Hard, true), view));
  }

  #[test]
  fn only_the_first_row_of_a_line_is_numbered() {
    let opts = options(WrapMode::Hard, true);
    let theme = opts.ui.theme;

    let mut buffer = Buffer::from_bytes(b"0123456789\n");
    buffer.index_till_line(usize::MAX);
    let mut out = Vec::new();
    print_screen(&buffer, &opts, screen(10, 5), &mut out).unwrap();

    let mut expected = Vec::new();
    for (first_row, text) in [(true, "012345"), (false, "6789")] {
      render_gutter(
        &mut expected,
        0,
        first_row,
        4,
        theme.gutter_fg,
        theme.gutter_bg,
      )
      .unwrap();
      writeln!(expected, "{text}").unwrap();
    }
    assert_eq!(out, expected);
  }

  #[test]
  fn printed_rows_match_what_fits_counted() {
    let doc = "short\n\nhello wide world of pagers\n日本語日本語日本語\n\tindented\n";
    for wrap in [WrapMode::Soft, WrapMode::Hard] {
      for line_numbers in [false, true] {
        let opts = options(wrap, line_numbers);
        let rows = printed_rows(doc, &opts, screen(10, 100));
        assert!(
          check(doc, &opts, screen(10, rows)),
          "{wrap:?} {line_numbers}"
        );
        assert!(
          !check(doc, &opts, screen(10, rows - 1)),
          "{wrap:?} {line_numbers}"
        );
      }
    }
  }
}
