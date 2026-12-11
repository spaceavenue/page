use std::io::{IsTerminal, Write, stdout};
use std::num::NonZeroUsize;
use std::path::PathBuf;

use anyhow::Result;
use clap::error::ErrorKind;
use clap::{Command, CommandFactory, Parser, ValueEnum, value_parser};
use clap_complete::Shell::{Bash, Elvish, Fish, PowerShell, Zsh};
use clap_complete::{Generator, generate};
use clap_complete_nushell::Nushell;
use clap_mangen::Man;

use crate::buffer::Input;
use crate::config::{Options, load};
use crate::search::settings::{SearchCase, SearchMode};
use crate::text::WrapMode;
use crate::ui::theme::BuiltinTheme;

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
pub struct Args {
  /// File to display, or '-' for stdin.
  #[arg(value_name = "FILE")]
  file: Option<PathBuf>,

  /// Follow stdin or FILE as new data arrives.
  ///
  /// By default, this resumes following when scrolling to the end of the buffer. Set
  /// `--follow-resume false` or `--follow-pause` to change this.
  #[arg(short = 'f', long)]
  follow: bool,

  /// Set whether scrolling to bottom should resume following (default: true).
  #[arg(long)]
  follow_resume: Option<bool>,

  /// Alias for `--follow-resume false`.
  #[arg(long)]
  follow_pause: bool,

  /// Set line wrapping mode.
  #[arg(short = 'w', long)]
  wrap: Option<WrapMode>,

  /// Alias for `--wrap off`.
  #[arg(short = 'W', long, conflicts_with = "wrap")]
  no_wrap: bool,

  /// Set tab stop width in columns (1..=256).
  #[arg(short = 't', long, value_parser = value_parser!(u16).range(1..=256))]
  tab_width: Option<u16>,

  /// Turn ANSI SGR escape sequence parsing off.
  #[arg(long)]
  no_ansi: bool,

  /// In `less`, this turns on ANSI parsing, something we already do. Instead of erroring out, we
  /// just ignore it.
  #[arg(short = 'R', hide = true)]
  ansi_passthrough: bool,

  /// Show line numbers in gutter.
  #[arg(short = 'N', long, default_value = "false")]
  line_numbers: bool,

  /// Don't show line numbers in gutter.
  #[arg(long, conflicts_with = "line_numbers")]
  no_line_numbers: bool,

  /// Print directly if input fits within terminal.
  #[arg(short = 'F', long)]
  print_if_fits: bool,

  /// Don't print directly if input fits within terminal.
  #[arg(long, conflicts_with = "print_if_fits")]
  no_print_if_fits: bool,

  /// Show status bar.
  #[arg(long)]
  status_bar: bool,

  /// Don't show status bar.
  #[arg(long, conflicts_with = "status_bar")]
  no_status_bar: bool,

  /// Set initial search case sensitivity.
  #[arg(short = 'c', long, conflicts_with_all = ["case_ignore", "case_match", "case_smart"])]
  case: Option<SearchCase>,

  /// Alias for `--case ignore`.
  #[arg(short = 'i', conflicts_with_all = ["case", "case_match", "case_smart"])]
  case_ignore: bool,

  /// Alias for `--case match`.
  #[arg(short = 's', conflicts_with_all = ["case", "case_ignore", "case_smart"])]
  case_match: bool,

  /// Alias for `--case smart`.
  #[arg(short = 'S', conflicts_with_all = ["case", "case_ignore", "case_match"])]
  case_smart: bool,

  /// Set initial search mode to regex.
  #[arg(short = 'e', long, conflicts_with = "literal")]
  regex: bool,

  /// Set initial search mode to literal.
  #[arg(short = 'l', long, conflicts_with = "regex")]
  literal: bool,

  /// Read the config from FILE.
  #[arg(long, value_name = "FILE")]
  pub config: Option<PathBuf>,

  /// Don't read a config file.
  #[arg(long, conflicts_with = "config")]
  pub no_config: bool,

  /// Apply a built-in theme (default: dark).
  #[arg(long)]
  theme: Option<BuiltinTheme>,

  /// Generate shell completions.
  #[arg(long, value_enum, value_name = "SHELL")]
  completions: Option<CompletionShell>,

  /// Generate man page.
  #[arg(long)]
  manpage: bool,
}

pub struct Cli {
  /// File or stdin.
  pub input: Input,
  /// Config options for the pager.
  pub options: Options,
}

impl Cli {
  /// Apply CLI flags on top of `options`.
  fn from_args(args: &Args, mut options: Options) -> Self {
    let input = match args.file {
      Some(ref p) if p.as_os_str() == "-" => Input::Stdin,
      Some(ref p) => Input::Path(p.clone()),
      None => Input::Stdin,
    };

    if args.no_wrap {
      options.wrap = WrapMode::None;
    } else if let Some(wrap) = args.wrap {
      options.wrap = wrap;
    }

    options.search_settings.mode = if args.regex {
      SearchMode::Regex
    } else if args.literal {
      SearchMode::Substring
    } else {
      options.search_settings.mode
    };

    if let Some(case) = args
      .case
      .or_else(|| args.case_ignore.then_some(SearchCase::Insensitive))
      .or_else(|| args.case_match.then_some(SearchCase::Sensitive))
      .or_else(|| args.case_smart.then_some(SearchCase::Smart))
    {
      options.search_settings.case = case;
    }

    if let Some(tab_width) = args.tab_width {
      options.tab_width = NonZeroUsize::new(usize::from(tab_width)).unwrap_or(NonZeroUsize::MIN);
    }

    if let Some(theme) = args.theme {
      options.ui.theme = theme.into();
    }

    options.initial_follow = args.follow;

    if let Some(follow_resume) = args.follow_resume {
      options.follow_resume = follow_resume;
    } else if args.follow_pause {
      options.follow_resume = false;
    }

    if args.no_ansi {
      options.ansi = false;
    }

    options.status_bar = !args.no_status_bar && (options.status_bar || args.status_bar);

    options.line_numbers = !args.no_line_numbers && (options.line_numbers || args.line_numbers);

    options.print_if_fits =
      (!args.no_print_if_fits && (options.print_if_fits || args.print_if_fits)) && !args.follow;

    Self { input, options }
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
    let options = load::load(&args).unwrap_or_else(|e| err(e));
    Self::from_args(&args, options)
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
  use std::path::Path;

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
    Ok(Cli::from_args(&args, Options::default()))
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
  fn flags_override_config_and_less() {
    let config = "print-if-fits = true\nwrap = \"hard\"";
    let options = load::layer(Some((Path::new("test.toml"), config)), "N").unwrap();
    let args = ["page", "--no-print-if-fits", "--no-line-numbers", "f"];
    let cli = Cli::from_args(&Args::try_parse_from(args).unwrap(), options);
    assert!(!cli.options.print_if_fits);
    assert!(!cli.options.line_numbers);
    assert_eq!(cli.options.wrap, WrapMode::Hard);
  }

  #[test]
  fn invalid_tab_widths_rejected() {
    assert!(try_parse_args(["--tab-width", "0", "file"]).is_err());
    assert!(try_parse_args(["--tab-width", "257", "file"]).is_err());
  }
}
