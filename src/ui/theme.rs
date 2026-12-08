use crossterm::style::Color;

/// Defines `Theme`, its defaults and config keys.
macro_rules! theme {
  (
    fields: { $($field:ident: $key:literal),* $(,)? } $(,)?
    presets: {
      $($preset:ident $(: $base:ident)? => {
        $($p_field:ident : $p_val:expr),* $(,)?
      }),* $(,)?
    }
  ) => {
    /// Colors used by the pager.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Theme {
      $(pub $field: Color,)*
    }

    impl Default for Theme {
      fn default() -> Self {
        BuiltinTheme::default().into()
      }
    }

    /// Config key without the `theme.` prefix and access to the color it sets.
    pub const THEME_MAP: &[(&str, Slot)] = &[$(($key, |t| &mut t.$field)),*];

    /// Built-in themes.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum BuiltinTheme {
      #[default]
      $($preset,)*
    }

    impl From<BuiltinTheme> for Theme {
      fn from(preset: BuiltinTheme) -> Theme {
        match preset {
          $(BuiltinTheme::$preset => Theme {
            $($p_field: $p_val,)*
            $(..BuiltinTheme::$base.into())?
          },)*
        }
      }
    }
  };
}

/// A mapping for a key in `Theme` returning its color vaue as a reference.
pub type Slot = fn(&mut Theme) -> &mut Color;

// Note that within the presets, the *first* entry is marked as default by the macro. This is a bit
// jank, but these *were* the defaults before as well.
theme! {
  fields: {
    fg: "fg",
    bg: "bg",
    status_fg: "status-fg",
    status_bg: "status-bg",
    gutter_fg: "gutter-fg",
    gutter_bg: "gutter-bg",
    filler: "filler",
    match_fg: "match-fg",
    match_bg: "match-bg",
    cur_match_fg: "current-match-fg",
    cur_match_bg: "current-match-bg",
  },
  presets: {
    Dark => {
      fg: Color::Reset,
      bg: Color::Reset,
      status_fg: Color::White,
      status_bg: Color::Black,
      gutter_fg: Color::DarkGrey,
      gutter_bg: Color::Reset,
      filler: Color::Blue,
      match_fg: Color::White,
      match_bg: Color::DarkGreen,
      cur_match_fg: Color::Black,
      cur_match_bg: Color::Green,
    },
    Light => {
      fg: Color::Reset,
      bg: Color::Reset,
      status_fg: Color::Black,
      status_bg: Color::White,
      gutter_fg: Color::Reset,
      gutter_bg: Color::Grey,
      filler: Color::Blue,
      match_fg: Color::DarkGreen,
      match_bg: Color::White,
      cur_match_fg: Color::Green,
      cur_match_bg: Color::Black,
    }
  }
}
