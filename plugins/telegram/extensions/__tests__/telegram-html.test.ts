import { describe, expect, it } from "vitest";

import {
  escapeHtml,
  parseBlocks,
  renderTable,
  tableRowsAt,
  toTelegramHtmlChunks,
} from "../telegram-html.ts";

const TABLE = [
  "| Do `.tar` | Aqui |",
  "|---|---|",
  "| Escuta sempre ligada | O canal entrega |",
  "| **Botões** | ok |",
];

describe("escapeHtml", () => {
  it("escapes the three characters Telegram HTML requires", (): void => {
    expect(escapeHtml("a < b && c > d")).toBe("a &lt; b &amp;&amp; c &gt; d");
  });
});

describe("tableRowsAt", () => {
  it("returns the header, the separator and the body as written, and the line after them", (): void => {
    expect(
      tableRowsAt(["intro", "| A |", "| --- |", "| x |", "after"], 1),
    ).toEqual({ rows: ["| A |", "| --- |", "| x |"], next: 4 });
  });

  it("returns null when the line after the header is not a separator", (): void => {
    expect(tableRowsAt(["| A |", "| x |"], 0)).toBeNull();
  });
});

describe("renderTable", () => {
  it("aligns the columns like the terminal table, without markdown markup", (): void => {
    expect(renderTable(TABLE)).toEqual([
      "Do .tar              │ Aqui",
      "─────────────────────┼────────────────",
      "Escuta sempre ligada │ O canal entrega",
      "Botões               │ ok",
    ]);
  });

  it("pads a row that has fewer cells", (): void => {
    expect(renderTable(["| A | B |", "|---|---|", "| x |"])).toEqual([
      "A │ B",
      "──┼──",
      "x │",
    ]);
  });

  it("reads an indented table like one at the margin", (): void => {
    expect(renderTable(["  | A | B |", "  |---|---|", "  | x | y |"])).toEqual([
      "A │ B",
      "──┼──",
      "x │ y",
    ]);
  });

  it("reads a row that has only the leading pipe", (): void => {
    expect(renderTable(["| A | B", "|---|---", "| x | y"])).toEqual([
      "A │ B",
      "──┼──",
      "x │ y",
    ]);
  });

  it("reads a row that has only the trailing pipe", (): void => {
    expect(renderTable(["A | B |", "--|--", "x | y |"])).toEqual([
      "A │ B",
      "──┼──",
      "x │ y",
    ]);
  });

  it("reads rows without the outer pipes", (): void => {
    expect(renderTable(["A | B", "--|--", "x | y"])).toEqual([
      "A │ B",
      "──┼──",
      "x │ y",
    ]);
  });
});

describe("parseBlocks", () => {
  it("splits text, table and code block into kinds", (): void => {
    const blocks = parseBlocks(
      ["Antes", ...TABLE, "Meio", "```", "const x = 1;", "```", "Depois"].join(
        "\n",
      ),
    );

    expect(blocks.map((block) => block.kind)).toEqual([
      "text",
      "pre",
      "text",
      "pre",
      "text",
    ]);
    expect(blocks[3].lines).toEqual(["const x = 1;"]);
  });

  it("keeps the body in the table after a separator without outer pipes", (): void => {
    const blocks = parseBlocks("| A | B |\n--- | ---\n| x | 1 |");

    expect(blocks.map((block) => block.kind)).toEqual(["pre"]);
    expect(blocks[0].lines.at(-1)).toBe("x │ 1");
  });

  it("keeps a data row of dashes after the separator", (): void => {
    const blocks = parseBlocks(
      "| A  | B  |\n| --- | --- |\n| -- | -- |\n| x  | 1  |",
    );

    expect(blocks[0].lines).toHaveLength(4);
    expect(blocks[0].lines[2]).toBe("-- │ --");
  });

  it("keeps a line with a pipe that is not a table as text", (): void => {
    expect(parseBlocks("| solto |").map((block) => block.kind)).toEqual([
      "text",
    ]);
  });

  it("keeps consecutive text lines in one block", (): void => {
    expect(parseBlocks("Antes\nDepois")).toEqual([
      { kind: "text", lines: ["Antes", "Depois"] },
    ]);
  });

  it("takes the rest as code when the fence never closes", (): void => {
    expect(parseBlocks("Antes\n```\nconst x = 1;\nconst y = 2;")).toEqual([
      { kind: "text", lines: ["Antes"] },
      { kind: "pre", lines: ["const x = 1;", "const y = 2;"] },
    ]);
  });

  it("keeps a horizontal rule under a text line as text", (): void => {
    expect(parseBlocks("Texto\n---")).toEqual([
      { kind: "text", lines: ["Texto", "---"] },
    ]);
  });
});

describe("toTelegramHtmlChunks", () => {
  it("converts bold, code and heading and escapes the rest", (): void => {
    expect(
      toTelegramHtmlChunks("## Título\n**Feito** com `npm ci` & <ok>"),
    ).toEqual([
      "<b>Título</b>\n<b>Feito</b> com <code>npm ci</code> &amp; &lt;ok&gt;",
    ]);
  });

  it("keeps the asterisks of a code span out of the bold that follows it", (): void => {
    expect(
      toTelegramHtmlChunks("Ignore `node_modules/**` in **every** config"),
    ).toEqual(["Ignore <code>node_modules/**</code> in <b>every</b> config"]);
  });

  it("keeps the asterisks of two code spans on one line as code", (): void => {
    expect(
      toTelegramHtmlChunks("**Run `npm ci`** then `src/**/a` and `lib/**/b`"),
    ).toEqual([
      "<b>Run <code>npm ci</code></b> then <code>src/**/a</code> and <code>lib/**/b</code>",
    ]);
  });

  it("keeps the digits outside a code span", (): void => {
    expect(toTelegramHtmlChunks("Step 2 of 3: `npm ci` and **go**")).toEqual([
      "Step 2 of 3: <code>npm ci</code> and <b>go</b>",
    ]);
  });

  it("keeps a private use placeholder typed in the text as typed", (): void => {
    expect(toTelegramHtmlChunks("a \u{E000}7\u{E001} b")).toEqual([
      "a \u{E000}7\u{E001} b",
    ]);
    expect(toTelegramHtmlChunks("a \u{E000}0\u{E001} b")).toEqual([
      "a \u{E000}0\u{E001} b",
    ]);
  });

  it("puts the table in a monospaced block", (): void => {
    const [html] = toTelegramHtmlChunks(TABLE.join("\n"));

    expect(html.startsWith("<pre>Do .tar")).toBe(true);
    expect(html.endsWith("ok</pre>")).toBe(true);
  });

  it("splits without cutting a tag, each part of a long block in its own pre", (): void => {
    const code = Array.from({ length: 600 }, (_, index) => `linha ${index}`);
    const chunks = toTelegramHtmlChunks(
      ["Intro", "```", ...code, "```"].join("\n"),
      1000,
    );

    expect(chunks.length).toBeGreaterThan(1);
    expect(chunks.every((chunk) => chunk.length <= 1000)).toBe(true);
    expect(
      chunks.every(
        (chunk) => chunk.split("<pre>").length === chunk.split("</pre>").length,
      ),
    ).toBe(true);
    expect(chunks.join("\n").split("linha ").length - 1).toBe(600);
  });

  it("packs quote lines up to the limit with the blockquote tags counted once", (): void => {
    const quote = Array.from(
      { length: 6 },
      (_, index) => `> ${"q".repeat(10)}${index}`,
    ).join("\n");

    expect(toTelegramHtmlChunks(quote, 60)).toEqual([
      "<blockquote>qqqqqqqqqq0\nqqqqqqqqqq1\nqqqqqqqqqq2</blockquote>",
      "<blockquote>qqqqqqqqqq3\nqqqqqqqqqq4\nqqqqqqqqqq5</blockquote>",
    ]);
  });

  it("packs code lines up to the limit with the escaped text and the pre tags counted", (): void => {
    const code = [
      "```",
      ...Array.from({ length: 6 }, (_, index) => `${"c".repeat(10)}${index} <`),
      "```",
    ].join("\n");

    expect(toTelegramHtmlChunks(code, 60)).toEqual([
      "<pre>cccccccccc0 &lt;\ncccccccccc1 &lt;</pre>",
      "<pre>cccccccccc2 &lt;\ncccccccccc3 &lt;</pre>",
      "<pre>cccccccccc4 &lt;\ncccccccccc5 &lt;</pre>",
    ]);
  });

  it("packs text lines by their rendered length when the markup grows", (): void => {
    const bold = Array.from(
      { length: 6 },
      (_, index) => `**${"b".repeat(8)}${index}**`,
    ).join("\n");

    expect(toTelegramHtmlChunks(bold, 40)).toEqual([
      "<b>bbbbbbbb0</b>\n<b>bbbbbbbb1</b>",
      "<b>bbbbbbbb2</b>\n<b>bbbbbbbb3</b>",
      "<b>bbbbbbbb4</b>\n<b>bbbbbbbb5</b>",
    ]);
  });

  it("packs text lines by the markup they render, not by their raw length", (): void => {
    expect(toTelegramHtmlChunks("**b**\n**b**\n**b**", 20)).toEqual([
      "<b>b</b>\n<b>b</b>",
      "<b>b</b>",
    ]);
  });

  it("packs code lines by their escaped text, without the markup of plain text", (): void => {
    expect(toTelegramHtmlChunks("```\n**b**\n**b**\n**b**\n```", 22)).toEqual([
      "<pre>**b**\n**b**</pre>",
      "<pre>**b**</pre>",
    ]);
  });

  it("packs 2,000 short lines into one message in well under a second", (): void => {
    const markdown = Array.from({ length: 2000 }, () => "a").join("\n");
    const startedAt = performance.now();
    const chunks = toTelegramHtmlChunks(markdown);
    const elapsed = performance.now() - startedAt;

    expect(chunks).toEqual([markdown]);
    expect(elapsed).toBeLessThan(250);
  });

  it("splits a single line longer than the limit", (): void => {
    const chunks = toTelegramHtmlChunks("x".repeat(5000), 1000);

    expect(chunks.every((chunk) => chunk.length <= 1000)).toBe(true);
    expect(chunks.join("").split("x").length - 1).toBe(5000);
  });

  it("keeps whole each line that fits alone when the block is over the limit", (): void => {
    const lines = ["a", "b", "c", "d", "e", "f"].map((letter) =>
      letter.repeat(300),
    );

    expect(toTelegramHtmlChunks(lines.join("\n"), 1000)).toEqual([
      lines.slice(0, 3).join("\n"),
      lines.slice(3).join("\n"),
    ]);
  });

  it("keeps whole a line exactly the limit long when its block is over the limit", (): void => {
    expect(toTelegramHtmlChunks(`${"a".repeat(20)}\nb`, 20)).toEqual([
      "a".repeat(20),
      "b",
    ]);
  });

  it("splits a long line of astral characters without breaking a surrogate pair", (): void => {
    const line = `a${"😀".repeat(2500)}`;
    const chunks = toTelegramHtmlChunks(line, 1000);

    expect(chunks.length).toBeGreaterThan(1);
    expect(chunks.every((chunk) => chunk.isWellFormed())).toBe(true);
    expect(chunks.every((chunk) => chunk.length <= 1000)).toBe(true);
    expect(chunks.join("").replaceAll("\n", "")).toBe(line);
  });

  it("only takes a heading at the start of the line, after the spaces", (): void => {
    expect(toTelegramHtmlChunks("##  Título\nUse C# ou F# aqui")).toEqual([
      "<b>Título</b>\nUse C# ou F# aqui",
    ]);
  });

  it("renders a heading that ends in a carriage return", (): void => {
    expect(toTelegramHtmlChunks("## Título\r\nCorpo")).toEqual([
      "<b>Título\r</b>\nCorpo",
    ]);
  });

  it("keeps the line breaks of a code block and joins small blocks in one message", (): void => {
    expect(
      toTelegramHtmlChunks("Antes\n```\nconst a = 1;\nconst b = 2;\n```"),
    ).toEqual(["Antes\n<pre>const a = 1;\nconst b = 2;</pre>"]);
  });

  it("joins two blocks that land exactly on the limit", (): void => {
    expect(toTelegramHtmlChunks("abcdefg\n```\nx\n```", 20)).toEqual([
      "abcdefg\n<pre>x</pre>",
    ]);
  });

  it("keeps a block that lands exactly on the limit whole", (): void => {
    expect(toTelegramHtmlChunks("x".repeat(50), 50)).toEqual(["x".repeat(50)]);
  });

  it("drops an empty code block after a text and between two texts", (): void => {
    expect(toTelegramHtmlChunks("Antes\n```\n```")).toEqual(["Antes"]);
    expect(toTelegramHtmlChunks("Antes\n```\n\n```\nDepois")).toEqual([
      "Antes\nDepois",
    ]);
  });

  it("sends nothing for a message that is only an empty code block", (): void => {
    expect(toTelegramHtmlChunks("```\n```")).toEqual([]);
    expect(toTelegramHtmlChunks("```\n  \n\n```")).toEqual([]);
    expect(toTelegramHtmlChunks("```")).toEqual([]);
  });

  it("keeps the blank lines of a code block that has content", (): void => {
    expect(toTelegramHtmlChunks("```\n\nx\n```")).toEqual(["<pre>\nx</pre>"]);
  });

  it("fills each part of a long code block up to the limit", (): void => {
    const code = [
      "a".repeat(10),
      "a".repeat(10),
      "a".repeat(10),
      "c".repeat(6),
    ];

    expect(
      toTelegramHtmlChunks(["```", ...code, "b", "```"].join("\n"), 50),
    ).toEqual([`<pre>${code.join("\n")}</pre>`, "<pre>b</pre>"]);
  });

  it("keeps the empty lines of a long text block", (): void => {
    const lines = [
      "a".repeat(10),
      "",
      "b".repeat(10),
      "",
      "c".repeat(10),
      "d".repeat(10),
    ];

    expect(
      toTelegramHtmlChunks([...lines, "e".repeat(10)].join("\n"), 50),
    ).toEqual([lines.join("\n"), "e".repeat(10)]);
  });

  it("sends a line that only passes the limit after escaping whole, with no empty message", (): void => {
    expect(
      toTelegramHtmlChunks(`\`\`\`\n${"&".repeat(10)}\n\`\`\``, 50),
    ).toEqual([`<pre>${"&amp;".repeat(10)}</pre>`]);
  });

  it("sends nothing for blank markdown", (): void => {
    expect(toTelegramHtmlChunks("")).toEqual([]);
    expect(toTelegramHtmlChunks(" \n  ")).toEqual([]);
  });
});

describe("block quotes", () => {
  const html = (markdown: string, limit?: number): string[] =>
    toTelegramHtmlChunks(markdown, limit);

  it("turns one quoted line into a blockquote", (): void => {
    expect(html("> uma linha")).toEqual(["<blockquote>uma linha</blockquote>"]);
  });

  it("takes the optional space after the marker and keeps any other", (): void => {
    expect(html(">sem espaço\n>  dois espaços\n   > indentada")).toEqual([
      "<blockquote>sem espaço\n dois espaços\nindentada</blockquote>",
    ]);
  });

  it("joins consecutive quoted lines in one blockquote", (): void => {
    expect(html("> a\n> b\n> c")).toEqual(["<blockquote>a\nb\nc</blockquote>"]);
  });

  it("keeps a quote between normal lines on its own", (): void => {
    expect(html("antes\n> citado\n> mais\ndepois")).toEqual([
      "antes\n<blockquote>citado\nmais</blockquote>\ndepois",
    ]);
  });

  it("splits two quotes separated by a blank line", (): void => {
    expect(html("> a\n\n> b")).toEqual([
      "<blockquote>a</blockquote>\n\n<blockquote>b</blockquote>",
    ]);
  });

  it("converts bold, code, escapes and HTML inside the quote", (): void => {
    expect(
      html("> 📋 **Motivo:** use `x**y` \\*ok\\* <b> & fim\n> ## Título"),
    ).toEqual([
      "<blockquote>📋 <b>Motivo:</b> use <code>x**y</code> *ok* &lt;b&gt; &amp; fim\n<b>Título</b></blockquote>",
    ]);
  });

  it("keeps an escaped greater-than at the start of a line as text", (): void => {
    expect(html("\\> não é citação")).toEqual(["&gt; não é citação"]);
    expect(parseBlocks("\\> texto")).toEqual([
      { kind: "text", lines: ["\\> texto"] },
    ]);
  });

  it("keeps a greater-than in the middle of a line as text", (): void => {
    expect(html("a > b")).toEqual(["a &gt; b"]);
  });

  it("keeps an empty quoted line inside the quote", (): void => {
    expect(html("> a\n>\n> b")).toEqual(["<blockquote>a\n\nb</blockquote>"]);
  });

  it("sends nothing for a quote that has only empty lines", (): void => {
    expect(html(">")).toEqual([]);
    expect(html("> \n>")).toEqual([]);
    expect(html(">   \n> \t")).toEqual([]);
    expect(html("antes\n>\ndepois")).toEqual(["antes\ndepois"]);
  });

  it("keeps a quote marker inside a fenced block literal", (): void => {
    expect(html("```\n> não é citação\n```")).toEqual([
      "<pre>&gt; não é citação</pre>",
    ]);
  });

  it("reads the marker line with a carriage return", (): void => {
    expect(html("> a\r\n> b")).toEqual(["<blockquote>a\r\nb</blockquote>"]);
  });

  it("splits a long quote across chunks, closing and reopening it", (): void => {
    const lines = Array.from({ length: 6 }, (_, index) => `linha ${index}`);
    const chunks = html(lines.map((line) => `> ${line}`).join("\n"), 60);

    expect(chunks.length).toBeGreaterThan(1);
    expect(
      chunks.every(
        (chunk) =>
          chunk.startsWith("<blockquote>") &&
          chunk.endsWith("</blockquote>") &&
          chunk.length <= 60,
      ),
    ).toBe(true);
    expect(
      chunks
        .join("\n")
        .replaceAll(/<\/?blockquote>/g, "")
        .split("\n"),
    ).toEqual(lines);
  });

  it("splits a quote line longer than the limit without leaving a tag open", (): void => {
    const chunks = html(`> ${"x".repeat(200)}`, 60);

    expect(chunks.length).toBeGreaterThan(1);
    expect(
      chunks.every(
        (chunk) =>
          /^<blockquote>[x\n]+<\/blockquote>$/.test(chunk) &&
          chunk.length <= 60,
      ),
    ).toBe(true);
    expect(chunks.join("").replaceAll(/<\/?blockquote>|\n/g, "")).toBe(
      "x".repeat(200),
    );
  });

  it("starts a new chunk when the quote does not fit after the text", (): void => {
    const text = "t".repeat(40);

    expect(html(`${text}\n> ${"q".repeat(30)}`, 60)).toEqual([
      text,
      `<blockquote>${"q".repeat(30)}</blockquote>`,
    ]);
  });
});

describe("backslash escapes", () => {
  const html = (markdown: string): string[] => toTelegramHtmlChunks(markdown);

  it("turns every escaped ASCII punctuation character into the literal one, escaping the HTML ones", (): void => {
    const punctuation = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
    const escaped = [...punctuation].map((char) => `\\${char}`).join("");

    expect(escaped.length).toBe(64);
    expect(html(escaped)).toEqual([
      "!\"#$%&amp;'()*+,-./:;&lt;=&gt;?@[\\]^_`{|}~",
    ]);
  });

  it("keeps an escaped asterisk pair out of the bold", (): void => {
    expect(html(String.raw`\*\*x\*\*`)).toEqual(["**x**"]);
  });

  it("keeps an escaped asterisk inside a bold as text", (): void => {
    expect(html(String.raw`**a\*b**`)).toEqual(["<b>a*b</b>"]);
  });

  it("keeps escaped backticks out of a code span", (): void => {
    expect(html("\\`x\\`")).toEqual(["`x`"]);
    expect(html("\\`x`")).toEqual(["`x`"]);
  });

  it("gives one literal backslash for a double backslash", (): void => {
    expect(html(String.raw`\\`)).toEqual(["\\"]);
  });

  it("lets the character after an escaped backslash keep its meaning", (): void => {
    expect(html(String.raw`\\**x**`)).toEqual(["\\<b>x</b>"]);
    expect(html(String.raw`\\*emphasis*`)).toEqual(["\\*emphasis*"]);
  });

  it("keeps a backslash before a character that is not punctuation", (): void => {
    expect(html(String.raw`C:\Users\x`)).toEqual([String.raw`C:\Users\x`]);
    expect(html("a\\")).toEqual(["a\\"]);
    expect(html("a\\é")).toEqual(["a\\é"]);
  });

  it("keeps an escape inside a code span literal", (): void => {
    expect(html("run `a\\*b\\\\` now")).toEqual([
      "run <code>a\\*b\\\\</code> now",
    ]);
    expect(html("run `a\\*b\\\\` now")).toHaveLength(1);
  });

  it("closes a code span on a backtick that follows a backslash", (): void => {
    expect(html("`a\\`b`")).toEqual(["<code>a\\</code>b`"]);
  });

  it("keeps an escape inside a fenced block literal", (): void => {
    expect(html("```\n\\*x\\* \\<b\\>\n```")).toEqual([
      "<pre>\\*x\\* \\&lt;b\\&gt;</pre>",
    ]);
  });

  it("does not take an escaped number sign at the start of a line as a heading", (): void => {
    expect(html(String.raw`\# not a title`)).toEqual(["# not a title"]);
    expect(html(String.raw`\## not a title`)).toEqual(["## not a title"]);
  });

  it("still takes a heading whose text has escapes", (): void => {
    expect(html(String.raw`## \*x\*`)).toEqual(["<b>*x*</b>"]);
  });

  it("escapes an escaped angle bracket and ampersand as HTML", (): void => {
    expect(html(String.raw`\<b\>`)).toEqual(["&lt;b&gt;"]);
    expect(html(String.raw`\&amp;`)).toEqual(["&amp;amp;"]);
  });

  it("does not take an escaped fence as a code block", (): void => {
    const fence = "\\`\\`\\`";

    expect(parseBlocks(`${fence}\ncode`)).toEqual([
      { kind: "text", lines: [fence, "code"] },
    ]);
    expect(html(`${fence}\ncode`)).toEqual(["```\ncode"]);
  });

  it("does not take a line that starts with an escaped pipe as a table row", (): void => {
    expect(parseBlocks(["\\| a | b |", "|---|---|"].join("\n"))).toEqual([
      { kind: "text", lines: ["\\| a | b |", "|---|---|"] },
    ]);
  });

  it("keeps an escaped pipe inside a table cell", (): void => {
    expect(renderTable(["| a \\| b | c |", "|---|---|", "| 1 | 2 |"])).toEqual([
      "a | b │ c",
      "──────┼──",
      "1     │ 2",
    ]);
  });

  it("unescapes a pipe inside a code span of a table cell, like GFM", (): void => {
    expect(
      renderTable([
        "| `ps aux \\| grep bun` | lists |",
        "|---|---|",
        "| x | b \\| c |",
      ]),
    ).toEqual([
      "ps aux | grep bun │ lists",
      "──────────────────┼──────",
      "x                 │ b | c",
    ]);
  });

  it("puts the unescaped pipe of a code span cell in the monospaced block", (): void => {
    expect(
      toTelegramHtmlChunks(
        ["| Comando | Faz |", "|---|---|", "| `ls \\| wc` | conta |"].join(
          "\n",
        ),
      ),
    ).toEqual(["<pre>Comando │ Faz\n────────┼──────\nls | wc │ conta</pre>"]);
  });

  it("keeps an escaped asterisk and backtick as text in a table cell", (): void => {
    expect(
      renderTable(["| \\*\\*x\\*\\* | **y** | `z` |", "|---|---|---|"]),
    ).toEqual(["**x** │ y │ z", "──────┼───┼──"]);
  });

  it("does not drop the closing pipe of a row that ends in an escaped pipe", (): void => {
    expect(renderTable(["| a | b \\|", "|---|---|"])).toEqual([
      "a │ b |",
      "──┼────",
    ]);
  });
});
