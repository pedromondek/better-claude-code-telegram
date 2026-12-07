import {
  FENCE,
  QUOTE_LINE,
  escapeHtml,
  inlineMarkdown,
  inlineSpans,
  renderTable,
  rowCells,
  tableRowsAt,
} from "./telegram-html.ts";

export const RICH_LIMITS = {
  characters: 32_768,
  blocks: 500,
  columns: 20,
  compactFrom: 7,
} as const;

export type ColumnAlign = "left" | "center" | "right";

type TextBlock =
  { kind: "paragraph"; lines: string[] } | { kind: "quote"; lines: string[] };

type RichBlock =
  | TextBlock
  | { kind: "code"; lines: string[] }
  | { kind: "table"; rows: string[] };

const IGNORED_CELLS = new Set(["", "—", "–", "-", "n/a"]);
const NUMBER_CELL =
  /^[+\-−]?(?:US\$|R\$|[$€£¥₹])?\s?\d[\d.,\s]*(?:\s?(?:%|[a-zµ°]{1,4}|[$€£¥₹]))?$/iu;
const SYMBOL_CELL = /^[\p{Extended_Pictographic}\p{So}\p{Sm}\s]+$/u;
const EMOJI_JOINERS = /\u200d|\ufe0f/gu;
const TABLE_ROW_TAG = "<tr>";
const TABLE_FIXED_BLOCKS = 2;

export function columnAlign(cells: string[]): ColumnAlign {
  const counted = cells.filter(
    (cell) => !IGNORED_CELLS.has(cell.trim().toLowerCase()),
  );

  if (counted.length === 0) return "left";

  if (counted.every((cell) => NUMBER_CELL.test(cell.trim()))) return "right";

  if (
    counted.every((cell) =>
      SYMBOL_CELL.test(cell.replaceAll(EMOJI_JOINERS, "")),
    )
  ) {
    return "center";
  }

  return "left";
}

function parseRichBlocks(text: string): RichBlock[] {
  const blocks: RichBlock[] = [];
  const lines = text.split("\n");
  let index = 0;
  let open: TextBlock | null = null;

  const pushLine = (kind: TextBlock["kind"], line: string): void => {
    if (open?.kind === kind) {
      open.lines.push(line);
    } else {
      const started: TextBlock = { kind, lines: [line] };

      open = started;
      blocks.push(started);
    }
  };

  while (index < lines.length) {
    const line = lines[index];

    if (FENCE.test(line)) {
      const code: string[] = [];

      open = null;
      index += 1;

      while (index < lines.length && !FENCE.test(lines[index])) {
        code.push(lines[index]);
        index += 1;
      }

      blocks.push({ kind: "code", lines: code });
      index += 1;
      continue;
    }

    const table = tableRowsAt(lines, index);

    if (table) {
      open = null;
      index = table.next;
      blocks.push({ kind: "table", rows: table.rows });
      continue;
    }

    const quoted = QUOTE_LINE.exec(line);

    if (line.trim() === "") open = null;
    else if (quoted) pushLine("quote", quoted[1]);
    else pushLine("paragraph", line);

    index += 1;
  }

  return blocks.filter(
    (block) => block.kind === "table" || block.lines.length > 0,
  );
}

function blockWeight(html: string): number {
  return html.split(TABLE_ROW_TAG).length;
}

function tableHtml(header: string[], body: string[][]): string[] {
  const columnCount = Math.max(header.length, ...body.map((row) => row.length));
  const pad = (row: string[]): string[] =>
    Array.from({ length: columnCount }, (_, column) => row[column] ?? "");
  const rows = body.map(pad);
  const aligns = pad(header).map((_, column) =>
    columnAlign(rows.map((row) => row[column])),
  );
  const rowHtml = (tag: "th" | "td", row: string[]): string =>
    `<tr>${row.map((value, column) => `<${tag} align="${aligns[column]}" valign="top">${inlineSpans(value)}</${tag}>`).join("")}</tr>`;
  const open = `<table bordered striped${columnCount >= RICH_LIMITS.compactFrom ? " compact" : ""}>`;
  const headerRow = rowHtml("th", pad(header));
  const tables: string[] = [];
  let current = "";
  let currentRows = 0;

  for (const row of rows.map((cells) => rowHtml("td", cells))) {
    const closed = `${open}${headerRow}${current}${row}</table>`;
    const full =
      closed.length > RICH_LIMITS.characters ||
      TABLE_FIXED_BLOCKS + currentRows + 1 > RICH_LIMITS.blocks;

    if (full) {
      tables.push(`${open}${headerRow}${current}</table>`);
      current = row;
      currentRows = 1;
    } else {
      current += row;
      currentRows += 1;
    }
  }

  tables.push(`${open}${headerRow}${current}</table>`);

  return tables;
}

function blockHtml(block: RichBlock): string[] {
  if (block.kind === "code") {
    return [`<pre>${escapeHtml(block.lines.join("\n"))}</pre>`];
  }

  if (block.kind === "paragraph") {
    return [`<p>${block.lines.map(inlineMarkdown).join("<br>")}</p>`];
  }

  if (block.kind === "quote") {
    return [
      `<blockquote>${block.lines.map(inlineMarkdown).join("<br>")}</blockquote>`,
    ];
  }

  const header = rowCells(block.rows[0]);
  const body = block.rows.slice(2).map(rowCells);
  const columnCount = Math.max(header.length, ...body.map((row) => row.length));

  if (columnCount > RICH_LIMITS.columns) {
    return [`<pre>${escapeHtml(renderTable(block.rows).join("\n"))}</pre>`];
  }

  return tableHtml(header, body);
}

export function richMessageParts(text: string): string[] | null {
  const blocks = parseRichBlocks(text);

  if (!blocks.some((block) => block.kind === "table")) return null;

  const htmls = blocks.flatMap(blockHtml);

  if (htmls.some((html) => html.length > RICH_LIMITS.characters)) return null;

  const parts: string[] = [];
  let current = "";
  let count = 0;

  for (const html of htmls) {
    const weight = blockWeight(html);
    const full =
      current.length + html.length > RICH_LIMITS.characters ||
      count + weight > RICH_LIMITS.blocks;

    if (full) {
      parts.push(current);
      current = "";
      count = 0;
    }

    current += html;
    count += weight;
  }

  parts.push(current);

  return parts;
}
