# page

A simple, modern terminal pager written in Rust.

## Features

- Full ANSI SGR styling. Supporting bold, dim, italic, underline, reverse, 16 standard colors, 256-color palette, and 24-bit RGB truecolor. Styling is tracked across wrapped screen rows.
- Full Unicode support with proper column width calculation, including CJK characters and emoji. Supports soft (breaking on whitespace boundaries) and hard wrapping, as well as configurable tab stops.
- "No-wrap" mode to disable wrapping with support for horizontal scrolling.
- Line numbers in the gutter and a help screen to show keymap.
- Regex and Substring (default) searching with Smart (default), Sensitive and Insensitive case, and search highlighting.

## Installation

### Pre-built

Grab a binary from [Releases](https://github.com/spaceavenue/page/releases) and put it somewhere in your `$PATH`.

### From source

> [!NOTE]
> Requires [Rust](https://www.rust-lang.org/tools/install) (v1.100.x or up).

Install directly into `$CARGO_BIN/bin` (`~/.cargo/bin` by default).

From `crates.io`:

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

### Testing

```bash
cargo test
```

## Usage

```bash
# View a file
page path/to/large_file.log

# Stream from standard input
dmesg -w | page

# Explicit stdin indicator
cat access.log | page -

# Follow growing streaming input (like tail -f)
journalctl -f | page -f

# Wrap strictly at terminal width (hard wrap)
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

| Short | Long                 | Description                                                        | Default |
|-------|----------------------|--------------------------------------------------------------------|---------|
| `-f`  | `--follow`           | Follow mode (scroll as new input arrives on stdin)                 | `false` |
| `-w`  | `--wrap <MODE>`      | Line wrap strategy: `soft` (word boundary), `hard`, or `off`       | `soft`  |
| `-W`  | `--no-wrap`          | Alias for `--wrap off`                                             | `false` |
|       | `--no-ansi`          | Disable ANSI/SGR escape codes parsing                              | `false` |
| `-N`  | `--line-numbers`     | Show line numbers in gutter                                        | `false` |
|       | `--no-line-numbers`  | Don't show line numbers in gutter                                  | `true`  |
| `-F`  | `--print-if-fits`    | Print directly to terminal if input fits                           | `false` |
|       | `--no-print-if-fits` | Don't print directly to terminal if input fits                     | `true`  |
| `-t`  | `--tab-width <N>`    | Number of columns between tab stops (1–256)                        | `8`     |
| `-c`  | `--case <CASE>`      | Case sensitivity of the search: `smart`, `match`, `ignore`         | `smart` |
| `-s`  | `--case match`       | Alias for `--case match`                                           | -       |
| `-i`  | `--case ignore`      | Alias for `--case ignore`                                          | -       |
| `-S`  | `--case smart`       | Alias for `--case smart`                                           | -       |
| `-e`  | `--regex`            | Set initial search mode to regex                                   | `false` |
| `-l`  | `--literal`          | Set initial search mode to literal                                 | `true`  |
|       | `--completions`      | Generate shell completions                                         | -       |
|       | `--manpage`          | Generate `man` page                                                | -       |
|       | `--config`           | Path to config file                                                | -       |
|       | `--theme`            | Set a builtin theme                                                | `dark`  |
|       | `--no-config`        | Don't read from config file                                        | -       |
|       | `--status-bar`       | Render status bar                                                  | -       |
|       | `--no-status-bar`    | Don't render status bar                                            | -       |
| `-h`  | `--help`             | Print help                                                         | -       |

### Keybinds

| Key                             | Action                        |
|---------------------------------|-------------------------------|
| `j` / `Down` / `Enter`          | Scroll down one row           |
| `k` / `Up`                      | Scroll up one row             |
| `Ctrl-D`                        | Scroll down half a page       |
| `Ctrl-U`                        | Scroll up half a page         |
| `Space` / `PageDown` / `Ctrl-F` | Scroll down one page          |
| `PageUp` / `Ctrl-B`             | Scroll up one page            |
| `g` / `Home`                    | Jump to beginning of document |
| `G` / `End`                     | Jump to end of document       |
| `Left` / `Right`                | Scroll left/right (no-wrap)   |
| `0`                             | Reset horizontal scroll       |
| `/`                             | Start search                  |
| `h` / `?`                       | Show the keymap               |
| `q` / `Esc` / `Ctrl-C`          | Exit the pager                |

### Config File

You can configure `page` via a config file.

By default, it will read from `$XDG_CONFIG_HOME/page/config.toml`, or `$HOME/.config/page/config.toml` if `XDG_CONFIG_HOME` is unset.

To specify your own config file path, use `--config`, or disable reading config with `--no-config`.
Note that if an explicitly provided path doesnt exist, it will return an error.

The format is a subset of TOML. The following is not allowed, and will result in an error:
- Keys with special chars other than `-` and `_`. This includes whitespace, so `"some key"` doesnt work.
- Multi-line strings/literals.
- Floating point values.
- Strings with escaped values other than: `\\, \", \n, \r, \t`.
- Inline tables (likes `these = { some = "hey guys", final = "jarona" }`).
- Table arrays like `[[allaccordingtoplant]]`

Accepted keys (with their default values) are:
```
# soft, hard, off
wrap = "soft"
# true/false
line-numbers = false
# true/false
ansi = true
# integer, 1 to 256
tab-width = 8
# true/false
print-if-fits = false
# true/false
status-bar = true
# string of tokens
status-template = "{filename} {lines}{plus} lines {percent}% {state} {notice}"
# search options
[search]
# match/ignore/smart
case = "smart"
# literal/regex
mode = "literal"
```

The order of precedence for options is: defaults -> config file -> `$LESS` -> CLI options.

### `$LESS` Compatibility

Many programs (like `git` and `journalctl`) commonly configure `less` through the `$LESS` environment variable, so `page` parses it to offer basic `less` compatibility as well. This allows using `PAGER=page` to *some* extent.

This does mean there's a disconnect between the CLI options (as in `LESS=S page` != `page -S`). This is a deliberate compromise for compatibility sake, don't rely on it.

Only supported CLI actions are handled, rest are ignored silently. More may be available in the future. Below is a table of the options and effects.

| In `$LESS` | Long form              | Effect in `page`                                   |
|------------|------------------------|----------------------------------------------------|
| `F`        | `--quit-if-one-screen` | Print and exit if the input fits                   |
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

## Architecture

- **`buffer`**: Owns data sources (memory-mapped files >= 64 KiB, heap buffer for small files, streaming background reader for `stdin`). Manages lazy newline index vectors.
- **`text`**: Applies tab expansion, Unicode display widths, lazy row iteration, wrapping and styling to create a `ParsedLine`.
  - `text::reader`: Zero-copy cursor over `&str`.
  - `text::ansi`: ECMA-48 SGR parameter parser emitting color and attribute changes.
  - `text::wrap`: Line wrapping implementation.
- **`scroll`**: Decoupled scroll state (`Anchor { line, row }`). Handles multi-row visual scrolling and boundary clamping.
- **`ui`**: Terminal alternate screen setup, viewport/layout math, theme colors and the status bar template.
- **`config`**: CLI parsing, pager options, action keymap, `$LESS` compatibility.
- **`pager`**: Main terminal UI event loop driven by `crossterm`.

## License

This project is licensed under the [MIT License](LICENSE).
