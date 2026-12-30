# Catalog test fixtures

Small, curated samples of the v19 catalog schemas. These are test inputs, not a
complete resource-pack snapshot. Retain only records and fields exercised by the
offline Rust tests and Python bond-level OCR tests.

- `servants.json`: 47 servants covering selectable types, NPC exclusion, variant
  names, JP/CN aliases, overlapping names, OCR screenshot subjects and Chaldea
  import cases. The three Moon Cancer BB entries share a displayed NP name.
  Both Osakabehime entries have the same name across different classes.
  Trait and other unused data are omitted.
- `servants_variants*.json`: matching portrait/NP variants. The TW subset
  covers support identity checks. Only Mash's JP skill forms are retained
  for the static-versus-runtime skill regression.
- `craft_essences.json`: 19 entries covering categories, localization, bond
  ownership, permanent rewards and server-specific event bonuses.
- `events.json`: schedules for the five events referenced by those entries.
- `event_items.json`: an empty catalog. Item-name and icon scenarios create their
  own small catalogs in the individual tests.
- `servant-search/{legacy,with-ruby}.json` contain just the fields needed by
  the search index. The former omits Japanese readings. The latter covers a
  kana reading, whitespace and invalid values. Neither needs individual detail
  files. These focused inputs also exercise optional legacy English and other names.

Add a focused example when a test needs a new case. Do not refresh these files by
copying the full production catalogs or assert production catalog sizes. Rust reads
these fixtures only under `cfg(test)`; Python tests receive the explicit fixture
path. Production requires `app_data_dir()/assets/catalogs/`.
