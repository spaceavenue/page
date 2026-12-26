use crossterm::event::KeyCode;

use crate::pager::notice::NoticeKind;
use crate::pager::*;
use crate::ui::status::StatusLine;

pub fn test_pager(doc: &str, width: usize, height: usize) -> Pager {
  Pager {
    view: view::View::new(Buffer::from_bytes(doc.as_bytes())),
    title: "test".to_string(),
    top: Anchor::default(),
    viewport: Viewport::new(width, height, true),
    running: true,
    dirty: true,
    mode: Mode::Normal,
    left: 0,
    follow: Follow::Off,
    opts: Options::default(),
    search_state: SearchState::default(),
    search_snapshot: None,
    notice: None,
    row_cache: None,
    parsed_buf: ParsedLine::default(),
    rows_buf: ParsedLine::default(),
    highlight_buf: Vec::new(),
    status_buf: StatusLine::default(),
  }
}

pub fn set_query(pager: &mut Pager, query: &str) {
  pager.search_state.matcher = Some(Matcher::new(query).unwrap());
  pager.search_state.reset();
}

pub fn numbered_doc(count: usize, at: &[usize], extra: &str) -> String {
  use std::fmt::Write as _;
  let mut doc = String::new();
  for line in 0..count {
    let _ = write!(doc, "line {line}");
    if at.contains(&line) {
      doc.push_str(extra);
    }
    doc.push('\n');
  }
  doc
}

pub const fn at(line: usize, row: usize) -> Anchor {
  Anchor { line, row }
}

pub fn notice(pager: &Pager) -> Option<NoticeKind> {
  pager.notice.as_ref().map(|n| n.kind.clone())
}

pub fn press(pager: &mut Pager, code: KeyCode, modifiers: KeyModifiers) {
  pager.handle_search_key(KeyEvent::new(code, modifiers));
}

pub fn type_text(pager: &mut Pager, text: &str) {
  for ch in text.chars() {
    press(pager, Char(ch), KeyModifiers::NONE);
  }
}
