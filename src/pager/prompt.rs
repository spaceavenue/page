use unicode_segmentation::UnicodeSegmentation;

use crate::search::SearchError;
use crate::search::settings::SearchSettings;

/// The search prompt typed by the user.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PromptKind {
  #[default]
  Forward,
  Backward,
  Filter,
}

/// The search prompt typed by the user.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchPrompt {
  query: String,
  cursor: usize,
  pub settings: SearchSettings,
  pub error: Option<SearchError>,
  pub kind: PromptKind,
}

impl SearchPrompt {
  /// Create an empty prompt with `settings`, searching towards `dir`.
  #[must_use]
  pub fn new(settings: SearchSettings, kind: PromptKind) -> Self {
    Self {
      settings,
      kind,
      ..Self::default()
    }
  }

  /// Switch the draft between literal and regex.
  pub fn toggle_mode(&mut self) {
    self.settings.mode = self.settings.mode.toggled();
    self.error = None;
  }

  /// Cycle the case-sensitivity of the draft.
  pub const fn toggle_case(&mut self) {
    self.settings.case = self.settings.case.next();
  }

  /// Returns the query in the prompt.
  pub fn query(&self) -> &str {
    &self.query
  }

  /// Returns the query until the cursor.
  pub fn before_cursor(&self) -> &str {
    self.query.get(..self.cursor).unwrap_or_default()
  }

  /// Insert a character at current cursor location.
  pub fn insert(&mut self, ch: char) {
    self.query.insert(self.cursor, ch);
    self.cursor += ch.len_utf8();
    self.error = None;
  }

  /// Delete the character before the cursor.
  pub fn backspace_char(&mut self) {
    let start = self.prev_boundary();
    self.backspace(start);
  }

  /// Delete the character after the cursor.
  pub fn delete_char(&mut self) {
    let end = self.next_boundary();
    self.delete(end);
  }

  /// Delete the word before the cursor.
  pub fn backspace_word(&mut self) {
    let start = self.prev_word_boundary();
    self.backspace(start);
  }

  /// Delete the word after the cursor
  pub fn delete_word(&mut self) {
    let end = self.next_word_boundary();
    self.delete(end);
  }

  /// Move the cursor left.
  pub fn move_left(&mut self) {
    self.cursor = self.prev_boundary();
  }

  /// Move the cursor right.
  pub fn move_right(&mut self) {
    self.cursor = self.next_boundary();
  }

  /// Move the cursor left by a word.
  pub fn move_left_word(&mut self) {
    self.cursor = self.prev_word_boundary();
  }

  /// Move the cursor right by a word.
  pub fn move_right_word(&mut self) {
    self.cursor = self.next_word_boundary();
  }

  /// Move the cursor to the beginning of the query.
  pub const fn home(&mut self) {
    self.cursor = 0;
  }

  /// Move the cursor to the end of the query.
  pub const fn end(&mut self) {
    self.cursor = self.query.len();
  }

  /// Clear the current query.
  pub fn clear(&mut self) {
    self.cursor = 0;
    self.query.drain(..self.query.len());
    self.error = None;
  }

  fn backspace(&mut self, start: usize) {
    self.query.drain(start..self.cursor);
    self.cursor = start;
    self.error = None;
  }

  fn delete(&mut self, end: usize) {
    self.query.drain(self.cursor..end);
    self.error = None;
  }

  fn prev_boundary(&self) -> usize {
    self
      .query
      .get(..self.cursor)
      .and_then(|s| s.grapheme_indices(true).next_back())
      .map_or(0, |(i, _)| i)
  }

  fn next_boundary(&self) -> usize {
    self.cursor
      + self
        .query
        .get(self.cursor..)
        .and_then(|s| s.graphemes(true).next())
        .map_or(0, str::len)
  }

  fn prev_word_boundary(&self) -> usize {
    self
      .query
      .get(..self.cursor)
      .and_then(|s| {
        s.split_word_bound_indices()
          .rfind(|(_, s)| !s.chars().all(char::is_whitespace))
      })
      .map_or(0, |(i, _)| i)
  }

  fn next_word_boundary(&self) -> usize {
    self.cursor
      + self
        .query
        .get(self.cursor..)
        .and_then(|s| {
          s.split_word_bound_indices()
            .find(|(_, s)| !s.chars().all(char::is_whitespace))
        })
        .map_or(0, |(i, s)| i + s.len())
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::search::Matcher;

  fn typed(text: &str) -> SearchPrompt {
    let mut prompt = SearchPrompt::default();
    for ch in text.chars() {
      prompt.insert(ch);
    }
    prompt
  }

  fn with_error(mut prompt: SearchPrompt) -> SearchPrompt {
    prompt.error = Some(Matcher::new("").unwrap_err());
    prompt
  }

  #[test]
  fn inserts_at_cursor() {
    let mut prompt = typed("abc");
    prompt.move_left();
    prompt.insert('x');
    assert_eq!(prompt.query(), "abxc");
    assert_eq!(prompt.before_cursor(), "abx");
  }

  #[test]
  fn edges_home_end_and_delete() {
    let mut prompt = typed("ab");
    prompt.home();
    prompt.backspace_char();
    prompt.move_left();
    assert_eq!((prompt.query(), prompt.before_cursor()), ("ab", ""));

    prompt.end();
    prompt.delete_char();
    prompt.move_right();
    assert_eq!((prompt.query(), prompt.before_cursor()), ("ab", "ab"));
  }

  #[test]
  fn moves_and_deletes_by_grapheme() {
    // `e` + combining acute accent is two code points but one grapheme
    // char movement
    let mut prompt = typed("ae\u{301}");
    prompt.move_left();
    assert_eq!(prompt.before_cursor(), "a");
    prompt.move_right();
    assert_eq!(prompt.query(), "ae\u{301}");

    // char deletion
    let mut prompt = typed("ae\u{301}");
    prompt.backspace_char();
    assert_eq!(prompt.query(), "a");

    let mut prompt = typed("ae\u{301}");
    prompt.home();
    prompt.delete_char();
    assert_eq!(prompt.query(), "e\u{301}");

    // word movement
    let mut prompt = typed("e\u{301}a");
    prompt.home();
    prompt.move_right_word();
    assert_eq!(prompt.before_cursor(), "e\u{301}a");
    prompt.end();
    prompt.move_left_word();
    assert_eq!(prompt.before_cursor(), "");

    // word deletion
    let mut prompt = typed("he\u{301}llo world;");
    prompt.backspace_word();
    assert_eq!(prompt.before_cursor(), "he\u{301}llo world"); // considers punctuation a "word"
    prompt.backspace_word();
    assert_eq!(prompt.query(), "he\u{301}llo ");

    let mut prompt = typed("he\u{301}llo world;");
    prompt.home();
    prompt.delete_word();
    assert_eq!(prompt.query(), " world;");
    prompt.delete_word();
    assert_eq!(prompt.query(), ";");
  }

  #[test]
  fn cursor_stays_on_char_boundary() {
    let mut prompt = typed("日本語");
    prompt.move_left();
    prompt.insert('é');
    prompt.move_left();
    prompt.backspace_char();
    assert!(prompt.query.is_char_boundary(prompt.cursor));
  }

  #[test]
  fn edits_clear_error_but_movement_does_not() {
    let mut prompt = with_error(typed("abc"));
    prompt.move_left();
    assert!(prompt.error.is_some());

    prompt.insert('d');
    assert!(prompt.error.is_none());
  }
}
