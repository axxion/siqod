# Task 08: Layered Config Merger

Read one or more configuration layers from standard input, separated by lines equal to `---`.

Within each layer:
- Trim leading and trailing spaces/tabs from each line.
- Ignore empty lines and lines starting with `#`.
- A line of the form `[section]` sets the active section for subsequent keys in that layer (each new layer resets the active section to `default`).
- A line of the form `key=value` (split at the first `=`, with `key` and `value` trimmed of surrounding spaces/tabs):
  - If `value` is non-empty, set `(section, key)` to `value` (overriding any previous value).
  - If `value` is empty, delete `(section, key)` from the merged configuration if present.

After processing all layers, output all non-empty sections in ascending ASCII order of section name. For each section print:
- `[section]`
- followed by `key=value` lines in ascending ASCII order of `key`.

If no keys remain, print `EMPTY`.

Each layer, the first one too, starts in section `default`. A separator line is exactly `---`, without surrounding spaces. Keys and section names are not empty, and there are no spaces just inside the brackets.
