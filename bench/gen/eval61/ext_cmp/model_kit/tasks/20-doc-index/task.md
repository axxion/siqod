# Task 20: Stateful Inverted Document Index (Multi-Module)

Structure your solution into three modules in separate files according to the language's convention:
- `tokenizer`: normalizes text into unique lowercase ASCII alphanumeric words.
- `index`: maintains document-to-terms and term-to-documents inverted mappings.
- `main`: parses commands from standard input, calls `tokenizer` and `index`, and prints results.

Tokenization rule: split text on any character that is NOT an ASCII letter (`a-z`, `A-Z`) or digit (`0-9`); convert letters to lowercase; ignore empty tokens.

Commands (one per non-empty line):
- `ADD <doc_id> <text...>`: tokenize `<text...>` and store `<doc_id>` (if `<doc_id>` already exists, replace its previous terms). Prints nothing.
- `REMOVE <doc_id>`: remove `<doc_id>` from the index if present. Prints nothing.
- `QUERY_AND <w1> <w2...>`: normalize each query word (lowercase); print all `doc_id`s containing ALL query words, sorted in ascending ASCII order and separated by single spaces, or `NONE`.
- `QUERY_OR <w1> <w2...>`: normalize each query word (lowercase); print all `doc_id`s containing AT LEAST ONE query word, sorted in ascending ASCII order and separated by single spaces, or `NONE`.
- `DF <word>`: print the number of indexed documents containing normalized `<word>`.

In `ADD`, single spaces separate the command, `<doc_id>` and the text; `<text...>` is the rest of the line and may contain no words. The words given to `QUERY_AND`, `QUERY_OR` and `DF` contain only ASCII letters and digits, in any case.
