import type { Messages } from "./i18n.ts";

export interface RepliedMessage {
  text?: string;
  caption?: string;
  rich_message?: { blocks?: unknown[] };
  from?: { id: number; first_name: string };
}

export interface ReplyQuote {
  text?: string;
  rich_texts?: unknown[];
}

export interface ReplyParticipants {
  senderId: number;
  botId: number;
}

function headerFor(
  from: RepliedMessage["from"],
  { senderId, botId }: ReplyParticipants,
  messages: Messages,
): string {
  if (from === undefined || from.id === senderId) {
    return messages.replyHeader(false);
  }

  return from.id === botId
    ? messages.replyHeader(true)
    : messages.replyHeaderOther(from.first_name);
}

function richText(value: unknown): string {
  if (typeof value === "string") return value;

  if (Array.isArray(value)) return value.map(richText).join("");

  if (typeof value === "object" && value !== null && "text" in value) {
    return richText(value.text);
  }

  if (
    typeof value === "object" &&
    value !== null &&
    "expression" in value &&
    typeof value.expression === "string"
  ) {
    return value.expression;
  }

  return "";
}

function blockLines(block: unknown): string[] {
  if (typeof block !== "object" || block === null) return [];

  if ("cells" in block && Array.isArray(block.cells)) {
    return block.cells.map((row: unknown) =>
      (Array.isArray(row) ? row : []).map(richText).join(" | "),
    );
  }

  if ("items" in block && Array.isArray(block.items)) {
    return block.items.flatMap((item: unknown) => {
      const label =
        typeof item === "object" && item !== null && "label" in item
          ? `${String(item.label)} `
          : "";
      const [first = "", ...rest] = blockLines(item);

      return [`${label}${first}`, ...rest];
    });
  }

  if ("blocks" in block && Array.isArray(block.blocks)) {
    return block.blocks.flatMap(blockLines);
  }

  const line = richText(block);

  return line === "" ? [] : [line];
}

function quotedText(quote: ReplyQuote | undefined): string | undefined {
  const plain = quote?.text?.trim() ?? "";
  const quoted =
    plain === ""
      ? (quote?.rich_texts ?? []).map(richText).join("\n").trim()
      : plain;

  return quoted === "" ? undefined : quoted;
}

export function withReplyContext(
  text: string,
  replied: RepliedMessage | undefined,
  participants: ReplyParticipants,
  messages: Messages,
  quote?: ReplyQuote,
): string {
  if (replied === undefined) return text;

  const repliedText =
    quotedText(quote) ??
    replied.text ??
    replied.caption ??
    replied.rich_message?.blocks?.flatMap(blockLines).join("\n");

  if (!repliedText?.trim()) return text;

  const header = headerFor(replied.from, participants, messages);

  return `${header}:\n«${repliedText.trim()}»\n\n${text}`;
}
