# Data Attribution

This project no longer ships a built-in Torah or translation dataset. Texts are installed explicitly from Sefaria and normalized into the user's local data directory.

## Sefaria

`davar-cli setup` uses Sefaria APIs and public Sefaria text data to install:

- Hebrew source text: `Tanach with Ta'amei Hamikra`.
- Translation text: the Sefaria version selected by the user during setup.

Source metadata:

- Website: https://www.sefaria.org
- API documentation: https://developers.sefaria.org/docs
- Versions API: `https://www.sefaria.org/api/texts/versions/{index}`
- Text API: `https://www.sefaria.org/api/texts/{tref}`
- Export bucket: https://storage.googleapis.com/sefaria-export

Sefaria exposes version-specific metadata, including version title, source, language, and license. `davar-cli` stores those fields in the normalized local JSON files.

## Hebrew Text

The default Hebrew version is:

- Version: `Tanach with Ta'amei Hamikra`
- Source: http://www.tanach.us/Tanach.xml
- License: Public Domain

During normalization, `davar-cli` preserves Hebrew letters, niqqud, and cantillation data for the supported display modes while removing HTML, directional controls, and source-formatting artifacts.

## Translations

Translations are not bundled and are not restricted to one hard-coded version. Any translation returned by Sefaria for the selected scope may be chosen by the user.

The app displays the license returned by Sefaria before installation and preserves that metadata locally. Partial translations are allowed, but missing segments are left empty instead of being filled silently from another version.
