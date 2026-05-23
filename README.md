<p align="left">
  <img src="docs/davar-logo.svg" alt="Davar" width="640">
</p>

`Davar` (`דבר`, word) is a terminal reader for the Hebrew Tanakh with configurable Sefaria translations. The binary is `davar-cli`.

The app downloads Hebrew text and selected translations from documented Sefaria APIs, stores them locally, and then works offline for single-verse output or interactive reading in Ratatui.

## Screenshots

Screenshots are rendered with GNU FreeMono, the terminal font used for the captured images.

| Command | Screen |
| --- | --- |
| `davar-cli show --mode random` | ![Random verse output](docs/screenshots/show-random.png) |
| Interactive reader | ![Interactive reader](docs/screenshots/reader.png) |
| Reader translation popup | ![Reader translation popup](docs/screenshots/translation-switch.png) |
| Interactive search | ![Interactive search for Joshua 1:9](docs/screenshots/search.png) |
| Translation selection | ![Translation selection](docs/screenshots/translation-selection.png) |
| Download progress | ![Download progress](docs/screenshots/download-progress.png) |
| `davar-cli config show` | ![Configuration output](docs/screenshots/config-show.png) |

## Features

- Read Torah or the full Tanakh in the terminal.
- Display Hebrew with consonants, vowels, or cantillation marks.
- Choose one or more translations from the Sefaria catalogue.
- Switch, add, or remove installed translations from the reader with the `t` popup.
- Resume the interactive reader from the last active verse.
- See each installed translation scope, for example `[english; 6/39 books; partial]`.
- Search interactively with `rg` when available.
- Use `random`, `sequential`, or `weekly` display modes for single-verse output.
- Configure a different installed translation for each non-interactive display mode.
- Store texts locally for offline reading.
- Track download progress for translations.

## Installation

Requirements:

- Rust stable.
- A terminal with Unicode support.
- Internet access for the initial setup and for adding translations.
- [`rg`](https://github.com/BurntSushi/ripgrep) is optional, but it makes interactive search faster.

Clone the project, enter the source tree, and install the final executable globally:

```bash
git clone https://github.com/victorfds/davar-cli.git davar-cli
cd davar-cli
cargo install --path . --locked
```

Run the installed binary from anywhere:

```bash
davar-cli --version
```

## Initial Setup

Run Davar without arguments on first launch. The guided setup lets you choose the scope and translations, then persists those choices for later sessions.

```bash
davar-cli
```

Scopes:

- `torah`: Genesis, Exodus, Leviticus, Numbers, and Deuteronomy.
- `tanakh`: Torah, Prophets, and Writings.

Install one or more translations by exact title:

```bash
davar-cli setup \
  --scope torah \
  --translation "The Holy Scriptures: A New Translation (JPS 1917)"

davar-cli setup \
  --scope torah \
  --translation "The Holy Scriptures: A New Translation (JPS 1917)" \
  --translation "King James Version"
```

List translations returned by Sefaria:

```bash
davar-cli setup --scope torah --list
```

The interactive selector uses `Space` to mark translations, `/` to filter, arrows or `j/k` to move, `Tab` to switch between Torah and Tanakh when that option is available, and `Enter` to install.

The selector shows language, coverage, completeness, licence, and source. It does not show estimated download size because Sefaria does not expose that value reliably during catalogue browsing. During the real download, Davar shows downloaded bytes, total bytes, and ETA when the HTTP response provides a content length.

## Terminal Opening

Davar is built to keep the word visible. Add a random verse command to your shell startup file to show a verse every time a new terminal opens:

```bash
if command -v davar-cli >/dev/null 2>&1; then
  davar-cli show --mode random
fi
```

For Zsh this usually goes in `~/.zshrc`; for Bash this usually goes in `~/.bashrc`.

## Commands

```bash
davar-cli
davar-cli read Genesis 1:1
davar-cli show Genesis 1:1
davar-cli show --mode random
davar-cli show --mode sequential
davar-cli show --mode weekly
davar-cli --help
davar-cli show --help
davar-cli config show
davar-cli config translations
davar-cli config set-translation --mode random --translation "the-holy-scriptures-a-new-translation-jps-1917"
davar-cli config clear-translation --mode random
davar-cli config choose-translations
```

Without arguments, `davar-cli` opens the setup wizard when texts are missing. After setup, it opens the interactive reader.

Global options:

```bash
davar-cli --style simple show Genesis 1:1
davar-cli --style boxed show --mode random
davar-cli --style minimal --no-color config show
davar-cli --style colorful show --mode weekly
```

Supported style values:

- `simple`
- `boxed`
- `minimal`
- `colorful`

## Interactive Reader

Main shortcuts:

- `j` or Down: move to the next verse.
- `k` or Up: move to the previous verse.
- `Ctrl-d`: move down by half a page.
- `Ctrl-u`: move up by half a page.
- `Ctrl-f`: search.
- `t`: choose, install, or remove translations.
- `v`: adjust text, Hebrew marks, and layout.
- `q`: quit.

When the reader closes, Davar stores the active verse and restores it the next time you open `davar-cli` without a reference.

Translation popup shortcuts:

- `Enter`: activate the focused translation.
- `a`: add another Sefaria translation.
- `d` or `Delete`: remove the focused translation with a two-step confirmation.
- `Esc`: close the popup.

Each installed translation includes its coverage next to the title. A complete Tanakh translation appears as `[english; 39/39 books; complete]`; a partial translation appears as `[english; 6/39 books; partial]`.

## Display Modes

`random` chooses a random verse from the installed scope.

`sequential` stores progress in:

```text
~/.config/davar-cli/texts/state.json
```

Each sequential display advances by one verse.

`weekly` fetches the weekly reading from Sefaria's calendar API. It uses the diaspora calendar by default and advances within the weekly range. If the API is unavailable, Davar tries to reuse the last cached weekly reference.

Each non-interactive mode can use its own installed translation. List the installed translation slugs with:

```bash
davar-cli config translations
```

Then assign the slug to a mode:

```bash
davar-cli config set-translation --mode random --translation "the-holy-scriptures-a-new-translation-jps-1917"
davar-cli config set-translation --mode sequential --translation "king-james-version"
davar-cli config set-translation --mode weekly --translation "sefaria-community-translation"
```

You can also configure the three modes with an interactive prompt:

```bash
davar-cli config choose-translations
```

Explicit references such as `davar-cli show Genesis 1:1` keep using the active reader translation.

## Reading Options

`content_mode` controls which text appears:

- `source`
- `translation`
- `source-with-translation`

`hebrew_marks` controls marks in the Hebrew text:

- `consonants`
- `vowels`
- `cantillation`

`reader_layout` controls layout:

- `stacked`: Hebrew above the translation.
- `compact-columns`: compact columns when the terminal is wide enough.
- `separated-columns`: wider separated columns when space allows.

Column layouts fall back to `stacked` in narrow terminals.

## Local Data

Texts live in:

```text
~/.config/davar-cli/texts/
```

Configuration lives in:

```text
~/.config/davar-cli/config.toml
```

Davar stores the selected scope, downloaded texts, installed translations, and reading progress locally.

## Configuration

Example:

```toml
scope = "torah"
installed_translations = [
    { slug = "the-holy-scriptures-a-new-translation-jps-1917", language = "en", actual_language = "en", language_label = "english", version_title = "The Holy Scriptures: A New Translation (JPS 1917)", license = "Public Domain", version_source = "https://www.sefaria.org", scope = "torah", covered_books = 5, total_books = 5 },
]
active_translation = "the-holy-scriptures-a-new-translation-jps-1917"
display_mode = "random"
weekly_calendar = "diaspora"
style = "boxed"
content_mode = "source-with-translation"
hebrew_marks = "vowels"
reader_layout = "stacked"
show_reference = true
auto_align_by_direction = true

[mode_translations]
random = "the-holy-scriptures-a-new-translation-jps-1917"
sequential = "the-holy-scriptures-a-new-translation-jps-1917"
weekly = "the-holy-scriptures-a-new-translation-jps-1917"
```

Older configuration files stay compatible. New coverage fields default to zero and are hydrated from installed translation files when possible.

## Development

Run the local checks before opening a pull request:

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

Useful manual flows:

```bash
davar-cli setup --scope torah
davar-cli show --mode random
davar-cli show --mode sequential
davar-cli show --mode weekly
davar-cli config show
```

The GitHub Actions workflow in `.github/workflows/ci.yml` runs formatting, Clippy, and tests on pushes and pull requests.

## Data Source

Texts and metadata come from Sefaria. Davar preserves licences and source URLs in normalised files when the API returns them.

See [data/ATTRIBUTION.md](data/ATTRIBUTION.md).
