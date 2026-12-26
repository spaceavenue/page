use std::num::NonZeroUsize;
use std::ops::RangeInclusive;

use crossterm::style::Color;

use crate::config::Options;
use crate::config::toml::{Entry, Table, TomlError};
use crate::search::settings::{SearchCase, SearchMode};
use crate::text::WrapMode;
use crate::ui::theme::{BUILTIN_THEME_MAP, THEME_MAP, parse_color};

const fn bad(line: usize, msg: String) -> TomlError {
  TomlError { line, msg }
}

fn string<'a>(key: &'a str, e: &'a Entry) -> Result<&'a str, TomlError> {
  e.value
    .str()
    .ok_or_else(|| bad(e.line, format!("`{key}` must be a string")))
}

fn str_opt<T: Copy>(key: &str, e: &Entry, opts: &[(&str, T)]) -> Result<T, TomlError> {
  let s = e
    .value
    .str()
    .ok_or_else(|| bad(e.line, format!("`{key}` must be a string")))?;
  opts
    .iter()
    .find(|(n, _)| *n == s)
    .map(|(_, v)| *v)
    .ok_or_else(|| {
      let names = opts.iter().map(|(n, _)| *n).collect::<Vec<&str>>();
      bad(
        e.line,
        format!("`{key}` must be one of: {}", names.join(", ")),
      )
    })
}

fn color(key: &str, e: &Entry) -> Result<Color, TomlError> {
  let color = e
    .value
    .str()
    .ok_or_else(|| bad(e.line, format!("`{key}` must be a string")))?;

  parse_color(color).ok_or_else(|| {
    bad(
      e.line,
      format!("`{key}` must be a `#rrggbb` color or a color name"),
    )
  })
}

fn boolean(key: &str, e: &Entry) -> Result<bool, TomlError> {
  let b = e
    .value
    .boolean()
    .ok_or_else(|| bad(e.line, format!("`{key}` must be a boolean")))?;
  Ok(b)
}

fn range(key: &str, e: &Entry, range: RangeInclusive<u64>) -> Result<u64, TomlError> {
  let n = e
    .value
    .num()
    .ok_or_else(|| bad(e.line, format!("`{key}` must be an integer")))?
    .cast_unsigned();
  if !range.contains(&n) {
    let (lo, hi) = (range.start(), range.end());
    return Err(bad(
      e.line,
      format!("`{key}` must be between {lo} and {hi}"),
    ));
  }
  Ok(n)
}

#[cold]
#[inline(never)]
fn unknown_key(key: &str, line: usize) -> TomlError {
  let mut valid = KEYS.join(", ");
  for (name, _) in THEME_MAP {
    valid.push_str(", theme.");
    valid.push_str(name);
  }
  bad(line, format!("unknown key `{key}`; valid keys: {valid}"))
}

/// Recognized keys outside `[theme]`, whose keys come from `THEME_MAP`.
const KEYS: &[&str] = &[
  "wrap",
  "tab-width",
  "ansi",
  "line-numbers",
  "follow-resume",
  "print-if-fits",
  "status-bar",
  "status-left",
  "status-right",
  "theme.name",
  "search.case",
  "search.mode",
  "incsearch",
];

/// Apply options from the parsed config file.
pub fn apply(opts: &mut Options, table: &Table) -> Result<(), TomlError> {
  // `Table` is ordered by key, but we report problems in file order.
  let mut entries: Vec<_> = table.iter().collect();
  entries.sort_by_key(|(_, e)| e.line);

  let mut base_theme = None;
  let mut theme_overrides = Vec::new();

  for (key, e) in entries {
    match key.as_str() {
      "wrap" => {
        opts.wrap = str_opt(
          key,
          e,
          &[
            ("soft", WrapMode::Soft),
            ("hard", WrapMode::Hard),
            ("off", WrapMode::None),
          ],
        )?;
      },
      "tab-width" => {
        // this is infallible
        let width = usize::try_from(range(key, e, 1..=256)?).unwrap_or(1);
        opts.tab_width = NonZeroUsize::new(width).unwrap_or(NonZeroUsize::MIN);
      },
      "ansi" => opts.ansi = boolean(key, e)?,
      "line-numbers" => opts.line_numbers = boolean(key, e)?,
      "follow-resume" => opts.follow_resume = boolean(key, e)?,
      "print-if-fits" => opts.print_if_fits = boolean(key, e)?,
      "status-bar" => opts.status_bar = boolean(key, e)?,
      "status-left" => opts
        .ui
        .status
        .set_left(string(key, e)?)
        .map_err(|err| bad(e.line, format!("invalid status template: {err}")))?,
      "status-right" => opts
        .ui
        .status
        .set_right(string(key, e)?)
        .map_err(|err| bad(e.line, format!("invalid status template: {err}")))?,
      "search.case" => {
        opts.search_settings.case = str_opt(
          key,
          e,
          &[
            ("match", SearchCase::Sensitive),
            ("ignore", SearchCase::Insensitive),
            ("smart", SearchCase::Smart),
          ],
        )?;
      },
      "search.mode" => {
        opts.search_settings.mode = str_opt(
          key,
          e,
          &[
            ("literal", SearchMode::Substring),
            ("regex", SearchMode::Regex),
          ],
        )?;
      },
      "incsearch" => opts.incsearch = boolean(key, e)?,
      "theme.name" => {
        base_theme = Some(str_opt(key, e, BUILTIN_THEME_MAP)?);
      },
      _ if let Some(theme) = key.strip_prefix("theme.")
        && let Some(found) = THEME_MAP.iter().find(|(t, _)| *t == theme) =>
      {
        theme_overrides.push((found.1, color(key, e)?));
      },
      _ => return Err(unknown_key(key, e.line)),
    }
  }
  if let Some(base) = base_theme {
    opts.ui.theme = base.into();
  }
  for (m, c) in theme_overrides {
    *m(&mut opts.ui.theme) = c;
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::config::toml;

  fn apply_str(text: &str) -> Result<Options, TomlError> {
    let mut opts = Options::default();
    apply(&mut opts, &toml::parse(text).unwrap())?;
    Ok(opts)
  }

  #[test]
  fn listed_keys_accepted() {
    // on sample values per key in `KEYS` to check if a key is only added to one list.
    let samples = [
      ("wrap", "\"hard\""),
      ("tab-width", "4"),
      ("ansi", "false"),
      ("line-numbers", "true"),
      ("follow-resume", "true"),
      ("print-if-fits", "true"),
      ("status-bar", "true"),
      ("status-left", "\"{{filename}}\""),
      ("status-right", "\"{{percent}}\""),
      ("theme.name", "\"light\""),
      ("search.case", "\"smart\""),
      ("search.mode", "\"regex\""),
      ("incsearch", "true"),
    ];
    assert_eq!(samples.len(), KEYS.len());
    for (key, value) in samples {
      let line = match key.split_once('.') {
        Some((section, key)) => format!("[{section}]\n{key} = {value}"),
        None => format!("{key} = {value}"),
      };
      assert!(KEYS.contains(&key));
      apply_str(&line).unwrap();
    }
    for (key, _) in THEME_MAP {
      apply_str(&format!("[theme]\n{key} = \"#000000\"")).unwrap();
    }
  }

  #[test]
  fn tab_width_range_check() {
    assert!(apply_str("tab-width = 0").is_err());
    assert!(apply_str("tab-width = -1").is_err());
    assert_eq!(apply_str("tab-width = 256").unwrap().tab_width.get(), 256);
    assert!(apply_str("tab-width = 257").is_err());
  }

  #[test]
  fn type_and_value_errors() {
    let e = apply_str("ansi = true\nwrap = 5").unwrap_err();
    assert_eq!((e.line, e.msg.as_str()), (2, "`wrap` must be a string"));
    let e = apply_str("wrap = \"sideways\"").unwrap_err();
    assert!(e.msg.contains("soft, hard, off"), "{}", e.msg);
  }
  #[test]
  fn color_values_parse() {
    assert_eq!(
      apply_str("[theme]\nstatus-fg = \"#ff0000\"")
        .unwrap()
        .ui
        .theme
        .status_fg,
      Color::Rgb { r: 255, g: 0, b: 0 }
    );
    assert!(apply_str("[theme]\nstatus-fg = \"#red\"").is_err());
  }
  #[test]
  fn errors_reported_in_file_order() {
    // "zzz" sorts after "aaa" but is on the first line
    let e = apply_str("zzz = 1\naaa = 2").unwrap_err();
    assert_eq!(e.line, 1);
  }
}
