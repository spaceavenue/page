use std::num::NonZeroUsize;
use std::ops::Range;

use crate::buffer::{Buffer, Poll};
use crate::search::Matcher;
use crate::text::{ParsedLine, plain_text};

pub struct View {
  buffer: Buffer,
  pub filter: Option<Filter>,
}

impl View {
  pub const fn new(buffer: Buffer) -> Self {
    Self {
      buffer,
      filter: None,
    }
  }

  pub fn visible_line(&mut self, source: usize) -> usize {
    let Self {
      buffer,
      filter: Some(filter),
    } = self
    else {
      return source;
    };
    while filter.lines().last().is_none_or(|&l| l < source) {
      let len = filter.lines().len();
      filter.index_till(buffer, len);
      if len >= filter.lines().len() {
        break;
      }
    }
    filter
      .lines()
      .partition_point(|&l| l < source)
      .min(filter.lines().len().saturating_sub(1))
  }

  pub fn line_count(&self) -> usize {
    if let Some(filter) = &self.filter {
      return filter.lines.len();
    }
    self.buffer.line_count()
  }

  pub fn source_line(&self, line: usize) -> usize {
    let Some(filter) = &self.filter else {
      return line;
    };
    filter.lines().get(line).copied().unwrap_or(line)
  }

  pub fn source_line_count(&self) -> usize {
    self.buffer.line_count()
  }

  pub fn line_bytes(&self, line: usize) -> Option<&[u8]> {
    if let Some(filter) = &self.filter {
      if let Some(&hit_line) = filter.lines.get(line) {
        return self.buffer.line_bytes(hit_line);
      }
      return None;
    }
    self.buffer.line_bytes(line)
  }

  pub fn block_bytes(&mut self, from: usize, budget: usize) -> Option<(Range<usize>, &[u8])> {
    if self.filter.is_some() {
      return None;
    }
    self.buffer.block_bytes(from, budget)
  }

  pub fn index_till_line(&mut self, line: usize) {
    if let Some(filter) = &mut self.filter {
      return filter.index_till(&mut self.buffer, line);
    }
    self.buffer.index_till_line(line);
  }

  pub fn is_fully_indexed(&self) -> bool {
    if let Some(filter) = &self.filter {
      return self.buffer.is_fully_indexed() && filter.scanned == self.buffer.line_count();
    }
    self.buffer.is_fully_indexed()
  }

  pub const fn can_grow(&self) -> bool {
    self.buffer.can_grow()
  }

  pub const fn is_streaming(&self) -> bool {
    self.buffer.is_streaming()
  }

  pub fn read_streaming(&mut self) -> anyhow::Result<Poll> {
    let poll = self.buffer.read_streaming()?;
    if let Some(filter) = &mut self.filter
      && poll.rotation.is_some()
    {
      filter.scanned = 0;
      filter.lines.clear();
    }
    Ok(poll)
  }

  pub fn set_tailing(&mut self, tailing: bool) {
    self.buffer.set_tailing(tailing);
    if let Some(filter) = &mut self.filter
      && filter.scanned > 0
      && self.buffer.line_bytes(filter.scanned - 1).is_none()
    {
      filter.scanned -= 1;
      if let Some(&line) = filter.lines.last()
        && line == filter.scanned
      {
        filter.lines.pop();
      }
    }
  }

  pub fn set_waker(&self, fun: impl Fn() + Send + Sync + 'static) {
    self.buffer.set_waker(Box::new(fun));
  }
}

pub struct Filter {
  matcher: Matcher,
  lines: Vec<usize>,
  scanned: usize,
  parsed_buf: ParsedLine,
  ansi: bool,
  tab_width: NonZeroUsize,
}

impl Filter {
  pub fn new(matcher: Matcher, ansi: bool, tab_width: NonZeroUsize) -> Self {
    Self {
      matcher,
      lines: Vec::new(),
      scanned: 0,
      parsed_buf: ParsedLine::default(),
      ansi,
      tab_width,
    }
  }

  fn index_till(&mut self, buffer: &mut Buffer, target: usize) {
    while self.lines.len() <= target {
      buffer.index_till_line(self.scanned);
      let Some(raw) = buffer.line_bytes(self.scanned) else {
        break;
      };
      // most lines are plain text. skip parsing and search in place
      let text = plain_text(raw).unwrap_or_else(|| {
        self.parsed_buf.parse(raw, self.ansi, self.tab_width);
        self.parsed_buf.text()
      });
      if self.matcher.is_match(text) {
        self.lines.push(self.scanned);
      }
      self.scanned += 1;
    }
  }

  pub fn lines(&self) -> &[usize] {
    &self.lines
  }
}

#[cfg(test)]
mod tests {
  use std::fs::OpenOptions;
  use std::io::Write as _;
  use std::path::PathBuf;

  use super::*;
  use crate::buffer::Input;
  use crate::search::settings::{SearchMode, SearchSettings};

  fn filtered(mut view: View, query: &str, mode: SearchMode) -> View {
    let settings = SearchSettings {
      mode,
      ..SearchSettings::default()
    };
    let matcher = Matcher::with_settings(query, settings).unwrap();
    view.filter = Some(Filter::new(matcher, true, NonZeroUsize::MIN));
    view
  }

  fn from_bytes(doc: &str, query: &str, mode: SearchMode) -> View {
    filtered(View::new(Buffer::from_bytes(doc.as_bytes())), query, mode)
  }

  fn from_file(name: &str, contents: &str) -> (View, PathBuf) {
    let path = std::env::temp_dir().join(format!("page-view-{}-{name}", std::process::id()));
    std::fs::write(&path, contents).unwrap();
    let buffer = Buffer::load(&Input::Path(path.clone())).unwrap();
    (
      filtered(View::new(buffer), "hit", SearchMode::Substring),
      path,
    )
  }

  /// Every visible line after scanning everything available.
  fn visible(view: &mut View) -> Vec<String> {
    view.index_till_line(usize::MAX);
    (0..view.line_count())
      .map(|line| String::from_utf8_lossy(view.line_bytes(line).unwrap()).into_owned())
      .collect()
  }

  #[test]
  fn scans_only_as_far_as_asked_and_translates_line_numbers() {
    let doc = "hit 0\nmiss\nhit 2\nmiss\nmiss\nhit 5\n";
    let mut view = from_bytes(doc, "hit", SearchMode::Substring);

    view.index_till_line(0);
    assert_eq!(view.line_count(), 1);
    assert_eq!(view.filter.as_ref().unwrap().scanned, 1);
    assert!(!view.is_fully_indexed());

    assert_eq!(visible(&mut view), ["hit 0", "hit 2", "hit 5"]);
    assert_eq!(view.line_bytes(3), None);
    assert!(view.is_fully_indexed());
  }

  #[test]
  fn matches_text_on_screen_not_raw_bytes() {
    let doc = "nee\x1b[31mdle\x1b[0m\n\x1b[31mred\x1b[0m\n";
    let mut split = from_bytes(doc, "needle", SearchMode::Substring);
    assert_eq!(visible(&mut split).len(), 1);
    // "31" is only in the escape sequences
    let mut hidden = from_bytes(doc, "31", SearchMode::Substring);
    assert_eq!(visible(&mut hidden).len(), 0);
  }

  #[test]
  fn empty_regex_matches_keep_their_line() {
    let mut view = from_bytes("a\n\nb\n\n", "^$", SearchMode::Regex);
    assert_eq!(visible(&mut view), ["", ""]);
  }

  #[test]
  fn following_retests_line_that_was_taken_back() {
    let (mut view, path) = from_file("partial", "hit a\nmiss\nhit b");
    assert_eq!(visible(&mut view), ["hit a", "hit b"]);

    // "hit b" may still grow, so it is no longer a line
    view.set_tailing(true);
    assert_eq!(view.line_count(), 1);

    let mut file = OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all(b" more\n").unwrap();
    view.read_streaming().unwrap();
    assert_eq!(visible(&mut view), ["hit a", "hit b more"]);
    std::fs::remove_file(path).ok();
  }

  #[test]
  fn toggling_follow_never_duplicates_finished_line() {
    let (mut view, path) = from_file("finished", "hit a\nhit b\n");
    // nothing scanned yet
    view.set_tailing(true);
    view.set_tailing(false);
    assert_eq!(visible(&mut view), ["hit a", "hit b"]);

    view.set_tailing(true);
    view.set_tailing(false);
    assert_eq!(visible(&mut view), ["hit a", "hit b"]);
    std::fs::remove_file(path).ok();
  }

  #[test]
  fn rotation_forgets_the_old_matches() {
    let (mut view, path) = from_file("rotate", "miss\nhit old\nhit old\n");
    view.set_tailing(true);
    assert_eq!(visible(&mut view).len(), 2);

    std::fs::write(&path, "hit new\n").unwrap();
    view.read_streaming().unwrap();
    assert_eq!(visible(&mut view), ["hit new"]);
    std::fs::remove_file(path).ok();
  }
}
