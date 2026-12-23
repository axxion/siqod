# static_site

A static site generator in two small modules. It turns the Markdown files of `pages/` into HTML pages in `out/` with the template `layout.html` (`@title`, `@body`), writes an index, and rewrites only pages whose content changed.

    siq test
    siq run          # "Updated 2 pages"; run it again: "Updated 0 pages"

The Markdown it reads is small: `#` and `##` headings, `-` lists and one-line paragraphs; everything else is text, and all text is escaped. The first `# ` line of a page is its title. Page names are letters, digits, `-` and `_`, and `index` is taken. A page that you delete leaves its old HTML file in `out/`.
