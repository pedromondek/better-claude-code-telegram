# Tables on Telegram

Send a table when it helps, written as a plain Markdown table in a `reply` with the default `format: "text"`. The channel turns the message into a native Telegram table, so do not draw columns by hand and do not wrap the table in a code block, which stays monospace text.

```
Latency by service:

| Service | Latency | Status |
| --- | --- | --- |
| api | 120 ms | ✅ |
| web | 95 ms | ❌ |
```

- The first row is the header, and the separator row (`| --- |`) is required.
- The channel applies the same rule to every table:
  - borders and stripes;
  - numbers, with `%`, a unit or a currency, to the right;
  - emoji and symbols centered;
  - the rest to the left;
  - a compact table from 7 columns.
- Write plain values; `—`, `n/a` and an empty cell do not change the alignment of the column.
- `**bold**` and `` `code` `` work inside a cell.
- The text before and after the table goes in the same message as paragraphs.
- A table over 20 columns goes as monospace text.
- A message too long for one native message is split, and a split table repeats its header. A single paragraph, quote, code block, table row together with its header, or table over 20 columns that passes 32,768 characters once converted sends the whole reply as plain text, with the table as raw Markdown, so send such a block in a reply of its own.
- In `format: "markdownv2"` the channel does not convert tables; use the default format for a reply with a table.
- `edit_message` converts the same way only when the new text fits one native message; a table that needs splitting is edited as plain text, so send it in a new `reply` instead.
