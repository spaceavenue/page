use crossterm::style::Color;

/// Defines `Theme`, its defaults and config keys.
macro_rules! theme {
  ( fields: { $($field:ident: $key:literal),* $(,)? } $(,)? ) => {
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

  };
}

/// A mapping for a key in `Theme` returning its color vaue as a reference.
pub type Slot = fn(&mut Theme) -> &mut Color;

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
}

/// Parse a color written as `#rrggbb` or as a color name such as `red` or `dark_red`.
#[must_use]
pub fn parse_color(source: &str) -> Option<Color> {
  let Some(hex) = source.strip_prefix('#') else {
    return Color::try_from(source).ok();
  };
  if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
    return None;
  }
  let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
  Some(Color::Rgb { r, g, b })
}

/// Built-in themes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum BuiltinTheme {
  #[default]
  Dark,
  Light,
}

impl From<BuiltinTheme> for Theme {
  fn from(preset: BuiltinTheme) -> Self {
    match preset {
      BuiltinTheme::Dark => Self {
        fg: Color::Reset,
        bg: Color::Reset,
        status_fg: Color::White,
        status_bg: Color::Black,
        gutter_fg: Color::DarkGrey,
        gutter_bg: Color::Reset,
        filler: Color::Blue,
        match_fg: Color::White,
        match_bg: Color::DarkBlue,
        cur_match_fg: Color::Black,
        cur_match_bg: Color::DarkGreen,
      },
      BuiltinTheme::Light => Self {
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
      },
    }
  }
}

pub const BUILTIN_THEME_MAP: &[(&str, BuiltinTheme)] =
  &[("dark", BuiltinTheme::Dark), ("light", BuiltinTheme::Light)];
