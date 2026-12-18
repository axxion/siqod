# Text statistics

Write `PROGRAM TEXTFILE` that reads a UTF-8 text file and prints statistics about it.

Definitions (ASCII only; every other character, including accented letters, is a separator):

- A **word** is a maximal run of `A-Z a-z 0-9`, compared and printed in lower case.
- A **sentence** ends at the first `.`, `!` or `?` that comes after at least one word since the previous sentence end (or since the start). Further terminators in a row end nothing. If words remain after the last end, they form one more sentence. (`3.14` is the words `3` and `14`, and the dot ends a sentence after `3`.)
- Letter counts count `a-z` (case-folded) inside words.

Output, exactly these lines:

```
words: <number of words>
unique: <number of distinct words>
sentences: <number of sentences>
average word length: <A.BB>
longest: <w1>, <w2>, <w3>
TOP WORDS
<up to 5 lines "<word> <count>": count descending, ties by word ascending>
LETTERS
<26 lines, a to z>
```

- `average word length` is the total length of all words divided by the number of words, with two decimals, rounded half up; compute it with integers: `(total*200 + n) // (2*n)` hundredths. `0.00` without words.
- `longest` lists up to three distinct words, longest first, ties by word ascending, separated by `, `; `-` when there are no words.
- A letter line is `<letter> <bar> <count>`: `bar` is `#` repeated `max(1, count*20 // most)` times where `most` is the largest letter count (empty when the count is 0), padded with spaces on the right to 20 columns; one space follows, then the count. Without any letter `most` is taken as 1.

Only the standard library may be used. The tests pass an absolute path and compare standard output.
