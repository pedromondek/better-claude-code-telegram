import { describe, expect, it } from "vitest";

import { RICH_LIMITS, columnAlign, richMessageParts } from "../rich-message.ts";

const TABLE = [
  "| Service | Latency | Status |",
  "| --- | --- | --- |",
  "| api | 120 ms | ✅ |",
  "| web | 95 ms | ❌ |",
].join("\n");

const cell = (tag: "th" | "td", align: string, text: string): string =>
  `<${tag} align="${align}" valign="top">${text}</${tag}>`;

describe("rich-message › detection", () => {
  it("returns null for a text without a table", (): void => {
    expect(richMessageParts("just a reply\nwith two lines")).toBeNull();
  });

  it("returns null when the table sits inside a code block", (): void => {
    expect(richMessageParts(`\`\`\`\n${TABLE}\n\`\`\``)).toBeNull();
  });

  it("returns null for pipes without the separator row", (): void => {
    expect(richMessageParts("| a | b |\n| c | d |")).toBeNull();
  });
});

describe("rich-message › table", () => {
  it("builds a bordered striped table with the first row as the header", (): void => {
    expect(richMessageParts(TABLE)).toEqual([
      [
        "<table bordered striped>",
        `<tr>${cell("th", "left", "Service")}${cell("th", "right", "Latency")}${cell("th", "center", "Status")}</tr>`,
        `<tr>${cell("td", "left", "api")}${cell("td", "right", "120 ms")}${cell("td", "center", "✅")}</tr>`,
        `<tr>${cell("td", "left", "web")}${cell("td", "right", "95 ms")}${cell("td", "center", "❌")}</tr>`,
        "</table>",
      ].join(""),
    ]);
  });

  it.each([
    ["a separator without outer pipes", "| A | B |\n--- | ---\n| x | 1 |"],
    [
      "a separator without the closing pipe",
      "| A | B |\n| --- | ---\n| x | 1 |",
    ],
  ])("keeps the body in the table after %s", (_name, text): void => {
    expect(richMessageParts(text)).toEqual([
      [
        "<table bordered striped>",
        `<tr>${cell("th", "left", "A")}${cell("th", "right", "B")}</tr>`,
        `<tr>${cell("td", "left", "x")}${cell("td", "right", "1")}</tr>`,
        "</table>",
      ].join(""),
    ]);
  });

  it("keeps a data row of dashes after the separator", (): void => {
    const parts = richMessageParts(
      "| A | B |\n| --- | --- |\n| -- | -- |\n| x | 1 |",
    );

    expect(parts?.[0]).toContain(
      `<tr>${cell("td", "left", "--")}${cell("td", "left", "--")}</tr>`,
    );
  });

  it("keeps a cell that starts with # as written, not as a heading", (): void => {
    const parts = richMessageParts("| # Users |\n| --- |\n| 12 |");

    expect(parts?.[0]).toContain(cell("th", "right", "# Users"));
  });

  it("turns bold and code inside a cell into tags and escapes the rest", (): void => {
    const parts = richMessageParts(
      "| Name | Note |\n| --- | --- |\n| **main** | `a<b` & c |",
    );

    expect(parts?.[0]).toContain(cell("td", "left", "<b>main</b>"));
    expect(parts?.[0]).toContain(
      cell("td", "left", "<code>a&lt;b</code> &amp; c"),
    );
  });

  it("pads a short row with empty cells up to the widest row", (): void => {
    const parts = richMessageParts("| a | b |\n| --- | --- |\n| x |");

    expect(parts?.[0]).toContain(
      `<tr>${cell("td", "left", "x")}${cell("td", "left", "")}</tr>`,
    );
  });

  it("makes a table of 7 or more columns compact", (): void => {
    const row = (value: string): string =>
      `| ${Array.from({ length: 7 }, () => value).join(" | ")} |`;
    const seven = [row("h"), row("---"), row("x")].join("\n");
    const six = seven.replaceAll(/^\| [^|]+ /gmu, "");

    expect(richMessageParts(seven)?.[0]).toMatch(
      /^<table bordered striped compact>/u,
    );
    expect(richMessageParts(six)?.[0]).toMatch(/^<table bordered striped>/u);
  });

  it("sends a table over 20 columns as monospace text", (): void => {
    const row = (value: string): string =>
      `| ${Array.from({ length: RICH_LIMITS.columns + 1 }, () => value).join(" | ")} |`;
    const parts = richMessageParts([row("h"), row("---"), row("x")].join("\n"));

    expect(parts?.[0]).toMatch(/^<pre>h │ h/u);
    expect(parts?.[0]).toContain("\n");
    expect(parts?.[0]).not.toContain("<table");
  });

  it("keeps a table of exactly 20 columns as a table", (): void => {
    const row = (value: string): string =>
      `| ${Array.from({ length: RICH_LIMITS.columns }, () => value).join(" | ")} |`;

    expect(
      richMessageParts([row("h"), row("---"), row("x")].join("\n"))?.[0],
    ).toMatch(/^<table bordered striped compact>/u);
  });

  it("counts the columns of the widest row, also when the header is short", (): void => {
    const wide = `| ${Array.from({ length: RICH_LIMITS.columns + 1 }, () => "x").join(" | ")} |`;

    expect(
      richMessageParts(["| a | b |", "| --- | --- |", wide].join("\n"))?.[0],
    ).toMatch(/^<pre>/u);
  });

  it("keeps a table that closes at the exact limit in one table", (): void => {
    const table = (width: number): string =>
      `| a |\n| --- |\n| x |\n| ${"w".repeat(width)} |`;
    const base = richMessageParts(table(1))?.[0].length ?? 0;
    const exact = richMessageParts(table(1 + RICH_LIMITS.characters - base));

    expect(exact?.join("")).toHaveLength(RICH_LIMITS.characters);
    expect(exact?.join("").match(/<table /gu)).toHaveLength(1);
  });

  it("keeps a table of several short rows in one table", (): void => {
    const parts = richMessageParts(TABLE);

    expect(parts).toHaveLength(1);
    expect(parts?.[0].match(/<table /gu)).toHaveLength(1);
  });
});

describe("rich-message › column alignment", () => {
  it.each([
    [["12", "3.5", "-4"], "right"],
    [["10%", "120 ms", "1,200 MB"], "right"],
    [["$10", "R$ 5,00", "8 €"], "right"],
    [["12", "—", "n/a", ""], "right"],
    [["✅", "❌", "🟢"], "center"],
    [["✅", "—"], "center"],
    [["api", "12"], "left"],
    [["✅ done", "❌"], "left"],
    [["—", "N/A", ""], "left"],
    [["  12  ", "  3"], "right"],
    [["  ✅  ", "❌"], "center"],
    [["12", " — "], "right"],
    [["👨‍💻", "✅"], "center"],
    [["❤️", "✅"], "center"],
  ])("aligns %j to the %s", (cells, align): void => {
    expect(columnAlign(cells)).toBe(align);
  });
});

describe("rich-message › text around the table", () => {
  it("keeps the text before and after as paragraphs of the same message", (): void => {
    const parts = richMessageParts(
      `Here is the **summary**:\nsecond line\n\n${TABLE}\n\nAll <good> & done.`,
    );

    expect(parts).toHaveLength(1);
    expect(parts?.[0]).toMatch(
      /^<p>Here is the <b>summary<\/b>:<br>second line<\/p><table /u,
    );
    expect(parts?.[0]).toMatch(
      /<\/table><p>All &lt;good&gt; &amp; done\.<\/p>$/u,
    );
  });

  it("keeps a code block as preformatted text", (): void => {
    expect(
      richMessageParts(`${TABLE}\n\n\`\`\`\nif (a < b) run()\n\`\`\``)?.[0],
    ).toMatch(/<pre>if \(a &lt; b\) run\(\)<\/pre>$/u);
  });

  it("keeps the lines of a code block apart", (): void => {
    expect(
      richMessageParts(`${TABLE}\n\n\`\`\`\nfirst\nsecond\n\`\`\``)?.[0],
    ).toMatch(/<pre>first\nsecond<\/pre>$/u);
  });

  it("ends an unclosed code block at the end of the text", (): void => {
    const part = richMessageParts(`${TABLE}\n\n\`\`\`\nonly code`)?.[0];

    expect(part).toMatch(/<pre>only code<\/pre>$/u);
    expect(part).not.toContain("undefined");
  });

  it("starts a quote right after a paragraph line, with no blank line", (): void => {
    expect(richMessageParts(`text\n> quoted\n\n${TABLE}`)?.[0]).toMatch(
      /^<p>text<\/p><blockquote>quoted<\/blockquote><table /u,
    );
  });

  it("starts a new paragraph after a code block and after a table", (): void => {
    expect(
      richMessageParts(
        `before\n\`\`\`\ncode\n\`\`\`\nafter\n${TABLE}\nend`,
      )?.[0],
    ).toMatch(
      /^<p>before<\/p><pre>code<\/pre><p>after<\/p><table [\s\S]*<\/table><p>end<\/p>$/u,
    );
  });

  it("leaves out an empty code block", (): void => {
    expect(richMessageParts(`${TABLE}\n\n\`\`\`\n\`\`\``)?.[0]).not.toContain(
      "<pre>",
    );
  });

  it("takes a line of spaces as the end of a paragraph", (): void => {
    expect(richMessageParts(`one\n   \ntwo\n\n${TABLE}`)?.[0]).toMatch(
      /^<p>one<\/p><p>two<\/p><table /u,
    );
  });

  it("keeps a quote as a block quotation", (): void => {
    expect(richMessageParts(`> first\n> second\n\n${TABLE}`)?.[0]).toMatch(
      /^<blockquote>first<br>second<\/blockquote><table /u,
    );
  });
});

describe("rich-message › limits", () => {
  it("splits a long message at a block boundary", (): void => {
    const paragraph = "x".repeat(20_000);
    const parts = richMessageParts(`${paragraph}\n\n${TABLE}\n\n${paragraph}`);

    expect(parts).toHaveLength(2);
    expect(parts?.[0]).toBe(
      `<p>${paragraph}</p>${richMessageParts(TABLE)?.[0] ?? ""}`,
    );
    expect(parts?.[1]).toBe(`<p>${paragraph}</p>`);
    expect(parts?.every((part) => part.length <= RICH_LIMITS.characters)).toBe(
      true,
    );
  });

  it("splits a table too long for one message, repeating its header", (): void => {
    const rows = Array.from(
      { length: 400 },
      (_, index) => `| row ${index} | ${"y".repeat(80)} |`,
    );
    const parts = richMessageParts(
      ["| Name | Text |", "| --- | --- |", ...rows].join("\n"),
    );
    const header = `<tr>${cell("th", "left", "Name")}${cell("th", "left", "Text")}</tr>`;

    expect(parts?.length).toBeGreaterThan(1);
    expect(
      parts?.every((part) =>
        part.startsWith(`<table bordered striped>${header}`),
      ),
    ).toBe(true);
    expect(parts?.every((part) => part.length <= RICH_LIMITS.characters)).toBe(
      true,
    );
    expect(
      parts?.join("").match(/<td align="left" valign="top">row \d+</gu),
    ).toHaveLength(400);
  });

  it("keeps a block that fills the message to the exact limit in the same message", (): void => {
    const table = richMessageParts(TABLE)?.[0] ?? "";
    const paragraph = "x".repeat(RICH_LIMITS.characters - table.length - 7);
    const parts = richMessageParts(`${paragraph}\n\n${TABLE}`);

    expect(`<p>${paragraph}</p>${table}`).toHaveLength(RICH_LIMITS.characters);
    expect(parts).toHaveLength(1);
  });

  it("gives the text path back when one row alone is larger than a message", (): void => {
    const huge = `| big |\n| --- |\n| ${"z".repeat(RICH_LIMITS.characters)} |`;

    expect(richMessageParts(huge)).toBeNull();
  });

  it("gives the text path back when a block after the table is larger than a message", (): void => {
    const code = "c".repeat(RICH_LIMITS.characters + 200);

    expect(richMessageParts(`${TABLE}\n\n\`\`\`\n${code}\n\`\`\``)).toBeNull();
  });

  it.each([
    [498, 1],
    [499, 2],
  ])(
    "splits a table of %i rows into %i tables, the table and its header taking two blocks",
    (count, tables): void => {
      const rows = Array.from({ length: count }, (_, index) => `| r${index} |`);
      const parts = richMessageParts(["| h |", "| --- |", ...rows].join("\n"));

      expect(parts?.join("").match(/<table /gu)).toHaveLength(tables);
    },
  );

  it("counts each table row as a block of the message limit", (): void => {
    const rows = Array.from({ length: 600 }, (_, index) => `| r${index} |`);
    const parts =
      richMessageParts(["| h |", "| --- |", ...rows].join("\n")) ?? [];
    const blocks = (part: string): number =>
      (part.match(/<table |<tr>|<p>|<pre>|<blockquote>/gu) ?? []).length;

    expect(parts.length).toBeGreaterThan(1);
    expect(parts.every((part) => blocks(part) <= RICH_LIMITS.blocks)).toBe(
      true,
    );
    expect(parts.join("").match(/<td [^>]*>r\d+</gu)).toHaveLength(600);
  });

  it("starts a new message before a table whose rows would pass the block limit", (): void => {
    const paragraphs = Array.from({ length: 300 }, (_, index) => `p${index}`);
    const rows = Array.from({ length: 300 }, (_, index) => `| r${index} |`);
    const parts = richMessageParts(
      `${paragraphs.join("\n\n")}\n\n${["| h |", "| --- |", ...rows].join("\n")}`,
    );

    expect(parts).toHaveLength(2);
    expect(parts?.[0]).not.toContain("<table ");
    expect(parts?.[1]).toMatch(/^<table /u);
  });

  it("starts a new message after 500 blocks", (): void => {
    const paragraphs = Array.from({ length: 600 }, (_, index) => `p${index}`);
    const parts = richMessageParts(`${TABLE}\n\n${paragraphs.join("\n\n")}`);

    expect(parts).toHaveLength(2);
    expect(parts?.[0].match(/<p>|<table |<tr>/gu)).toHaveLength(
      RICH_LIMITS.blocks,
    );
    expect(parts?.[1].match(/<p>/gu)).toHaveLength(104);
  });
});
