| task | category | Siqod tokens | Python tokens | ratio | Siqod lines | Python lines | validation |
|---|---|---|---|---|---|---|---|
| a01-ledger | multifile | 807 | 709 | 1.14 | 150 | 86 | ok |
| a02-depgraph | multifile | 1004 | 851 | 1.18 | 160 | 108 | ok |
| a03-bigint | multifile | 1545 | 1398 | 1.11 | 245 | 171 | ok |
| a04-markdown | multifile | 1192 | 1018 | 1.17 | 192 | 110 | ok |
| a05-tinydb | multifile | 2807 | 2046 | 1.37 | 465 | 267 | ok |
| b01-http-kv | server | 583 | 547 | 1.07 | 85 | 53 | ok |
| b02-redis-lite | server | 1047 | 799 | 1.31 | 191 | 93 | ok |
| b03-http-aggregator | server | 546 | 438 | 1.25 | 79 | 53 | ok |
| b04-tcp-client | server | 444 | 356 | 1.25 | 79 | 41 | ok |
| b05-url-shortener | server | 894 | 763 | 1.17 | 119 | 81 | ok |
| c01-expr-lang | parser | 2984 | 2257 | 1.32 | 402 | 242 | ok |
| c02-json-query | parser | 2465 | 2336 | 1.06 | 440 | 243 | ok |
| c03-ini-toml | parser | 2182 | 1989 | 1.10 | 358 | 229 | ok |
| c04-stack-vm | parser | 1923 | 1599 | 1.20 | 332 | 171 | ok |
| c05-regex-engine | parser | 2247 | 2199 | 1.02 | 390 | 260 | ok |
| d01-worker-pool | concurrent | 379 | 284 | 1.33 | 68 | 30 | ok |
| d02-pipeline | concurrent | 552 | 443 | 1.25 | 93 | 53 | ok |
| d03-mapreduce | concurrent | 450 | 235 | 1.91 | 76 | 28 | ok |
| d04-dag-scheduler | concurrent | 618 | 543 | 1.14 | 114 | 60 | ok |
| d05-bank-transfers | concurrent | 742 | 531 | 1.40 | 119 | 66 | ok |
| e01-csv-sales | data | 731 | 524 | 1.40 | 92 | 46 | ok |
| e02-log-analyzer | data | 579 | 576 | 1.01 | 58 | 50 | ok |
| e03-text-stats | data | 495 | 431 | 1.15 | 67 | 38 | ok |
| e04-kv-file | data | 748 | 725 | 1.03 | 102 | 82 | ok |
| e05-invoice | data | 899 | 633 | 1.42 | 114 | 53 | ok |
| f01-library-loans | repair | 1084 | 1058 | 1.02 | 168 | 114 | ok |
| f02-calc-pipeline | repair | 1109 | 1036 | 1.07 | 174 | 138 | ok |
| f03-todo-api | repair | 1019 | 987 | 1.03 | 150 | 114 | ok |
| f04-sales-report | repair | 1003 | 961 | 1.04 | 145 | 113 | ok |
| f05-job-runner | repair | 698 | 708 | 0.99 | 108 | 85 | ok |
| total | | 33776 | 28980 | 1.17 | | | |

## After 6.1g (the new library)

Seven Siqod references rewritten with `io.write`/`read_line` style functions of 6.1g (the tasks, tests and Python
references are the same; every rewritten reference passes `validate.py`). Tokens: cl100k_base of the `.sq` and `.py` files.

| task | Siqod before | Siqod after | Python | ratio before | ratio after | lines before | lines after | Python lines |
|---|---|---|---|---|---|---|---|---|
| a04-markdown | 1192 | 1143 | 1018 | 1.17 | 1.12 | 192 | 186 | 110 |
| b02-redis-lite | 1047 | 899 | 799 | 1.31 | 1.13 | 191 | 161 | 93 |
| c04-stack-vm | 1923 | 1911 | 1599 | 1.20 | 1.20 | 332 | 336 | 171 |
| d03-mapreduce | 450 | 291 | 235 | 1.91 | 1.24 | 76 | 44 | 28 |
| d05-bank-transfers | 742 | 629 | 531 | 1.40 | 1.18 | 119 | 91 | 66 |
| e01-csv-sales | 731 | 673 | 524 | 1.40 | 1.28 | 92 | 85 | 46 |
| e05-invoice | 899 | 804 | 633 | 1.42 | 1.27 | 114 | 100 | 53 |
| total | 6984 | 6350 | 5339 | 1.31 | 1.19 | 1116 | 1003 | 567 |
