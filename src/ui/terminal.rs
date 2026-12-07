use std::io::{Result, Stdout, Write, stdout};
use std::mem::DropGuard;

use crossterm::cursor::SetCursorStyle;
use crossterm::style::Color;
use crossterm::terminal::{
  EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use crossterm::{cursor, execute};

use crate::ui::theme::Theme;

/// Enter raw mode and alternate screen, installing a panic hook to restore terminal state.
///
/// # Errors
///
/// Returns an error if enabling raw mode or switching to alternate screen fails.
pub fn init(theme: &Theme) -> Result<DropGuard<Stdout, fn(Stdout)>> {
  enable_raw_mode()?;

  let mut guard: DropGuard<Stdout, fn(Stdout)> = DropGuard::new(stdout(), |mut stdout| {
    let _ = restore_terminal(&mut stdout);
  });

  execute!(guard, EnterAlternateScreen, cursor::Hide)?;

  // we set these to Color::Reset, but if the user sets them via config file they *will* be
  // Color::Rgb (see: src/config/file.rs). that's a bit of a shaky foundation, but it works.
  if let Color::Rgb { r, g, b } = theme.fg {
    // also has to be via raw CSI otherwise it'll break all the crossterm ResetColor commands
    write!(guard, "\x1b]10;#{r:02x}{g:02x}{b:02x}\x07")?;
    guard.flush()?;
  }

  if let Color::Rgb { r, g, b } = theme.bg {
    write!(guard, "\x1b]11;#{r:02x}{g:02x}{b:02x}\x07")?;
    guard.flush()?;
  }

  // panic hook to restore terminal on panic
  let default_panic = std::panic::take_hook();
  std::panic::set_hook(Box::new(move |info| {
    let _ = restore_terminal(&mut stdout());
    default_panic(info);
  }));

  Ok(guard)
}

fn restore_terminal(stdout: &mut Stdout) -> Result<()> {
  // reset the fg and bg colors we set
  write!(stdout, "\x1b]110\x07\x1b]111\x07")?;
  stdout.flush()?;

  execute!(
    stdout,
    LeaveAlternateScreen,
    SetCursorStyle::DefaultUserShape,
    cursor::Show
  )?;
  disable_raw_mode()
}
