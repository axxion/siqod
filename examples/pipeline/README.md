# pipeline

Reads a CSV, validates it against a TOML schema, transforms the rows in parallel with `par_map`, and writes a JSON report (valid rows plus bad rows with their CSV line).
Schema: `[[columns]]` entries with `name`, `type` (`int`, `float`, `str`, `bool`) and `required`; an empty optional field becomes JSON `null`, and a bad row is skipped and reported.
Run it with `siq run -- data.csv schema.toml out.json` (sample `data.csv` and `schema.toml` are included).
Tests cover typed output, bad rows and their line numbers, missing header columns, quoted fields, wrong field counts, parallel vs serial equality, a property, and seeded rows.
