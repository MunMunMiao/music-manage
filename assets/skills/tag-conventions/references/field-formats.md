# Field formats

Accepted forms for uppercase TagLib property keys passed in `update_tags` `edits[].fields`.

| Key | Arity | Accepted form | Example `values` | Avoid |
|---|---|---|---|---|
| `TITLE` | 1 | Release title; optional `(feat. Name)` only when requested. | `["夜曲"]` | `["夜曲 (Feat. ...)"]` as substitute for `ARTIST` |
| `ARTIST` | 1+ | One element per performing artist in billing order. | `["周杰伦", "费玉清"]` | `["周杰伦; 费玉清"]`, `["周杰伦 & 费玉清"]` |
| `ALBUMARTIST` | 1 | Single filing artist across the whole album (`Various Artists` for compilations). | `["周杰伦"]` | Multi-element arrays or per-track mismatch |
| `ALBUM` | 1 | Release album title, identical on all tracks of the release. | `["范特西"]` | Unreleased edition suffixes |
| `TRACKNUMBER` | 1 | `"n"` or `"n/m"` (`m` = tracks on that disc), no zero-padding. | `["3"]`, `["3/12"]` | `["03"]`, `["Track 3"]` |
| `DISCNUMBER` | 1 | `"n"` or `"n/m"` (`m` = discs in release); optional on 1-disc albums. | `["1/2"]` | `["01"]`, `["CD1"]` |
| `DATE` | 1 | `"YYYY"` or zero-padded `"YYYY-MM-DD"`. | `["2001-09-14"]` | `["2001年"]`, `["2001-9-14"]` |
| `GENRE` | 1+ | Separate elements per genre from library/user vocabulary. | `["Mandopop", "Pop"]` | `["Pop; Rock"]`, invented genres |
| `COMPOSER` | 1+ | One element per composer. | `["周杰伦"]` | `["周杰伦/方文山"]` |
| `COMMENT` | 1 | User-provided note only; never synthesized. | `["Remaster"]` | AI-generated notes |
| `LYRICS` | 1 | Verbatim lyrics text only; never generated. | `["..."]` | AI-generated lyrics |

## Field actions in `update_tags`

- `{ "kind": "set", "values": [...] }` — replaces the key's entire list; include all values to retain in order.
- `{ "kind": "clear" }` — removes the key completely (use instead of `{ "kind": "set", "values": [""] }`).
- `{ "kind": "keep" }` — leaves the key unchanged.
