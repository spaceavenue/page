use std::io::ErrorKind::NotFound;
use std::io::{IsTerminal, Write, stdout};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::{env, fs};

use anyhow::{Result, anyhow};
use clap::error::ErrorKind;
use clap::{Command, CommandFactory, Parser, ValueEnum, value_parser};
use clap_complete::Shell::{Bash, Elvish, Fish, PowerShell, Zsh};
use clap_complete::{Generator, generate};
use clap_complete_nushell::Nushell;
use clap_mangen::Man;

use crate::config::options::Options;
use crate::config::{file, less, toml};
use crate::search::settings::{SearchCase, SearchMode};
use crate::text::WrapMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
  Stdin,
  Path(PathBuf),
}

impl std::fmt::Display for Input {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::Stdin => write!(f, "[stdin]"),
      Self::Path(path) => write!(f, "{}", path.display()),
    }
  }
}

/// CLI choices for `--wrap` option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
enum CliWrap {
  #[default]
  Soft,
  Hard,
  #[value(name = "off", alias = "none")]
  None,
}

/// CLI choices for `--case` option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
enum CliCase {
  #[default]
  Smart,
  #[value(name = "match")]
  Sensitive,
  #[value(name = "ignore")]
  Insensitive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum CompletionShell {
  Bash,
  Elvish,
  Fish,
  Nushell,
  #[value(name = "powershell")]
  PowerShell,
  Zsh,
}

/// A simple, fast, modern terminal pager for files and piped input.
///
/// Project homepage: <https://github.com/spaceavenue/page>
#[allow(clippy::struct_excessive_bools)]
#[derive(Parser)]
#[command(version, about, author)]
struct Args {
  /// Follow stdin as new data arrives.
  #[arg(short = 'f', long = "follow")]
  follow: bool,

  /// Set line wrapping mode.
  #[arg(short = 'w', long = "wrap", value_enum, conflicts_with = "no_wrap")]
  wrap: Option<CliWrap>,

  /// Alias for `--wrap off`.
  #[arg(short = 'W', long = "no-wrap")]
  no_wrap: bool,

  /// Set initial search case sensitivity.
  #[arg(
    short = 'c',
    long = "case",
    conflicts_with = "case_ignore",
    conflicts_with = "case_match",
    conflicts_with = "case_smart"
  )]
  case: Option<CliCase>,

  /// Alias for `--case ignore`.
  #[arg(short = 'i')]
  case_ignore: bool,

  /// Alias for `--case match`.
  #[arg(short = 's')]
  case_match: bool,

  /// Alias for `--case smart`.
  #[arg(short = 'S')]
  case_smart: bool,

  /// Set initial search mode to regex.
  #[arg(short = 'e', long = "regex", conflicts_with = "literal")]
  regex: bool,

  /// Set initial search mode to literal.
  #[arg(short = 'l', long = "literal", conflicts_with = "regex")]
  literal: bool,

  /// Set tab stop width in columns (1..=256).
  #[arg(short = 't', long = "tab-width", value_parser = value_parser!(u16).range(1..=256))]
  tab_width: Option<u16>,

  /// Turn ANSI SGR escape sequence parsing off.
  #[arg(long = "no-ansi")]
  no_ansi: bool,

  /// In `less`, this turns on ANSI parsing, something we already do. Instead of erroring out, we
  /// just ignore it.
  #[arg(short = 'R', hide = true)]
  ansi_passthrough: bool,

  /// Show line numbers in gutter.
  #[arg(short = 'N', long = "line-numbers", default_value = "false")]
  line_numbers: bool,

  /// Don't show line numbers in gutter.
  #[arg(long, conflicts_with = "line_numbers")]
  no_line_numbers: bool,

  /// Print directly if input fits within terminal.
  #[arg(short = 'F', long = "print-if-fits")]
  print_if_fits: bool,

  /// Don't print directly if input fits within terminal.
  #[arg(long, conflicts_with = "print_if_fits")]
  no_print_if_fits: bool,

  /// Read the config from FILE.
  #[arg(long = "config", value_name = "FILE")]
  config: Option<PathBuf>,

  /// Don't read a config file.
  #[arg(long = "no-config", conflicts_with = "config")]
  no_config: bool,

  /// Generate shell completions.
  #[arg(long = "completions", value_enum, value_name = "SHELL")]
  completions: Option<CompletionShell>,

  /// Generate man page.
  #[arg(long = "manpage")]
  manpage: bool,

  /// File to display, or '-' for stdin.
  #[arg(value_name = "FILE")]
  file: Option<PathBuf>,
}

pub struct Cli {
  /// File or stdin.
  pub input: Input,
  /// Config options for the pager.
  pub options: Options,
}

impl Cli {
  /// Combine options from various places. The order is:
  /// config file -> `$LESS` -> CLI flags.
  fn from_args(args: Args, config: Option<(&Path, &str)>, less: &str) -> Result<Self> {
    let mut options = Options::default();
    if let Some((path, text)) = config {
      let table = toml::parse(text).map_err(|e| anyhow!("{}: {e}", path.display()))?;
      file::apply(&mut options, &table).map_err(|e| anyhow!("{}: {e}", path.display()))?;
    }
    less::apply(&mut options, less);

    let input = match args.file {
      Some(p) if p.as_os_str() == "-" => Input::Stdin,
      Some(p) => Input::Path(p),
      None => Input::Stdin,
    };
    if args.no_wrap {
      options.wrap = WrapMode::None;
    } else if let Some(wrap) = args.wrap {
      options.wrap = match wrap {
        CliWrap::Soft => WrapMode::Soft,
        CliWrap::Hard => WrapMode::Hard,
        CliWrap::None => WrapMode::None,
      }
    }

    options.search_settings.mode = if args.regex {
      SearchMode::Regex
    } else if args.literal {
      SearchMode::Substring
    } else {
      options.search_settings.mode
    };

    options.search_settings.case = if args.case_ignore {
      SearchCase::Insensitive
    } else if args.case_match {
      SearchCase::Sensitive
    } else if args.case_smart {
      SearchCase::Smart
    } else if let Some(case) = args.case {
      match case {
        CliCase::Smart => SearchCase::Smart,
        CliCase::Sensitive => SearchCase::Sensitive,
        CliCase::Insensitive => SearchCase::Insensitive,
      }
    } else {
      options.search_settings.case
    };

    if let Some(tab_width) = args.tab_width {
      options.tab_width = NonZeroUsize::new(usize::from(tab_width)).unwrap_or(NonZeroUsize::MIN);
    }

    options.initial_follow = args.follow;
    if args.no_ansi {
      options.ansi = false;
    }
    options.line_numbers = !args.no_line_numbers && (options.line_numbers || args.line_numbers);
    options.print_if_fits =
      (!args.no_print_if_fits && (options.print_if_fits || args.print_if_fits)) && !args.follow;

    Ok(Self { input, options })
  }
}

impl Cli {
  /// Parse command-line arguments from `std::env::args_os`.
  pub fn parse() -> Self {
    let args = Args::parse();
    let mut cmd = Args::command();

    let err = |e: anyhow::Error| -> ! {
      eprintln!("{e:#}");
      std::process::exit(1)
    };

    if let Some(shell) = args.completions {
      match gen_completions(&mut cmd, shell) {
        Ok(()) => std::process::exit(0),
        Err(e) => err(e),
      }
    }

    if args.manpage {
      match gen_manpage(cmd) {
        Ok(()) => std::process::exit(0),
        Err(e) => err(e),
      }
    }

    if args.file.is_none() && std::io::stdin().is_terminal() {
      Args::command()
        .error(
          ErrorKind::MissingRequiredArgument,
          "missing FILE or piped input",
        )
        .exit();
    }
    let config = if args.no_config {
      None
    } else {
      read_config(args.config.as_deref()).unwrap_or_else(|e| err(e))
    };
    let less = env::var("LESS").unwrap_or_default();
    let config = config.as_ref().map(|(p, s)| (p.as_path(), s.as_str()));

    Self::from_args(args, config, &less).unwrap_or_else(|e| err(e))
  }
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

fn gen_completions(cmd: &mut Command, shell: CompletionShell) -> Result<()> {
  let mut buf = Vec::new();
  match shell {
    CompletionShell::Bash => render(Bash, cmd, &mut buf),
    CompletionShell::Elvish => render(Elvish, cmd, &mut buf),
    CompletionShell::Fish => render(Fish, cmd, &mut buf),
    CompletionShell::Nushell => render(Nushell, cmd, &mut buf),
    CompletionShell::PowerShell => render(PowerShell, cmd, &mut buf),
    CompletionShell::Zsh => render(Zsh, cmd, &mut buf),
  }
  stdout().lock().write_all(&buf)?;
  Ok(())
}

fn render<G: Generator>(generator: G, cmd: &mut Command, buf: &mut Vec<u8>) {
  let bin_name = cmd.get_name().to_owned();
  generate(generator, cmd, bin_name, buf);
}

fn gen_manpage(cmd: Command) -> Result<()> {
  let mut w = Vec::new();
  Man::new(cmd).render(&mut w)?;
  stdout().lock().write_all(&w)?;
  Ok(())
}

#[cfg(test)]
mod tests {
  use std::iter;

  use super::*;

  fn parse_args<I, T>(args: I) -> Cli
  where
    I: IntoIterator<Item = T>,
    T: Into<String> + Clone,
  {
    try_parse_args(args).expect("expected Cli")
  }

  fn try_parse_args<I, T>(args: I) -> anyhow::Result<Cli>
  where
    I: IntoIterator<Item = T>,
    T: Into<String> + Clone,
  {
    let args = iter::once(String::from("page")).chain(args.into_iter().map(Into::into));
    let args = Args::try_parse_from(args)?;
    Cli::from_args(args, None, "")
  }

  fn with_config(args: &[&str], config: &str, less: &str) -> anyhow::Result<Cli> {
    let args = iter::once("page").chain(args.iter().copied());
    let args = Args::try_parse_from(args)?;
    Cli::from_args(args, Some((Path::new("test.toml"), config)), less)
  }

  #[test]
  fn defaults() {
    let cli = parse_args(vec!["file.txt"]);
    assert_eq!(cli.input, Input::Path(PathBuf::from("file.txt")));
    assert_eq!(cli.options.wrap, WrapMode::Soft);
    assert!(cli.options.ansi);
    assert_eq!(cli.options.tab_width.get(), 8);
    assert!(!cli.options.line_numbers);
    assert!(!cli.options.initial_follow);
  }

  #[test]
  fn flags_parsed() {
    let cli = parse_args([
      "--follow",
      "--wrap",
      "hard",
      "--no-ansi",
      "--tab-width",
      "4",
      "--line-numbers",
      "-",
    ]);
    assert_eq!(cli.input, Input::Stdin);
    assert!(cli.options.initial_follow);
    assert_eq!(cli.options.wrap, WrapMode::Hard);
    assert!(!cli.options.ansi);
    assert_eq!(cli.options.tab_width.get(), 4);
    assert!(cli.options.line_numbers);
  }

  #[test]
  fn invalid_tab_widths_rejected() {
    assert!(try_parse_args(["--tab-width", "0", "file"]).is_err());
    assert!(try_parse_args(["--tab-width", "257", "file"]).is_err());
  }

  #[test]
  fn config_overrides_defaults() {
    let cli = with_config(&["f"], "wrap = \"hard\"", "").unwrap();
    assert_eq!(cli.options.wrap, WrapMode::Hard);
  }

  #[test]
  fn precedence_check() {
    // config turns it on
    let cli = with_config(&["f"], "print-if-fits = true", "").unwrap();
    assert!(cli.options.print_if_fits);
    // config turns it off, LESS turns it on
    let cli = with_config(&["f"], "line-numbers = false", "F").unwrap();
    assert!(!cli.options.line_numbers);
    // config turns it off, LESS turns it on, cli turns it off
    let cli = with_config(&["--no-print-if-fits", "f"], "print-if-fits = false", "").unwrap();
    assert!(!cli.options.print_if_fits);
  }

  #[test]
  fn explicit_config_must_exist() {
    let missing = Path::new("/blah/page/config.toml");
    assert!(read_config(Some(missing)).is_err());
  }
}
