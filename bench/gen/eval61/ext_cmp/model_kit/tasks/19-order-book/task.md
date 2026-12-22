# Task 19: Price-Time Priority Limit Order Book (Multi-Module)

Structure your solution into two modules in separate files according to the language's convention:
- `book`: maintains resting bids/asks, executes matching, cancellation, and book snapshots.
- `main`: reads commands from standard input, drives `book`, and prints output.

Commands (one per non-empty line; `price` and `qty` are positive integers; `id` is a unique token):
- `BUY <id> <price> <qty>`: match against resting `SELL` orders with `sell.price <= price`, lowest ask price first, and earliest arrival (FIFO) within the same price. Each fill executes at the resting `SELL` order's price for `min(remaining_buy, remaining_sell)` and prints:
  `TRADE <buy_id> <sell_id> <exec_price> <exec_qty>`
  Any remaining quantity rests on the bid side.
- `SELL <id> <price> <qty>`: match against resting `BUY` orders with `buy.price >= price`, highest bid price first, FIFO within the same price. Each fill executes at the resting `BUY` order's price and prints:
  `TRADE <buy_id> <sell_id> <exec_price> <exec_qty>`
  Any remaining quantity rests on the ask side.
- `CANCEL <id>`: remove a resting order if present. Print `OK` if removed, `NOT_FOUND` otherwise.
- `BOOK`: print two lines:
  - `BIDS <p1>:<q1> <p2>:<q2> ...` (aggregated quantities per price level, descending price; or `BIDS NONE`)
  - `ASKS <p1>:<q1> <p2>:<q2> ...` (aggregated quantities per price level, ascending price; or `ASKS NONE`)

A resting order that is partly filled keeps its arrival position. All quantities and their sums fit in a signed 64-bit integer.
