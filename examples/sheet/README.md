# sheet

A spreadsheet engine on the command line: integer formulas over cells and ranges, cycle detection, memoized evaluation, undo and redo.

`siq build -o sheet.exe`, then `sheet.exe < demo.txt`, or `siq run < demo.txt` (in PowerShell: `Get-Content demo.txt | siq run`). One run is one sheet; commands are read line by line, and a line that fails prints `! reason`.

Cells are `A1` to `Z9999`, a rectangle holds at most 4096 of them, and an empty cell is 0. A formula starts with `=` and is written in postfix order: `SET C1 = A1 2 * SUM:B1:B4 +`. References are absolute. A formula error (`#CYCLE`, `#DIV0`, ...) appears where the cell is read; `FREEZE` replaces formulas by their results. The last 64 changes can be undone.

Values are integers in ±10⁹. `/` and `AVG` truncate toward zero, `MEDIAN` takes the lower of two middle values, `COUNT` counts every cell of the range, and `IF` evaluates both branches. Operators: `+ - * / % ABS NEG MIN MAX = < > IF`.

```
SET name formula...   GET name              RAW name              DROP name
FILL first last formula...                  CLEAR first last      COPY source target
FREEZE first last     SERIES first last start step                UNDO
REDO                  PRINT first last      CSV first last        EVAL formula...
SIZE                  LIST                  FIND term...
SUM first last        AVG first last        MIN first last        MAX first last
SPAN first last       COUNT first last      NONZERO first last    MEDIAN first last
```
