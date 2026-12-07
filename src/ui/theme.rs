use crossterm::style::Color;

/// Defines `Theme`, its defaults and config keys.
macro_rules! theme {
  ($($field:ident: $key:literal = $default:expr),* $(,)?) => {
    /// Colors used by the pager.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Theme {
      $(pub $field: Color,)*
    }

    impl Default for Theme {
      fn default() -> Self {
        Self {
          $($field: $default,)*
        }
      }
    }

    /// Config key without the `theme.` prefix and access to the color it sets.
    pub const THEME_MAP: &[(&str, Slot)] = &[$(($key, |t| &mut t.$field)),*];
  };
}

pub type Slot = fn(&mut Theme) -> &mut Color;

theme! {
  fg: "fg" = Color::Reset,
  bg: "bg" = Color::Reset,
  status_fg: "status-fg" = Color::White,
  status_bg: "status-bg" = Color::Black,
  gutter_fg: "gutter-fg" = Color::DarkGrey,
  gutter_bg: "gutter-bg" = Color::Reset,
  filler: "filler" = Color::Blue,
  match_fg: "match-fg" = Color::White,
  match_bg: "match-bg" = Color::DarkGreen,
  cur_match_fg: "current-match-fg" = Color::Black,
  cur_match_bg: "current-match-bg" = Color::Green,
}
