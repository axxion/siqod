# Markdown to HTML

Write a program that converts a small subset of Markdown to HTML.

Run: `PROGRAM FILE` (one argument, the path of a UTF-8 text file). Standard library only; write the converter yourself, no Markdown library.

Structure: three modules, each in its own file by the language's convention: `blocks` (lines into blocks), `inline` (the inline markup and escaping of one text) and `main` (reads the file, prints).

Lines end in `\n` (a final empty piece after the last `\n` is not a line). Trailing whitespace of every line is ignored. A blank line separates blocks and is otherwise ignored. Blocks, tried in this order on the first line of each block:

1. A line starting with three backticks opens a code block that runs to the next line starting with three backticks, or to the end of the input. The rest of the opening line is ignored. Output `<pre><code>` then every body line with `&`, `<`, `>` escaped (`&amp;` `&lt;` `&gt;`) and a `\n` after it (nothing else is interpreted, blank lines included), then `</code></pre>`.
2. A line of three or more `-` and nothing else: `<hr>`.
3. A heading: 1 to 6 `#`, one space, then the text (trimmed): `<hN>text</hN>`. Seven `#`, no space after the `#`, or nothing after it is not a heading.
4. A list item: `- ` or `* ` (unordered), or digits and `. ` (ordered), then the text (trimmed). Consecutive item lines of the same kind make one list: `<ul>` or `<ol>`, then `<li>text</li>` per item, each on its own line, then `</ul>` or `</ol>`. A blank line or an item of the other kind ends the list.
5. Anything else starts a paragraph: this line and the following lines up to a blank line or a line that would start block 1 to 4. Each line is trimmed, the lines are joined with `\n`: `<p>text</p>`.

Every block is printed on its own line (a list or code block spans several). The text of headings, items and paragraphs goes through the inline rules, scanning left to right, the first rule that matches at a position wins and the matched text is not scanned again except as stated:

- `` `code` ``: a backtick and the next backtick with at least one character between them: `<code>` and the escaped text, nothing inside interpreted.
- `**strong**`: `**` and the next `**` with at least one character between: `<strong>` and the inside rendered by these rules.
- `*em*`: `*` and the next `*` with at least one character between: `<em>`, the inside rendered by these rules.
- `[text](url)`: `[`, the next `]`, directly followed by `(`, and the next `)` after that: `<a href="url">` with the url escaped as above, the text rendered by these rules, `</a>`.
- Otherwise the character is copied, with `&`, `<`, `>` escaped. A marker with no match stays literal, for example `2 * 3`, `a ** b`, a single backtick, or four stars; and `**a*` gives `*<em>a</em>` (the first `*` finds no partner as `**` and no non-empty one as `*`).

If the file cannot be read, print `cannot read PATH` and nothing else. Exit status is not checked.
