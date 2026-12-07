import { GrammyError } from "grammy";

import { richMessageParts } from "./rich-message.ts";

interface RichHtml {
  html: string;
}

interface ReplyOptions {
  reply_parameters: { message_id: number };
}

export interface RichApi {
  sendRichMessage(
    chatId: string,
    richMessage: RichHtml,
    other?: ReplyOptions,
  ): Promise<{ message_id: number }>;
  editMessageText(
    chatId: string,
    messageId: number,
    richMessage: RichHtml,
  ): Promise<unknown>;
}

const FALLBACK_CODES = new Set([400, 404]);

function isRefusal(error: unknown): error is GrammyError {
  return error instanceof GrammyError && FALLBACK_CODES.has(error.error_code);
}

const NOT_MODIFIED = "message is not modified";

function isUnchanged(error: unknown): boolean {
  return (
    error instanceof GrammyError &&
    error.error_code === 400 &&
    error.description.includes(NOT_MODIFIED)
  );
}

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export async function sendRichReply(
  api: RichApi,
  chatId: string,
  text: string,
  replyTo: (index: number) => number | undefined,
  onRefused: (error: string) => void = (): void => undefined,
): Promise<number[] | null> {
  const parts = richMessageParts(text);

  if (parts === null) return null;

  const ids: number[] = [];

  for (const [index, html] of parts.entries()) {
    const target = replyTo(index);

    try {
      const sent = await api.sendRichMessage(
        chatId,
        { html },
        target === undefined
          ? undefined
          : { reply_parameters: { message_id: target } },
      );

      ids.push(sent.message_id);
    } catch (error) {
      if (ids.length === 0 && isRefusal(error)) {
        onRefused(error.message);

        return null;
      }

      throw new Error(
        `reply failed after ${ids.length} of ${parts.length} part(s) sent: ${messageOf(error)}`,
        { cause: error },
      );
    }
  }

  return ids;
}

export async function editRichMessage(
  api: RichApi,
  chatId: string,
  messageId: number,
  text: string,
  onRefused: (error: string) => void = (): void => undefined,
): Promise<boolean> {
  const parts = richMessageParts(text);

  if (parts?.length !== 1) return false;

  try {
    await api.editMessageText(chatId, messageId, { html: parts[0] });

    return true;
  } catch (error) {
    if (isUnchanged(error)) return true;

    if (isRefusal(error)) {
      onRefused(error.message);

      return false;
    }

    throw error;
  }
}
