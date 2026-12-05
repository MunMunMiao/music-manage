# Message catalogs

Application copy lives in `messages/parts/<area>.<locale>.json`. Each plugin keeps
its copy in `crates/plugins/<id>/messages/<area>.<locale>.json`.
`crates/rv-i18n/build.rs` validates and merges the parts at compile time into
Cargo's `$OUT_DIR/messages/<locale>.json`, then `rv-i18n` embeds those catalogs.
There is no Node, Paraglide, or script generation step. `messages/*.json` stays
gitignored; do not add merged catalogs to the tree.

## Locales and areas

Ten locales, in catalog order:

`en-US`, `zh-Hans`, `zh-Hant-HK`, `zh-Hant-TW`, `ja`, `ko`, `ar`, `es`, `fr`, `ru`

Four application areas, in merge order:

`shell`, `player`, `library`, `settings`

Each area has one file per locale, for example `messages/parts/library.en-US.json`.
Plugin areas are discovered from file names and follow the application areas in
alphabetical order. Each area belongs to exactly one message directory.
The chat plugin owns the `agent`, `providers`, `skills`, and `mcp` areas.
The properties plugin owns `inspector` and `properties`, the cover-viewer plugin
owns `coverViewer`, and the transcode plugin owns `transcode`.
Arabic (`ar`) is a right-to-left locale.

## Adding or editing a key

1. Edit that area's part file in all ten locales. A new key must appear in every
   locale, and an existing key must keep the same name in every locale.
2. Values are flat strings. Placeholders such as `{count}` are literal text;
   the UI substitutes them later.
3. Keep the area prefix: `library.title` belongs in `library.<locale>.json`,
   `shell.appName` in `shell.<locale>.json`.
4. Verify with `cargo test -p rv-i18n`. The build script watches `messages/parts/`
   and the discovered plugin message directories. Registering a new plugin in
   the workspace `Cargo.toml` triggers discovery again.

`build.rs` lists the locales inline. Adding or removing a locale means updating
that `LOCALES` constant and the `include_str!` catalogs in `crates/rv-i18n`,
which is outside a normal copy change.

## Validation

The compile-time merge refuses to emit catalogs when any of these fail:

- A part file is not a JSON object, or a value other than `$schema` is not a string.
- A file name uses an unknown application area or locale.
- A plugin area is already defined in another plugin or in the application.
- A key does not start with its area and a dot.
- The same key is defined twice in one locale.
- A locale file for an application or plugin area is missing.
- The key set differs between locales.
- An interpolation placeholder name is missing or added in a translation.

Output is deterministic: fixed area order, keys sorted within each area,
`$schema` first (`https://inlang.com/schema/inlang-message-format`), two-space
JSON, and a trailing newline.

If `messages/parts/` is absent, the build reparses `messages/<locale>.json`,
validates catalog keys and placeholders across locales, and renders the same
deterministic output. Normal repository builds use the parts directory.

## Verify

```bash
cargo test -p rv-i18n
```
