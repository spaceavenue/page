# page

A simple, modern terminal pager written in Rust.

<p align="center">
  <img src="./docs/ffmpeg_manpage.png" alt="page displaying ffmpeg's manpage, processed via batman, with a custom theme" /><br>
  page displaying ffmpeg's manpage, with a custom theme
</p>
<p align="center">
  <a href="https://crates.io/crates/page"><img src="https://img.shields.io/crates/v/page.svg"></img></a>
  <a href="https://crates.io/crates/page"><img src="https://img.shields.io/crates/d/page.svg"></img></a>
  <a href="./LICENSE"><img src="https://img.shields.io/crates/l/page.svg"></img></a>
</p>

## Table of Contents
- [Features](#features)
- [Build and Install](#build-and-install)
- [Usage](#usage)
- [CLI Options](#command-line-options)
- [Keybinds](#keybinds)
  - [Normal Mode](#normal-mode-keybinds)
  - [Search Mode](#search-mode-keybinds)
- [Config File](#config-file)
- [`$LESS` Compatibility](#less-compatibility)
- [Windows Compatibility](#windows-compatibility)
- [Limitations](#limitations)
- [License](#license)

## Features

- Instantly open large files. Data gets chunked in when needed and newlines get indexed lazily.
- Regex / Literal search, with variable case sensitivity and search highlighting.
- Filter mode built on top of search, to filter lines that contain a pattern.
- ANSI Color (16, 256, truecolor) support, Unicode-aware wrapping (soft, hard, or off with horizontal scroll).
- Parses `$LESS` so `PAGER=page` (mostly) Just Works™.
- Follow mode for both stdin and files (like `tail -f`), including truncation and rotation handling.
- Config file and theming support.

## Build and Install

### Pre-built

Grab a binary from [Releases](https://github.com/spaceavenue/page/releases) and put it somewhere in your `$PATH`.

### Packages

Releases newer than v0.7.0 include `.deb` and `.rpm` packages for x86_64 and aarch64:

```bash
sudo apt install ./page_*.deb   # Debian, Ubuntu

sudo dnf install ./page-*.rpm   # Fedora
```

With Nix (flakes enabled):

```bash
nix run github:spaceavenue/page -- --help
```

### From source

> [!NOTE]
> Requires [Rust](https://www.rust-lang.org/tools/install) (v1.100.x or up).

Install directly into `$CARGO_HOME/bin` (`~/.cargo/bin` by default).

From [crates.io](https://crates.io/crates/page):

```bash
cargo install page
```

From the `main` branch:

```bash
cargo install --git 'https://github.com/spaceavenue/page.git' page
```

Build from the cloned repo:

```bash
git clone https://github.com/spaceavenue/page.git
cd page

cargo build --release

target/release/page --help
```

## Usage

```bash
# View a file
page /var/log/pacman.log

# Stream from standard input
dmesg -w | page

# Hard wrapping
page --wrap hard awawa.conf

# Print to stdout if file fits
page --print-if-fits shoulda_used_cat.lol

# Line numbers
page -N my_cool_file_with_lines.txt

# Follow a file as it grows
page -f ~/.cache/helix/helix.log
```

### Command-Line Options
<details><summary> Click to expand </summary>

| Short            | Long                     | Description                                                |
|------------------|--------------------------|------------------------------------------------------------|
| `-f`             | `--follow`               | Follow mode (scroll on new input on stdin / file)          |
| -                | `--follow-resume <bool>` | Resume follow when scrolling to end: `true` / `false`      |
| -                | `--follow-pause`         | Alias for `--follow-resume false`                          |
| `-w`             | `--wrap <MODE>`          | Line wrap strategy: `soft`, `hard`, or `off`               |
| `-W`             | `--no-wrap`              | Alias for `--wrap off`                                     |
| -                | `--no-ansi`              | Disable ANSI escape codes parsing                          |
| `-N`             | `--line-numbers`         | Line numbers in gutter                                     |
| `-F`             | `--print-if-fits`        | Print directly to terminal if input fits                   |
| `-t`             | `--tab-width <N>`        | Number of columns between tab stops (1–256)                |
| -                | `--status-bar`           | Render status bar                                          |
| `-c`             | `--case <CASE>`          | Search case sensitivity: `smart`, `match`, `ignore`        |
| `-s`, `-i`, `-S` | -                        | Aliases for `--case match`, `--case ignore`,`--case smart` |
| `-e`             | `--regex`                | Set initial search mode to regex                           |
| `-l`             | `--literal`              | Set initial search mode to literal                         |
| -                | `--config`               | Path to config file                                        |
| -                | `--theme`                | Set a builtin theme: `dark`, `light`                       |
| -                | `--completions`          | Generate shell completions                                 |
| -                | `--manpage`              | Generate `man` page                                        |
| `-h`             | `--help`                 | Print help                                                 |

Certain options are *negatable* to allow overriding `$LESS` / config file. See `page --help` for more info.

</details>

### Keybinds

#### Normal Mode Keybinds
<details><summary> Click to expand </summary>

| Key                         | Action                                                |
|-----------------------------|-------------------------------------------------------|
| `j` / `Down` / `Enter`      | line down                                             |
| `k` / `Up`                  | line up                                               |
| `Space` / `PgDn` / `Ctrl-f` | page down                                             |
| `PgUp` / `Ctrl-b`           | page up                                               |
| `Ctrl-d` / `Ctrl-u`         | half page down / up                                   |
| `g` / `Home`                | go to top                                             |
| `Shift-g` / `End`           | go to bottom                                          |
| `Left` / `Right`            | scroll horizontally (no wrap mode)                    |
| `0`                         | reset horizontal scroll                               |
| `Shift-f`                   | toggle follow mode                                    |
| `Alt-f`                     | toggle follow resume / pause                          |
| `&`                         | filter lines matching pattern. clear with empty query |
| `/`                         | start searching                                       |
| `?`                         | start searching backwards                             |
| `Alt-r`                     | toggle between regex and literal modes                |
| `Alt-c`                     | cycle between smart -> match -> ignore case           |
| `Alt-i`                     | toggle incremental search                             |
| `Alt-s`                     | toggle status bar                                     |
| `h`                         | help screen                                           |
| `q` / `Esc` / `Ctrl-c`      | quit                                                  |

Note: unlike `less`, pressing `n` and `N` after backwards search (`?`) still go to next and prev match.

</details>

#### Search Mode Keybinds
<details><summary> Click to expand </summary>

| Key                              | Action                            |
|----------------------------------|-----------------------------------|
| `Ctrl-c` / `Esc`                 | stop searching                    |
| `Enter`                          | execute search                    |
| `Left` / `Right`                 | move cursor left / right          |
| `Ctrl-Left` / `Ctrl-Right`       | move cursor left / right one word |
| `Backspace` / `Delete`           | delete character left / right     |
| `Ctrl-Backspace` / `Ctrl-Delete` | delete word left / right          |
| `Home`                           | move cursor to beginning of query |
| `End`                            | move cursor to end of query       |
| `Ctrl-l`                         | clear query                       |

</details>

### Config File

You can configure `page` via a config file.

By default, it will read from `$XDG_CONFIG_HOME/page/config.toml`, or `$HOME/.config/page/config.toml` if `XDG_CONFIG_HOME` is unset.

To specify your own config file path, use `--config`, or disable reading config with `--no-config`.
Note that if an explicitly provided path doesnt exist, it will return an error.

The format is a subset of TOML. The following is not allowed, and will result in an error:
- Keys with special chars other than `-` and `_`. This includes whitespace, so `"some key"` doesn't work.
- Multi-line strings/literals/arrays.
- Floating point values.
- Strings with escaped values other than: `\\, \", \n, \r, \t`.
- Inline tables (like `these = { some = "hey guys", final = "jarona" }`).
- Table arrays like `[[sorrytokeepyouwaiting]]`

See [default config](./docs/config.toml) for accepted keys with their default values.
> Note that as new options are added, this file may lag behind because I'm forgetful. Sorgy.

The order of precedence for options is: defaults -> config file -> `$LESS` -> CLI options.

### `$LESS` Compatibility

Many programs (like `git` and `journalctl`) commonly configure `less` through the `$LESS` environment variable, so `page` parses it to offer basic `less` compatibility as well. This allows using `PAGER=page` to *some* extent.

This does mean there's a disconnect between the CLI options (as in `LESS=S page` != `page -S`). This is a deliberate compromise for compatibility sake, don't rely on it.

Only supported CLI actions are handled, rest are ignored silently. More may be available in the future. Below is a table of the options and effects.

| In `$LESS` | Long form              | Effect in `page`                                   |
|------------|------------------------|----------------------------------------------------|
| `F`        | `--quit-if-one-screen` | Print and exit if the input fits                   |
| `R`        | `--RAW-CONTROL-CHARS`  | Ignored, we already process ANSI                   |
| `N`        | `--LINE-NUMBERS`       | Show line numbers                                  |
| `S`        | `--chop-long-lines`    | Do not wrap long lines                             |
| `i`        | `--ignore-case`        | Smart-case search                                  |
| `I`        | `--IGNORE-CASE`        | Case-insensitive search                            |
| `x<n>`     | `--tabs=<n>`           | Tab width of `n` (1–256). Only the first of a list |

Some limitations:

- Startup commands (`+F`, `+G`, ...) are skipped.
- Resetting an option with `-+` is not supported.
- Long options must be written in full. Abbreviations are not recognized.
- Command-line flags take precedence over `$LESS`.

### Windows Compatibility

`page` compiles and runs on Windows, but I don't have consistent access to a Windows box. This makes it difficult to test new changes, and so Windows support will remain experimental for now (though I'll try to limit platform specific code). If someone on Windows wants to test / develop for it they're welcome to do so :)

## Limitations

Apart from the above mentioned `$LESS` and config file format limitations, a couple others exist:

- The line number and percentage in status bar only show how much has been *indexed*, and we index *lazily*. A true count cannot be shown until the entire buffer is indexed.
- Stdin grows buffer infinitely. Strategies to fix this below.
- Buffer stays entirely in memory. This ones the most egregious and goes for both stdin and files. A newly opened file only takes up 64KB, but it only grows as we scroll down. Stdin also only appends. Hitting `G` or a full scan on a 100MB file loads it entirely into memory. Some strategies:
  - Split files into blocks, store only a set amount in an LRU cache. This is what `less` does. The rest of the pager, however, works on contiguous slices, so it will need a big refactor. Ouch.
  - For stdin and growing files, spill over data into a tempfile or pop earliest data entirely after a configurable limit. The latter does limit scrollback.
  - Do nothing, at least for files in non-follow mode. We can check if the entire file will fit in memory and error / warn. Still an error, but not an OOM error. Could combine with the option above.
- In follow mode:
  - Truncate-then-regrow between two polls is undetected: the pager polls at 16ms, so if a file is truncated and written to in that period it will show up as a regular append. This is a limitation of a length check on the same inode (hopefully we poll fast enough that it doesn't surface).
  - File *replacement* on Windows: it does not work. A file opened without `FILE_SHARE_DELETE` cannot be renamed by another process anyway. I might add support in the future, but it isn't a priority. Truncation still works regardless.

## License

This project is licensed under the [MIT License](LICENSE).
