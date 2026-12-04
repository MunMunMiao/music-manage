# Text fidelity

Rules governing what text normalization is safe versus what requires explicit user instruction.

## Always allowed

- Trim leading and trailing whitespace on tag values.
- Collapse runs of internal ASCII spaces to a single space.
- Normalize Unicode canonically (NFC) without altering visible glyphs.

## Only on explicit user request

- Full-width <-> half-width ASCII conversion.
- Simplified <-> Traditional Chinese conversion (`周杰伦` <-> `周杰倫`).
- Romanization or script conversion (kana/kanji <-> romaji, Cyrillic <-> Latin).
- Changing capitalization/letter case of titles, albums, or artist names.
- Moving `(feat. ...)` credits between `TITLE` and `ARTIST` or translating titles/genres.

## Never allowed

- Guessing missing metadata, dates, track positions, or artist spellings.
- Merging distinct artists or splitting punctuation (`&`, `,`, `/`) inside single artist names without confirmation.
- Rewriting title punctuation (`?`, `!`, `...`, `？`) or injecting source URLs/notes into tags.

## Verification

- Always show `before -> after` values and obtain user confirmation before calling `update_tags`.
- Inspect `unsavedWarnings` in the `update_tags` result and report any fields a container format could not store.
