use std::num::NonZeroUsize;
use std::ops::RangeInclusive;

use crate::config::options::Options;
use crate::config::toml::{Entry, Table, TomlError};
use crate::search::settings::{SearchCase, SearchMode};
use crate::text::WrapMode;

const fn bad(line: usize, msg: String) -> TomlError {
  TomlError { line, msg }
}

fn string<T: Copy>(key: &str, e: &Entry, opts: &[(&str, T)]) -> Result<T, TomlError> {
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

/// Recognized keys.
const KEYS: &[&str] = &[
  "wrap",
  "tab-width",
  "ansi",
  "line-numbers",
  "print-if-fits",
  "search.case",
  "search.mode",
];

/// Apply options from the parsed config file.
pub fn apply(opts: &mut Options, table: &Table) -> Result<(), TomlError> {
  // `Table` is ordered by key, but we report problems in file order.
  let mut entries: Vec<_> = table.iter().collect();
  entries.sort_by_key(|(_, e)| e.line);
  for (key, e) in entries {
    match key.as_str() {
      "wrap" => {
        opts.wrap = string(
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
      "print-if-fits" => opts.print_if_fits = boolean(key, e)?,
      "search.case" => {
        opts.search_settings.case = string(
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
        opts.search_settings.mode = string(
          key,
          e,
          &[
            ("literal", SearchMode::Substring),
            ("regex", SearchMode::Regex),
          ],
        )?;
      },
      _ => {
        return Err(bad(
          e.line,
          format!("unknown key `{key}`; valid keys: {}", KEYS.join(", ")),
        ));
      },
    }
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
      ("print-if-fits", "true"),
      ("search.case", "\"smart\""),
      ("search.mode", "\"regex\""),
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
  fn errors_reported_in_file_order() {
    // "zzz" sorts after "aaa" but is on the first line
    let e = apply_str("zzz = 1\naaa = 2").unwrap_err();
    assert_eq!(e.line, 1);
  }
}
