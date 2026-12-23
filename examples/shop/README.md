# shop

The back office of a small shop as one HTTP server: products, stock movements with reservations, two roles with expiring tokens, CSV reports, and a SQLite file that keeps it all. Money is `std.decimal`, each request runs in one database transaction, and on start the stored ledger is replayed to check the balances.

    siq test
    siq run -- migrate     # creates or upgrades shop.sqlite
    siq run                # serves http://127.0.0.1:8787

The server needs `SHOP_MANAGER` and `SHOP_CLERK` in its environment: two different random secrets of at least 32 characters. It listens on the loopback address only and has no TLS and no login throttling, so keep it private.

## Requests

`POST /login` with a secret as the body (no newline) answers a token for `Authorization: Bearer <token>`. It expires after an hour; a 65th login drops the oldest. `POST /logout` ends it.

| request | who | body |
|---|---|---|
| `GET /items` | both | |
| `POST /items`, `POST /edit` (replaces and reactivates) | manager | `{"sku":"P01","title":"Paper","price":"2.50","minimum":5}` |
| `POST /archive` (only with no stock left) | manager | the SKU |
| `POST /move` | both | `{"id":"delivery-001","sku":"P01","action":"receive","count":30}` |
| `GET /inventory.csv`, `/low.csv`, `/sales.csv`, `/ledger.csv` | manager | |

The actions are `receive` and `discard` (manager), `sell`, `reserve`, `release` and `collect` (both). `id` makes a movement safe to send again: the same request returns the first receipt, another one with that ID gets 409.

SKUs are ASCII letters, digits, `_` and `-`, starting with a letter or digit. Titles cannot start with `=`, `+`, `-` or `@`, so that the CSV files are safe in a spreadsheet. A product holds at most a million units. Every successful `POST` writes the whole book, so this design is for small shops.
