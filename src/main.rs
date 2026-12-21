mod buffer;
mod config;
mod output;
mod pager;
mod scroll;
mod search;
mod text;
mod ui;

use std::io::{IsTerminal, stdout};
use std::time::Duration;

use anyhow::Context;
use buffer::Buffer;
use config::cli::Cli;
use crossterm::terminal;
use pager::Pager;
use ui::viewport::Viewport;

fn main() -> anyhow::Result<()> {
  let cli = Cli::parse();
  if !stdout().is_terminal() {
    return output::passthrough(&cli.input, &mut stdout().lock())
      .with_context(|| format!("failed to read path: {}", cli.input));
  }
  let mut buffer = Buffer::load(&cli.input)?;

  let term_size = terminal::size()?;
  let (width, height) = (term_size.0.into(), term_size.1.into());
  let viewport = Viewport::new(width, height, true);

  if cli.options.print_if_fits {
    buffer.wait_for_lines(height, None)?;
    if output::fits(&mut buffer, &cli.options, viewport) {
      return output::print_screen(&buffer, &cli.options, viewport, &mut stdout().lock());
    }
  }

  buffer.wait_for_lines(height, Some(Duration::from_millis(100)))?;
  let _guard = ui::terminal::init(&cli.options.ui.theme)?;
  Pager::new(viewport, buffer, cli.input.to_string(), cli.options).run()
}
