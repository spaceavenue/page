use std::io::ErrorKind::NotFound;
use std::path::{Path, PathBuf};
use std::{env, fs};

use anyhow::{Result, anyhow};

use crate::config::cli::Args;
use crate::config::options::Options;
use crate::config::{file, less, toml};

/// Get default options overlaid with config file and `$LESS` values.
pub fn load(args: &Args) -> Result<Options> {
  let config = if args.no_config {
    None
  } else {
    read_config(args.config.as_deref())?
  };
  let config = config.as_ref().map(|(p, s)| (p.as_path(), s.as_str()));

  let less = env::var("LESS").unwrap_or_default();
  layer(config, &less)
}

/// Defaults, then the config file, then `$LESS`.
pub(super) fn layer(config: Option<(&Path, &str)>, less: &str) -> Result<Options> {
  // defaults
  let mut options = Options::default();

  // config
  if let Some((path, text)) = config {
    let table = toml::parse(text).map_err(|e| anyhow!("{}: {e}", path.display()))?;
    file::apply(&mut options, &table).map_err(|e| anyhow!("{}: {e}", path.display()))?;
  }

  // $LESS
  less::apply(&mut options, less);
  Ok(options)
}

/// `$XDG_CONFIG_HOME/page/config.toml`, or `$HOME/.config/page/config.toml`.
fn default_config_path() -> Option<PathBuf> {
  let base = env::var_os("XDG_CONFIG_HOME")
    .filter(|v| !v.is_empty())
    .map(PathBuf::from)
    .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
  Some(base.join("page").join("config.toml"))
}

fn read_config(given: Option<&Path>) -> Result<Option<(PathBuf, String)>> {
  let (path, needed) = match given {
    Some(p) => (p.to_path_buf(), true),
    None => match default_config_path() {
      Some(p) => (p, false),
      None => return Ok(None),
    },
  };
  match fs::read_to_string(&path) {
    Ok(text) => Ok(Some((path, text))),
    Err(e) if e.kind() == NotFound && !needed => Ok(None),
    Err(e) => Err(anyhow!("{}: {e}", path.display())),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::text::WrapMode;

  fn config(text: &str, less: &str) -> Result<Options> {
    layer(Some((Path::new("test.toml"), text)), less)
  }

  #[test]
  fn config_overrides_defaults() {
    assert_eq!(config("wrap = \"hard\"", "").unwrap().wrap, WrapMode::Hard);
  }

  #[test]
  fn less_overrides_config() {
    assert!(config("line-numbers = false", "N").unwrap().line_numbers);
  }

  #[test]
  fn explicit_config_must_exist() {
    let missing = Path::new("/blah/page/config.toml");
    assert!(read_config(Some(missing)).is_err());
  }
}
