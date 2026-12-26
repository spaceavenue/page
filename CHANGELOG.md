# Changelog

All notable changes to `page` are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.9.0] - 2026-12-26

### Added
- Incremental Search. Off by default. Toggle in normal view or while searching with `Alt+i`.
- `--incsearch` CLI option and `incsearch` config file key to start with incsearch on/off.

### Fixed
- `Ctrl+Backspace` not deleting word in line editing on some terminals.

## [0.8.1] - 2026-12-22

### Fixed
- streaming input flashing filler (~) for a split second
- late EOF requiring input to make final line show up

## [0.8.0] - 2026-12-16

### Added
- Filter mode to display only lines containing a pattern. Activate with `&`.
- Start searching backwards. Activate with `?`. Note that `n` / `N` still behaves like searching forward,
  as in `n` will go to the next query, and `N` to the previous. Only the search happens backwards first.
- More status bar customization woo !!
  - `{#<attribute>}...{#}` styles a span of text. See [default config](./docs/config.toml) for more info.
  - `status-format` key now split into `status-left` and `status-right` to control left and right side formatting.
  - A token inside curly braces can have a number of space before and after its name, that only show up if it's
    being rendered. Spaces outside the braces always render.
- `?` no longer displays help.

## [0.7.1] - 2026-12-12

### Fixed
- print-if-fits printing long line in no-wrap mode
- search mode not syncing follow status
- resize not syncing follow status

## [0.7.0] - 2026-12-11

### Added
- Support for following files as well as stdin (`--follow` covers both). Notes:
  - `F` toggles follow mode at runtime and scrolling upwards pauses it.
  - Scrolling to bottom resumes following by default. `G` will *always resume*.
  - `--follow-resume false` and `--follow-pause` prevent resuming when scrolling to bottom.
  - `Alt+f` to toggle resume behaviour at runtime.
  - A new key `follow-resume` accepting `true/false` controls this as well.
  - Status bar token `{follow}` shows following status: `[pinned]` or `[paused]`.
  - While following a file, if it truncated or gets replaced, the pager will handle it by showing
    the updated contents. By default, files are replaced *by name*, like `tail -F`.

- Builtin themes: `light`, `dark`. They respect the configured terminal colors. "dark" is the same
  theme as before, and is the default.
- `--theme` to set a built-in theme at runtime.
- [default config](docs/config.toml) listing all the current keys and their defaults, except for 
  the theme (which is dependent on the configured terminal colors).
- A new key `name` under `[theme]` to specify a builtin theme. Color values can still be provided
  to override the theme.

- In search prompt: move left / right by word, delete word forward / backward, clear prompt.
- Updated help screen mentions new keybinds in a "Search Mode Keybinds" section.
- Windows support, still experimental, still undecided.

## [0.6.2] - 2026-12-08

### Fixed
- A bug causing both "key pressed" and "key release" keyboard events to be registered was fixed.
  This occured on the Windows terminal, not sure if it affects any other.
- A bug causing resizing while in the search prompt to corrupt the output until search prompt
  was exited.

## [0.6.1] - 2026-12-08

### Fixed
- A bug causing compile times to blow up due to a mis-optimization by LLVM.

## [0.6.0] - 2026-12-08

### Added
- A config file. By default read from `$XDG_CONFIG_HOME/page/config.toml`,
  or `$HOME/.config/page/config.toml` if `XDG_CONFIG_HOME` is unset.
  If neither exists, we continue with only `$LESS` and CLI options applied.
- `--config` to provide config file location. If this doesn't exist, we error out.
- `--no-config` to disable config file lookup/parsing.
- Order of precedence for options : defaults -> config file -> `$LESS` -> CLI options.
- The config file format is a subset of TOML. More info in README.
- `--status-bar` to show status bar (already default), `--no-status-bar` to turn it off,
  with a config file entry as well. `Alt + s` inside the pager toggles it as well.
- Support for themes and customizing status bar template.

## [0.5.0] - 2026-12-06

### Added
- `--completions <SHELL>` prints a shell completion script.
  Supported shells: `bash`, `elvish`, `fish`, `powershell`, `nushell`, `zsh`.
- `--manpage` prints the man page.
- `--no-line-numbers` and `--no-print-if-fits` to turn off settings enabled through `$LESS`.
- A (slightly) longer description in `--help` and man page.
- Pre-built Linux binaries on GitHub releases.

### Changed
- Command-line flags now override `$LESS` in both directions.

## [0.4.0] - 2026-12-05

First release on crates.io (wahoo).

### Added
- Better `$LESS` support. Programs like `git` and `journalctl` configure `less` through it, so we
  parse and apply implemented options. See README for more info.
- `-R` is accepted and ignored (for `less` compatibility; ANSI sequences are already interpreted).

### Changed
- The terminal is restored by a `DropGuard` instead of a manual `Drop` implementation.

## [0.3.0] - 2026-11-27

### Added
- `-F` / `--print-if-fits` prints input directly and exits when it fits on one screen.
  Ignored with `-f`.
- When stdout is not a terminal the input is passed through unchanged, like `cat`.
- A capital `F` in `$LESS` enables print-if-fits.

## [0.2.0] - 2026-11-21

The version number was set to 1.0.0 for a few days and then moved back to 0.x.

### Added
- Search: `/` opens a prompt, `n` / `N` step through matches, search wraps around the document with 
  a notice. All matches are highlighted, current one is distinctly shown.
- Substring and regex matching, in smart, sensitive and ignore case. `Alt-R` and `Alt-C` to toggle
  them, and `-e`, `-l`, `-c`, `-i`, `-s` and `-S` set initial values.
- Transient notices and inline regex errors in status bar.
- Missing-input error: `page` with no file and no piped input now exits with a clap usage error.
- Colored error messages.

### Changed
- Searching and scrolling very long lines made faster. Whole blocks that cannot match are skipped,
  missing query is remembered, row counts, wrapping and parsed lines are cached.
- **Breaking:** the short `-R` is removed (it meant "no ANSI", but `less` uses it to pass ANSI through).
  ANSI interpretation is on by default and `--no-ansi` turns it off.
- `Ctrl-F` is no longer bound to search.

## [0.1.0] - 2026-11-02

Initial unreleased development.

### Added
- Lazy mmap'd file loading and streaming standard input and on-demand newline indexing.
- Soft and hard line wrapping, a no-wrap mode with horizontal scrolling, configurable tab stops.
- SGR styling, Unicode width handling including CJK and emoji ZWJ sequences, overstrike parsing
  for `git`'s help output.
- Follow mode (`-f`) for piped input, line-number gutter (`-N`), help screen and configurable
  status bar.
- Command-line parsing with clap and a guard to restore terminal on exit/panic.

[0.8.1]: https://github.com/spaceavenue/page/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/spaceavenue/page/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/spaceavenue/page/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/spaceavenue/page/compare/v0.6.2...v0.7.0
[0.6.2]: https://github.com/spaceavenue/page/compare/v0.6.1...v0.6.2
[0.6.1]: https://github.com/spaceavenue/page/compare/v0.6.0...v0.6.1
[0.6.0]: https://github.com/spaceavenue/page/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/spaceavenue/page/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/spaceavenue/page/releases/tag/v0.4.0
