use std::io;

use crossterm::cursor::{MoveTo, SetCursorStyle};
use crossterm::queue;
use crossterm::style::{
  Attributes, Color, Colors, Print, ResetColor, SetBackgroundColor, SetColors, SetForegroundColor,
};
use crossterm::terminal::{Clear, ClearType};

use super::mode::Mode;
use super::prompt::PromptKind;
use super::{HELP, Pager};
use crate::search::SearchError;
use crate::text::ansi::Style;
use crate::text::{Highlight, WrapMode};
use crate::ui::bar::BarContent;
use crate::ui::display_width;
use crate::ui::status::StatusContext;

const SPACE_LEN: usize = 5;

impl Pager {
  /// Render the current frame to `out`.
  ///
  /// # Errors
  ///
  /// Returns an error if output fails or a coordinate cannot be represented as a `u16`.
  pub fn render(&mut self, out: &mut impl io::Write) -> anyhow::Result<()> {
    match &self.mode {
      Mode::Normal | Mode::Search(_) => self.render_normal(out),
      Mode::Help => self.render_help(out),
    }
  }

  #[allow(clippy::similar_names)] // gutter_fg, gutter_bg, whatever
  fn render_normal(&mut self, out: &mut impl io::Write) -> anyhow::Result<()> {
    hide_cursor(out)?;
    self
      .view
      .index_till_line(self.viewport.bottom_line(self.top.line));

    let body = self.viewport.body_height();
    let content_width = self.content_width();
    let gutter = self.gutter_width();
    let mut line = self.top.line;
    let mut skip = self.top.row;
    let mut screen_row = 0usize;
    while screen_row < body {
      let Some(raw) = self.view.line_bytes(line) else {
        break;
      };

      self
        .parsed_buf
        .parse_line(raw, self.opts.ansi, self.opts.tab_width, line);

      self.highlight_buf.clear();
      self.collect_highlights(line);

      match self.opts.wrap {
        WrapMode::None => {
          let window = self.parsed_buf.column_window(self.left, content_width);
          let cursor_row = u16::try_from(screen_row)?;
          queue!(out, MoveTo(0, cursor_row), Clear(ClearType::CurrentLine))?;
          let gutter_fg = self.opts.ui.theme.gutter_fg;
          let gutter_bg = self.opts.ui.theme.gutter_bg;
          let source_line = self.view.source_line(line); // when filtering, we need the source's line
          render_gutter(out, source_line, true, gutter, gutter_fg, gutter_bg)?;
          if window.pad > 0 {
            queue!(
              out,
              Print(format_args!("{:width$}", "", width = window.pad))
            )?;
          }
          self
            .parsed_buf
            .render_range(out, window.range, &self.highlight_buf)?;
          screen_row += 1;
        },
        WrapMode::Soft | WrapMode::Hard => {
          let start_row = if skip == 0 {
            0
          } else {
            skip.min(self.line_rows(line) - 1)
          };

          let rows = self
            .parsed_buf
            .rows(content_width, self.opts.wrap)
            .skip(start_row)
            .take(body - screen_row);

          for (offset, range) in rows.enumerate() {
            let cursor_row = u16::try_from(screen_row)?;
            queue!(out, MoveTo(0, cursor_row), Clear(ClearType::CurrentLine))?;
            let first_row = start_row == 0 && offset == 0;
            let gutter_fg = self.opts.ui.theme.gutter_fg;
            let gutter_bg = self.opts.ui.theme.gutter_bg;
            let source_line = self.view.source_line(line); // when filtering, we need the source's line
            render_gutter(out, source_line, first_row, gutter, gutter_fg, gutter_bg)?;
            self
              .parsed_buf
              .render_range(out, range, &self.highlight_buf)?;
            screen_row += 1;
          }
        },
      }

      line += 1;
      skip = 0;
    }

    for row in screen_row..body {
      let cursor_row = u16::try_from(row)?;
      queue!(
        out,
        MoveTo(0, cursor_row),
        Clear(ClearType::CurrentLine),
        SetForegroundColor(self.opts.ui.theme.filler),
        Print("~"),
        ResetColor
      )?;
    }

    if matches!(&self.mode, Mode::Search(_)) {
      return self.render_search(out);
    }

    if self.viewport.status_bar() || self.notice.as_ref().is_some_and(|n| n.top == self.top) {
      return self.render_status(out);
    }

    Ok(())
  }

  fn render_help(&mut self, out: &mut impl io::Write) -> anyhow::Result<()> {
    queue!(out, MoveTo(0, 0), Clear(ClearType::All))?;

    for (row, line) in HELP.lines().take(self.viewport.body_height()).enumerate() {
      let cursor_row = u16::try_from(row)?;
      let text = line.chars().take(self.viewport.width()).collect::<String>();
      queue!(out, MoveTo(0, cursor_row), Print(text))?;
    }

    let footer_row = u16::try_from(self.viewport.last_row())?;
    self.opts.ui.render_bar(
      out,
      footer_row,
      self.viewport.width(),
      &BarContent::Message("Press any key to close."),
      &mut self.status_buf,
    )?;
    Ok(())
  }

  fn render_status(&mut self, out: &mut impl io::Write) -> anyhow::Result<()> {
    let title = &self.title;
    let lines = self.view.line_count();
    let reading = self.view.is_streaming();
    let percent = self.viewport.percent(self.top.line, lines);
    let notice = self
      .notice
      .as_ref()
      .filter(|n| n.top == self.top)
      .map_or("", |n| n.message());
    let follow = self.follow.label();
    let filter = self.view.filter.is_some();

    let context = StatusContext::new(title, lines, percent, reading, follow, filter, notice);
    let status_row = u16::try_from(self.viewport.last_row())?;
    self.opts.ui.render_bar(
      out,
      status_row,
      self.viewport.width(),
      &BarContent::Status(&context),
      &mut self.status_buf,
    )?;
    Ok(())
  }

  fn render_search(&mut self, out: &mut impl io::Write) -> anyhow::Result<()> {
    let Mode::Search(prompt) = &self.mode else {
      return Ok(());
    };

    let mode = prompt.settings.mode.label();
    let case = prompt.settings.case.label();
    let query = prompt.query();
    let kind = prompt.kind;
    let error = prompt.error.as_ref().map_or("", SearchError::message);

    let sep = match kind {
      PromptKind::Forward => "/",
      PromptKind::Backward => "?",
      PromptKind::Filter => "&",
    };

    // FIXME: fragile calculation
    let prefix_len = mode.len() + case.len() + sep.len() + SPACE_LEN;
    let prompt_len = display_width(prompt.before_cursor());
    let width = (prefix_len + prompt_len).min(self.viewport.width().saturating_sub(1));
    let col = u16::try_from(width)?;
    let footer_row = u16::try_from(self.viewport.last_row())?;

    self.opts.ui.render_bar(
      out,
      footer_row,
      self.viewport.width(),
      &BarContent::Fmt(format_args!("[{mode}|{case}] {sep} {query}  {error}")),
      &mut self.status_buf,
    )?;
    show_cursor(out, col, footer_row)?;
    Ok(())
  }

  fn collect_highlights(&mut self, line: usize) {
    let current_style = Style {
      fg: Some(self.opts.ui.theme.cur_match_fg),
      bg: Some(self.opts.ui.theme.cur_match_bg),
      attrs: Attributes::none(),
    };

    let normal_style = Style {
      fg: Some(self.opts.ui.theme.match_fg),
      bg: Some(self.opts.ui.theme.match_bg),
      attrs: Attributes::none(),
    };

    let current = self
      .search_state
      .cursor
      .as_ref()
      .filter(|c| c.hit.line == line)
      .map(|c| &c.hit.range);

    if let Some(matcher) = &self.search_state.matcher {
      self
        .highlight_buf
        .extend(matcher.find_iter(self.parsed_buf.text()).map(|range| {
          let style = if current == Some(&range) {
            current_style
          } else {
            normal_style
          };
          Highlight { range, style }
        }));
    }
  }
}

pub fn render_gutter(
  out: &mut impl io::Write,
  line: usize,
  first_row: bool,
  gutter: usize,
  fg: Color,
  bg: Color,
) -> anyhow::Result<()> {
  if gutter == 0 {
    return Ok(());
  }

  if first_row {
    let number_width = gutter - 1;
    queue!(
      out,
      SetColors(Colors::new(fg, bg)),
      Print(format_args!("{:>number_width$} ", line + 1)),
      ResetColor
    )?;
  } else {
    queue!(
      out,
      SetBackgroundColor(bg),
      Print(format_args!("{:width$}", "", width = gutter)),
      ResetColor
    )?;
  }

  Ok(())
}

fn hide_cursor(out: &mut impl io::Write) -> anyhow::Result<()> {
  queue!(
    out,
    SetCursorStyle::DefaultUserShape,
    crossterm::cursor::Hide
  )?;
  Ok(())
}

fn show_cursor(out: &mut impl io::Write, col: u16, row: u16) -> anyhow::Result<()> {
  queue!(
    out,
    SetCursorStyle::BlinkingUnderScore,
    MoveTo(col, row),
    crossterm::cursor::Show,
  )?;
  Ok(())
}

#[cfg(test)]
mod tests {
  use crate::pager::test_util::{set_query, test_pager};

  #[test]
  fn only_landed_on_match_gets_current_style() {
    let mut pager = test_pager("foo bar foo\nfoo\n", 80, 5);
    let theme = pager.opts.ui.theme;
    set_query(&mut pager, "foo");

    let collect = |pager: &mut crate::pager::Pager, line: usize| {
      pager.view.index_till_line(line + 1);
      let raw = pager.view.line_bytes(line).unwrap().to_vec();
      pager
        .parsed_buf
        .parse(&raw, pager.opts.ansi, pager.opts.tab_width);
      pager.highlight_buf.clear();
      pager.collect_highlights(line);
      pager
        .highlight_buf
        .iter()
        .map(|h| (h.range.clone(), h.style.bg))
        .collect::<Vec<_>>()
    };

    // before any search lands: every match is highlighted, none as current
    assert_eq!(
      collect(&mut pager, 0),
      vec![(0..3, Some(theme.match_bg)), (8..11, Some(theme.match_bg))]
    );

    // the first jump lands on 0..3
    pager.search_next();
    assert_eq!(
      collect(&mut pager, 0),
      vec![
        (0..3, Some(theme.cur_match_bg)),
        (8..11, Some(theme.match_bg))
      ]
    );

    // the same range on another line must not count as current
    assert_eq!(collect(&mut pager, 1), vec![(0..3, Some(theme.match_bg))]);
  }
}
