mod input;
mod mode;
mod notice;
mod prompt;
mod render;
mod search;
mod view;

use std::io::{BufWriter, Write};
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use anyhow::Context;
use crossterm::event::KeyCode::{Backspace, Char, Delete, End, Enter, Esc, Home, Left, Right};
use crossterm::event::{Event, KeyEvent, KeyModifiers};

use crate::buffer::Buffer;
use crate::config::Options;
use crate::config::action::{Action, action_for_key};
use crate::pager::input::Msg;
use crate::pager::mode::Mode;
use crate::pager::notice::{Notice, NoticeKind};
use crate::pager::prompt::{PromptKind, SearchPrompt};
pub use crate::pager::render::render_gutter;
use crate::pager::search::SearchState;
use crate::pager::view::{Filter, View};
use crate::scroll::{self, Anchor};
use crate::search::{Matcher, SearchDirection};
use crate::text::{Highlight, ParsedLine, WrapMode};
use crate::ui::status::StatusLine;
use crate::ui::viewport::Viewport;

const STREAM_POLL_INTERVAL: Duration = Duration::from_millis(16);
const FRAME_INTERVAL: Duration = Duration::from_millis(16);
const MAX_EVENTS_PER_FRAME: i32 = 64;

const HELP: &str = r"page-rs
  
  Normal Mode Keybinds

  j / Down / Enter       line down
  k / Up                 line up
  Space / PgDn / C-f     page down
  PgUp / C-b             page up
  C-d / C-u              half page down / up
  g / Home               go to top
  G / End                go to bottom
  Left / Right           scroll horizontally (no wrap mode)
  0                      reset horizontal scroll
  F                      toggle follow mode
  M-f                    toggle follow resume
  &                      filter lines containing pattern
  /                      start searching
  /                      start searching backwards
  M-r                    toggle between regex and literal modes
  M-c                    cycle between smart -> match -> ignore case
  M-s                    toggle status bar
  h                      this help
  q / Esc / C-c          quit

  Search Mode Keybinds

  C-c / Esc                          stop searching
  Enter                              execute search
  Left / Right                       move cursor left / right
  Ctrl + Left / Ctrl + Right         move cursor left / right one word
  Backspace / Delete                 delete character left / right
  Ctrl + Backspace / Ctrl + Delete   delete word left / right
  Home                               move cursor to beginning of query
  End                                move cursor to end of query
  Ctrl + L                           clear query

  Help Screen Keybinds

  q / Esc / C-c     quit
  Any key           Normal Mode
";

/// The key for the row cache.
#[derive(PartialEq, Eq)]
struct RowKey {
  line: usize,
  width: usize,
  wrap: WrapMode,
  tab_width: NonZeroUsize,
  ansi: bool,
}

impl RowKey {
  const fn create(
    line: usize,
    width: usize,
    wrap: WrapMode,
    tab_width: NonZeroUsize,
    ansi: bool,
  ) -> Self {
    Self {
      line,
      width,
      wrap,
      tab_width,
      ansi,
    }
  }
}

/// Follow state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Follow {
  #[default]
  Off,
  Pinned,
  Paused,
}

impl Follow {
  const fn label(self) -> &'static str {
    match self {
      Self::Off => "",
      Self::Pinned => "[pinned]",
      Self::Paused => "[paused]",
    }
  }
}

struct SearchSnapshot {
  top: Anchor,
  left: usize,
  follow: Follow,
  search_state: SearchState,
}

pub struct Pager {
  view: View,
  title: String,
  top: Anchor,
  viewport: Viewport,
  running: bool,
  dirty: bool,
  mode: Mode,
  left: usize,
  follow: Follow,
  opts: Options,
  search_state: SearchState,
  search_snapshot: Option<SearchSnapshot>,
  notice: Option<Notice>,
  row_cache: Option<(RowKey, usize)>,
  parsed_buf: ParsedLine,
  rows_buf: ParsedLine,
  highlight_buf: Vec<Highlight>,
  status_buf: StatusLine,
}

impl Pager {
  /// Create a new pager instance for `buffer` with `options`.
  ///
  /// # Errors
  ///
  /// Returns an error if querying the terminal dimensions fails.
  pub fn new(mut viewport: Viewport, buffer: Buffer, title: String, opts: Options) -> Self {
    if viewport.status_bar() != opts.status_bar {
      viewport.toggle_status_bar();
    }
    let view = View::new(buffer);
    let follow = if opts.initial_follow {
      Follow::Pinned
    } else {
      Follow::default()
    };

    let search_state = SearchState::new(opts.search_settings);

    let mut pager = Self {
      view,
      title,
      top: Anchor::default(),
      viewport,
      running: true,
      dirty: true,
      mode: Mode::Normal,
      left: 0,
      follow,
      opts,
      search_state,
      search_snapshot: None,
      notice: None,
      row_cache: None,
      parsed_buf: ParsedLine::default(),
      rows_buf: ParsedLine::default(),
      highlight_buf: Vec::new(),
      status_buf: StatusLine::default(),
    };

    let following = matches!(pager.follow, Follow::Pinned);
    pager.view.set_tailing(following);
    if following {
      pager.jump_to_bottom();
    }

    pager
  }

  /// Run the interactive pager event loop.
  ///
  /// # Errors
  ///
  /// Returns an error if terminal rendering or input polling fails.
  pub fn run(&mut self) -> anyhow::Result<()> {
    let mut stdout = BufWriter::with_capacity(64 * 1024, std::io::stdout().lock());
    // new data that is not on screen yet
    let mut stale = false;
    let mut last_frame = Instant::now();
    let (tx, rx) = input::spawn_event_reader()?;

    let pending = Arc::new(AtomicBool::new(false));
    let flag = pending.clone();
    self.view.set_waker(move || {
      if !flag.swap(true, Ordering::AcqRel) {
        let _ = tx.send(Msg::Data);
      }
    });

    while self.running {
      self.expire_notice(Instant::now());
      if self.view.can_grow() {
        pending.swap(false, Ordering::AcqRel);
        let poll = self.view.read_streaming()?;
        if let Some(rotation) = poll.rotation {
          self.reset_caches();
          if matches!(self.follow, Follow::Pinned) {
            self.jump_to_bottom();
          } else {
            self.set_top(Anchor::default());
          }
          self.set_notice(NoticeKind::FileChanged(rotation.label()));
          self.dirty();
        }
        if poll.got_data {
          stale = true;
          if matches!(self.follow, Follow::Pinned) {
            self.jump_to_bottom();
          }
        }
      }

      if stale && last_frame.elapsed() >= FRAME_INTERVAL {
        self.dirty();
      }

      if self.dirty {
        write!(stdout, "\x1B[?2026h")?;
        self.render(&mut stdout)?;
        write!(stdout, "\x1B[?2026l")?;
        stdout.flush()?;
        self.clean();
        stale = false;
        last_frame = Instant::now();
      }

      // data held back by the frame limit needs its own wakeup
      let due = stale.then(|| FRAME_INTERVAL.saturating_sub(last_frame.elapsed()));
      let wakeup = self.next_wakeup(Instant::now());
      let timeout = [wakeup, due].into_iter().flatten().min();
      let mut handled = 0;
      let first = timeout.map_or_else(
        || rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        |t| rx.recv_timeout(t),
      );
      match first {
        Ok(msg) => {
          if let Msg::Input(event) = msg {
            self.handle_event(event.context("error reading event")?);
            handled += 1;
            while self.running && handled < MAX_EVENTS_PER_FRAME {
              let Ok(next) = rx.try_recv() else {
                break;
              };
              if let Msg::Input(event) = next {
                self.handle_event(event.context("error reading event")?);
                handled += 1;
              }
            }
          }
        },
        Err(RecvTimeoutError::Timeout) => {},
        Err(RecvTimeoutError::Disconnected) => return Err(RecvTimeoutError::Disconnected.into()),
      }
    }

    Ok(())
  }

  fn next_wakeup(&self, now: Instant) -> Option<Duration> {
    if let Some(notice) = &self.notice {
      let duration = notice.expires.saturating_duration_since(now);
      if self.view.can_grow() && !self.view.is_streaming() {
        return Some(duration.min(STREAM_POLL_INTERVAL));
      }
      return Some(duration);
    } else if self.view.can_grow() && !self.view.is_streaming() {
      return Some(STREAM_POLL_INTERVAL);
    }
    None
  }

  const fn dirty(&mut self) {
    self.dirty = true;
  }

  const fn clean(&mut self) {
    self.dirty = false;
  }

  fn handle_event(&mut self, event: Event) {
    match event {
      Event::Key(key_event) => match &mut self.mode {
        Mode::Normal => self.handle_normal_key(key_event),
        Mode::Help => self.handle_help_key(key_event),
        Mode::Search(_) => self.handle_search_key(key_event),
      },
      Event::Resize(width, height) => {
        let status_bar = self.viewport.status_bar();
        self.viewport = Viewport::new(usize::from(width), usize::from(height), status_bar);
        // A row or column offset is meaningless after the size changes.
        self.top.row = 0;
        self.left = 0;
        if matches!(self.follow, Follow::Pinned) {
          self.jump_to_bottom();
        } else {
          self.set_top(self.top);
        }
        self.dirty();
      },
      _ => {},
    }
  }

  fn handle_normal_key(&mut self, key_event: KeyEvent) {
    if let Some(action) = action_for_key(key_event) {
      self.dispatch(action);
    }
  }

  fn handle_help_key(&mut self, key_event: KeyEvent) {
    if !key_event.is_press() {
      return;
    }
    if action_for_key(key_event) == Some(Action::Quit) {
      self.running = false;
    } else {
      self.mode = Mode::Normal;
    }
    self.dirty();
  }

  fn handle_search_key(&mut self, key_event: KeyEvent) {
    let Mode::Search(prompt) = &mut self.mode else {
      return;
    };
    if !key_event.is_press() {
      return;
    }
    let ctrl = key_event.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key_event.modifiers.contains(KeyModifiers::ALT);
    match key_event.code {
      Esc => self.close_prompt(true),
      Char('c') if alt && !ctrl => prompt.toggle_case(),
      Char('r') if alt && !ctrl => prompt.toggle_mode(),
      Char('i') if alt && !ctrl => self.opts.incsearch.toggle(),
      Char('c') if ctrl => self.close_prompt(true),
      Char('l') if ctrl => prompt.clear(),
      Char('h' | 'w') | Backspace if ctrl => prompt.backspace_word(),
      Char(ch) if !ctrl => prompt.insert(ch),
      Backspace => prompt.backspace_char(),
      Delete if ctrl => prompt.delete_word(),
      Delete => prompt.delete_char(),
      Left if ctrl => prompt.move_left_word(),
      Left => prompt.move_left(),
      Right if ctrl => prompt.move_right_word(),
      Right => prompt.move_right(),
      Home => prompt.home(),
      End => prompt.end(),
      Enter if prompt.kind == PromptKind::Filter && prompt.query().is_empty() => {
        self.set_filter(None);
        self.mode = Mode::Normal;
      },
      Enter => match Matcher::with_settings(prompt.query(), prompt.settings) {
        Ok(m) => {
          if prompt.kind == PromptKind::Filter {
            let filter = Filter::new(m, self.opts.ansi, self.opts.tab_width);
            self.set_filter(Some(filter));
          } else if !self.opts.incsearch {
            self.search_state.matcher = Some(m);
            self.search_state.reset();
            self.search_state.settings = prompt.settings;
            if prompt.kind == PromptKind::Forward {
              self.search_next();
            } else {
              self.search_prev();
            }
          }
          self.close_prompt(false);
        },
        Err(e) => prompt.error = Some(e),
      },
      _ => {},
    }
    if self.opts.incsearch {
      self.update_incsearch();
    }
    self.sync_follow();
    self.dirty();
  }

  fn dispatch(&mut self, action: Action) {
    use Action::{
      Filter, FollowResume, FollowToggle, GotoBottom, GotoTop, HalfPageDown, HalfPageUp, Help,
      IncSearchToggle, LineDown, LineUp, PageDown, PageUp, Quit, ScrollHome, ScrollLeft,
      ScrollRight, SearchBackward, SearchCaseToggle, SearchForward, SearchModeToggle, SearchStart,
      SearchStartBack, StatusBarToggle,
    };

    let body = self.viewport.body_height();

    match action {
      LineUp => self.scroll_vertical(true, 1),
      LineDown => self.scroll_vertical(false, 1),
      PageUp => self.scroll_vertical(true, body),
      PageDown => self.scroll_vertical(false, body),
      HalfPageUp => self.scroll_vertical(true, (body / 2).max(1)),
      HalfPageDown => self.scroll_vertical(false, (body / 2).max(1)),
      GotoTop => {
        self.set_top(Anchor::default());
      },
      GotoBottom => {
        self.jump_to_bottom();
        if self.view.can_grow() && self.follow == Follow::Paused {
          self.follow = Follow::Pinned;
        }
      },
      ScrollLeft => self.scroll_horizontal(false),
      ScrollRight => self.scroll_horizontal(true),
      ScrollHome => self.left = 0,
      FollowToggle => {
        let (new_follow, tailing) = if matches!(self.follow, Follow::Pinned | Follow::Paused) {
          (Follow::Off, false)
        } else {
          (Follow::Pinned, true)
        };
        self.follow = new_follow;
        self.view.set_tailing(tailing);
        if matches!(self.follow, Follow::Pinned | Follow::Paused) {
          self.reset_caches();
          self.jump_to_bottom();
        } else {
          let _ = self.view.read_streaming(); // read here to update file.at_eof
        }
      },
      FollowResume => {
        self.opts.follow_resume.toggle();
        let str = if self.opts.follow_resume { "on" } else { "off" };
        self.set_notice(NoticeKind::FollowResume(
          format!("[follow]: resume {str}").into(),
        ));
      },
      Help => self.mode = Mode::Help,
      Quit => self.running = false,
      Filter => {
        self.mode = Mode::Search(SearchPrompt::new(
          self.search_state.settings,
          PromptKind::Filter,
        ));
      },
      SearchStart | SearchStartBack => {
        let kind = if action == SearchStart {
          PromptKind::Forward
        } else {
          PromptKind::Backward
        };
        if self.opts.incsearch && kind != PromptKind::Filter {
          self.search_snapshot = Some(SearchSnapshot {
            top: self.top,
            left: self.left,
            follow: self.follow,
            search_state: self.search_state.clone(),
          });
        }
        self.mode = Mode::Search(SearchPrompt::new(self.search_state.settings, kind));
      },
      SearchForward => {
        self.search_next();
      },
      SearchBackward => {
        self.search_prev();
      },
      SearchModeToggle => self.toggle_search_mode(),
      SearchCaseToggle => self.toggle_search_case(),
      IncSearchToggle => self.opts.incsearch.toggle(),
      StatusBarToggle => self.toggle_status_bar(),
    }
    self.sync_follow();
    self.dirty();
  }

  fn reset_caches(&mut self) {
    self.search_state.reset();
    self.row_cache = None;
    self.parsed_buf = ParsedLine::default();
    self.rows_buf = ParsedLine::default();
  }

  fn sync_follow(&mut self) {
    if matches!(self.follow, Follow::Off) {
      return;
    }
    let bottom = self.viewport.bottom_line(self.top.line);
    self.view.index_till_line(bottom);
    let reached_end = bottom >= self.view.line_count();
    let top = self.top;
    let at_bottom = reached_end && top >= self.max_top();

    self.follow = match (self.follow, at_bottom) {
      (Follow::Pinned, false) => Follow::Paused,
      (Follow::Paused, true) if self.opts.follow_resume => Follow::Pinned,
      (state, _) => state,
    }
  }

  fn toggle_status_bar(&mut self) {
    self.viewport.toggle_status_bar();
    // the body height changed, so the scroll position may no longer be valid.
    if matches!(self.follow, Follow::Pinned) {
      self.jump_to_bottom();
    } else {
      self.set_top(self.top);
    }
  }

  fn set_filter(&mut self, filter: Option<Filter>) {
    // `top.line` counts visible lines, so translate it while the old filter is still in place
    let source_line = self.view.source_line(self.top.line);
    self.view.filter = filter;
    self.reset_caches();
    let line = self.view.visible_line(source_line);

    if matches!(self.follow, Follow::Pinned) {
      self.jump_to_bottom();
    } else {
      self.set_top(Anchor { line, row: 0 });
    }
  }

  fn update_incsearch(&mut self) {
    let Mode::Search(prompt) = &self.mode else {
      return;
    };
    if prompt.kind == PromptKind::Filter {
      return;
    }
    let (query, settings, kind) = (prompt.query().to_owned(), prompt.settings, prompt.kind);

    // empty query clears the matcher
    // a non-compiling query is not an error while typing. keep the last good matcher and the view
    // as they are. only Enter reports it.
    let Ok(matcher) = (!query.is_empty())
      .then(|| Matcher::with_settings(&query, settings))
      .transpose()
    else {
      return;
    };

    // search from where the prompt was opened
    if let Some(snapshot) = &self.search_snapshot {
      self.top = snapshot.top;
      self.left = snapshot.left;
      self.follow = snapshot.follow;
      self.search_state.reset();
    }
    self.search_state.matcher = matcher;
    if self.search_state.matcher.is_none() {
      return;
    }
    self.search_state.settings = settings;
    let direction = if kind == PromptKind::Forward {
      SearchDirection::Forward
    } else {
      SearchDirection::Backward
    };
    self.find_and_jump(direction);
  }

  fn close_prompt(&mut self, restore: bool) {
    if let Some(s) = self.search_snapshot.take().filter(|_| restore) {
      (self.top, self.left, self.follow, self.search_state) =
        (s.top, s.left, s.follow, s.search_state);
    }
    self.mode = Mode::Normal;
  }

  fn scroll_vertical(&mut self, up: bool, rows: usize) {
    if up {
      self.top = self.rewind(self.top, rows);
      self.clamp_if_at_end();
      return;
    }
    let target = self
      .viewport
      .bottom_line(self.top.line)
      .saturating_add(rows);
    self.view.index_till_line(target);
    self.top = self.advance(self.top, rows);

    self.clamp_if_at_end();
  }

  fn scroll_horizontal(&mut self, right: bool) {
    if self.opts.wrap != WrapMode::None {
      return;
    }

    if !right {
      self.left = self.left.saturating_sub(1);
      return;
    }

    self
      .view
      .index_till_line(self.viewport.bottom_line(self.top.line));
    let limit = self
      .max_visible_width()
      .saturating_sub(self.content_width());

    if limit > self.left {
      self.left += 1;
    }
  }

  fn gutter_width(&self) -> usize {
    self
      .viewport
      .gutter_width(self.opts.line_numbers, self.view.source_line_count())
  }

  fn content_width(&self) -> usize {
    self.viewport.content_width(self.gutter_width())
  }

  fn max_visible_width(&mut self) -> usize {
    let end = self.viewport.bottom_line(self.top.line);
    let mut max = 0;

    for line in self.top.line..end {
      if let Some(raw) = self.view.line_bytes(line) {
        self
          .rows_buf
          .parse(raw, self.opts.ansi, self.opts.tab_width);
        max = max.max(self.rows_buf.display_width());
      }
    }
    max
  }

  fn set_top(&mut self, top: Anchor) {
    self
      .view
      .index_till_line(self.viewport.bottom_line(top.line));
    self.top = top;
    self.clamp_if_at_end();
  }

  fn jump_to_bottom(&mut self) {
    self.view.index_till_line(usize::MAX);
    self.top = self.max_top();
  }

  fn clamp_if_at_end(&mut self) {
    if self.view.is_fully_indexed()
      && self.viewport.bottom_line(self.top.line) >= self.view.line_count()
    {
      self.top = self.top.min(self.max_top());
    }
  }

  fn max_top(&mut self) -> Anchor {
    let total = self.view.line_count();
    if total == 0 {
      return Anchor::default();
    }
    let last = total - 1;
    let last_row = self.line_rows(last) - 1;
    let end = Anchor {
      line: last,
      row: last_row,
    };
    self.rewind(end, self.viewport.body_height().saturating_sub(1))
  }

  fn advance(&mut self, anchor: Anchor, rows: usize) -> Anchor {
    scroll::advance(anchor, rows, |line| self.line_rows(line))
  }

  fn rewind(&mut self, anchor: Anchor, rows: usize) -> Anchor {
    scroll::rewind(anchor, rows, |line| self.line_rows(line))
  }

  fn line_rows(&mut self, line: usize) -> usize {
    let content_width = self.content_width();
    let Self {
      rows_buf,
      row_cache,
      opts,
      ..
    } = self;
    let Some(raw) = self.view.line_bytes(line) else {
      return 1;
    };

    match opts.wrap {
      WrapMode::None => 1,
      WrapMode::Soft | WrapMode::Hard => {
        let row_key = RowKey::create(line, content_width, opts.wrap, opts.tab_width, opts.ansi);
        if let Some((k, rows)) = row_cache
          && *k == row_key
        {
          return *rows;
        }
        if raw.len() >= 4 * 1024 {
          rows_buf.parse(raw, self.opts.ansi, self.opts.tab_width);
          let rows = rows_buf.count_rows(content_width, self.opts.wrap);
          self.row_cache = Some((row_key, rows));
          return rows;
        }
        rows_buf.parse(raw, self.opts.ansi, self.opts.tab_width);
        rows_buf.count_rows(content_width, self.opts.wrap)
      },
    }
  }
}

#[cfg(test)]
mod test_util;
#[cfg(test)]
mod tests;
