# Text pipeline

Write a program that processes a text file through a pipeline of concurrent stages connected by channels or queues: a reader, a parser and a counter running at the same time, each handing its output to the next.

Start: `PROGRAM FILE` (`FILE` is an absolute path). Standard library only.

Stages:
1. Reader: reads the file and sends each line with its 1-based line number; lines that are empty or only whitespace are dropped (but still count in the numbering).
2. Parser: a valid line is `USER:TEXT`: `USER` is one or more of `[A-Za-z0-9_]`, then the first `:`; `TEXT` is the rest. The words of `TEXT` are its maximal runs of ASCII letters and digits, lowercased (so `It's` gives `it`, `s`). Any other line is bad.
3. Counter: collects per-user line and word counts and global word counts; bad lines are noted by number.

Output on standard output once the input is exhausted (the pipeline always finishes, even when every line is bad):

```
error: line N          one per bad line, ascending
USER lines=L words=W   one per user that has valid lines, users sorted ascending
total lines=T words=W errors=E
top: w1=c1 w2=c2 w3=c3
```

`total lines` counts all non-blank lines (valid and bad); `words` is the number of words in valid lines. `top` shows the three most frequent words over all valid lines, by count descending and then alphabetically; fewer if there are fewer distinct words; with none it is `top:`.

Files: one program (entry point `main`).
