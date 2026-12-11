# page

A simple, modern terminal pager written in Rust.

## Features

- Instantly open large files.
- Unicode and ANSI SGR styling support. Bold, dim, italic, underline, reverse, 16 standard colors, 256-color palette, and 24-bit RGB truecolor all work. Styling is tracked across wrapped screen rows.
- Supports soft (breaks on whitespace) and hard wrapping, and a "no wrap" mode to disable it, with support for horizontal scrolling.
- Configurable tab stops, line numbers in the gutter and a help screen to show keymap.
- Regex and Substring searching with Smart, Sensitive and Insensitive case, and search highlighting.
- Follow mode for both stdin and files.
- Config file and theming support.

## Installation

### Pre-built

Grab a binary from [Releases](https://github.com/spaceavenue/page/releases) and put it somewhere in your `$PATH`.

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

### Building

```bash
# Clone the repository
git clone https://github.com/spaceavenue/page.git
cd page

# Build a release binary
cargo build --release

# Binary is accessible at ./target/release/page
target/release/page --help
```

## Usage

```bash
# View a file
page path/to/large_file.log

# Stream from standard input
dmesg -w | page

# Follow growing streaming input
journalctl -f | page -f

# Follow growing file (like tail -f)
page -f /var/log/pacman.log

# Wrap at terminal width
page --wrap hard long_lines.txt

# Show line numbers
page -N source_code.rs

# Chop long lines and scroll horizontally
page -W long_lines.txt

# Disable ANSI escape processing
page --no-ansi styled_output.txt

# Custom tab width
page --tab-width 4 source_code.rs
```

### Command-Line Options

| Short | Long                     | Description                                                |
|-------|--------------------------|------------------------------------------------------------|
| `-f`  | `--follow`               | Follow mode (scroll on new input on stdin / file)          |
| `-f`  | `--follow-resume <bool>` | Resume follow when scrolling to end: `true` / `false`      |
| `-f`  | `--follow-pause`         | Alias for `--follow-resume false`                          |
| `-w`  | `--wrap <MODE>`          | Line wrap strategy: `soft`, `hard`, or `off`               |
| `-W`  | `--no-wrap`              | Alias for `--wrap off`                                     |
|       | `--no-ansi`              | Disable ANSI escape codes parsing                          |
| `-N`  | `--line-numbers`         | Show line numbers in gutter                                |
|       | `--no-line-numbers`      | Don't show line numbers in gutter                          |
| `-F`  | `--print-if-fits`        | Print directly to terminal if input fits                   |
|       | `--no-print-if-fits`     | Don't print directly to terminal if input fits             |
| `-t`  | `--tab-width <N>`        | Number of columns between tab stops (1–256)                |
|       | `--status-bar`           | Render status bar                                          |
|       | `--no-status-bar`        | Don't render status bar                                    |
| `-c`  | `--case <CASE>`          | Case sensitivity of the search: `smart`, `match`, `ignore` |
| `-s`  | `--case match`           | Alias for `--case match`                                   |
| `-i`  | `--case ignore`          | Alias for `--case ignore`                                  |
| `-S`  | `--case smart`           | Alias for `--case smart`                                   |
| `-e`  | `--regex`                | Set initial search mode to regex                           |
| `-l`  | `--literal`              | Set initial search mode to literal                         |
|       | `--config`               | Path to config file                                        |
|       | `--no-config`            | Don't read from config file                                |
|       | `--theme`                | Set a builtin theme: `dark`, `light`                       |
|       | `--completions`          | Generate shell completions                                 |
|       | `--manpage`              | Generate `man` page                                        |
| `-h`  | `--help`                 | Print help                                                 |

### Keybinds

#### Normal Mode Keybinds

| Key                         | Action
|-----------------------------|---------------------------------------------|
| `j` / `Down` / `Enter`      | line down                                   |
| `k` / `Up`                  | line up                                     |
| `Space` / `PgDn` / `Ctrl-f` | page down                                   |
| `PgUp` / `Ctrl-b`           | page up                                     |
| `Ctrl-d` / `Ctrl-u`         | half page down / up                         |
| `g` / `Home`                | go to top                                   |
| `Shift-g` / `End`           | go to bottom                                |
| `Left` / `Right`            | scroll horizontally (no wrap mode)          |
| `0`                         | reset horizontal scroll                     |
| `Shift-f`                   | toggle follow mode                          |
| `Alt-f`                     | toggle follow resume / pause                |
| `/`                         | start searching                             |
| `Alt-r`                     | toggle between regex and literal modes      |
| `Alt-c`                     | cycle between smart -> match -> ignore case |
| `Alt-s`                     | toggle status bar                           |
| `h` / `?`                   | help screen                                 |
| `q` / `Esc` / `Ctrl-c`      | quit                                        |

 #### Search Mode Keybinds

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
- Nested tables like (`[sorryto.keepyouwaiting]`).
- Table arrays like `[[allaccordingtoplant]]`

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

## Architecture

- **`buffer`**: Data sources: lazily chunked buffer for files (<64KiB read entirely), streaming background reader for `stdin`. Manages lazy newline index vectors.
- **`text`**: Applies tab expansion, Unicode display widths, lazy row iteration, wrapping and styling to create a `ParsedLine`.
  - `text::reader`: Zero-copy cursor over `&str`.
  - `text::ansi`: ECMA-48 SGR parameter parser emitting color and attribute changes.
  - `text::wrap`: Line wrapping implementation.
- **`scroll`**: Decoupled scroll state (`Anchor { line, row }`). Handles multi-row visual scrolling and boundary clamping.
- **`ui`**: Terminal alternate screen setup, viewport/layout math, theme colors and the status bar template.
- **`config`**: CLI parsing, pager options, action keymap, `$LESS` compatibility, config file parsing.
- **`pager`**: Main terminal UI event loop driven by `crossterm`.

## License

This project is licensed under the [MIT License](LICENSE).
