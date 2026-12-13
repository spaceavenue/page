pub mod bar;
pub mod status;
pub mod terminal;
pub mod theme;
pub mod viewport;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::ui::status::StatusTemplate;
use crate::ui::theme::Theme;

/// Pager colors and status-bar template.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ui {
  pub theme: Theme,
  pub status: StatusTemplate,
}

pub fn display_width(text: &str) -> usize {
  text.graphemes(true).map(glyph_width).sum()
}

fn glyph_width(grapheme: &str) -> usize {
  if grapheme.chars().any(char::is_control) {
    1
  } else {
    grapheme.width()
  }
}
