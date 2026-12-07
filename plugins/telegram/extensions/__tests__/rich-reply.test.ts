import { GrammyError } from "grammy";
import { describe, expect, it, vi } from "vitest";

import { richMessageParts } from "../rich-message.ts";
import { editRichMessage, sendRichReply, type RichApi } from "../rich-reply.ts";

const TABLE = "Results:\n\n| a | b |\n| --- | --- |\n| x | 1 |";
const PLAIN = "no table here";

function refused(code: number, description = "Bad Request"): GrammyError {
  return new GrammyError(
    "Call to 'sendRichMessage' failed!",
    { ok: false, error_code: code, description },
    "sendRichMessage",
    {},
  );
}

const NOT_MODIFIED =
  "Bad Request: message is not modified: specified new message content and reply markup are exactly the same as a current content and reply markup of the message";

interface Call {
  method: string;
  chatId: string;
  html: string;
  other?: unknown;
  messageId?: number;
}

function rejectWith<T>(failure: unknown): Promise<T> {
  return vi.fn<() => Promise<T>>().mockRejectedValue(failure)();
}

function fakeApi(failures: unknown[] = []): { api: RichApi; calls: Call[] } {
  const calls: Call[] = [];
  let nextId = 500;

  return {
    calls,
    api: {
      sendRichMessage: (
        chatId,
        richMessage,
        other,
      ): Promise<{ message_id: number }> => {
        calls.push({
          method: "sendRichMessage",
          chatId,
          html: richMessage.html,
          other,
        });

        const failure = failures.shift();

        if (failure !== undefined) return rejectWith(failure);

        nextId += 1;

        return Promise.resolve({ message_id: nextId });
      },
      editMessageText: (chatId, messageId, richMessage): Promise<unknown> => {
        calls.push({
          method: "editMessageText",
          chatId,
          messageId,
          html: richMessage.html,
        });

        const failure = failures.shift();

        if (failure !== undefined) return rejectWith(failure);

        return Promise.resolve(true);
      },
    },
  };
}

describe("rich-reply › sendRichReply", () => {
  it("returns null without calling Telegram when the text has no table", async (): Promise<void> => {
    const { api, calls } = fakeApi();

    await expect(
      sendRichReply(api, "1", PLAIN, () => undefined),
    ).resolves.toBeNull();
    expect(calls).toEqual([]);
  });

  it("sends the table as a Rich Message and returns its id", async (): Promise<void> => {
    const { api, calls } = fakeApi();

    await expect(
      sendRichReply(api, "1", TABLE, () => undefined),
    ).resolves.toEqual([501]);
    expect(calls).toEqual([
      {
        method: "sendRichMessage",
        chatId: "1",
        html: richMessageParts(TABLE)?.[0],
        other: undefined,
      },
    ]);
  });

  it("replies with each part the reply target asks for", async (): Promise<void> => {
    const { api, calls } = fakeApi();
    const long = `${"x".repeat(20_000)}\n\n${TABLE}\n\n${"y".repeat(20_000)}`;

    await sendRichReply(api, "1", long, (index) =>
      index === 0 ? 42 : undefined,
    );

    expect(calls.map((call) => call.other)).toEqual([
      { reply_parameters: { message_id: 42 } },
      undefined,
    ]);
  });

  it.each([400, 404])(
    "returns null to fall back to text when Telegram refuses the first part with %i",
    async (code): Promise<void> => {
      const logged: string[] = [];
      const { api } = fakeApi([refused(code)]);

      await expect(
        sendRichReply(
          api,
          "1",
          TABLE,
          () => undefined,
          (line) => logged.push(line),
        ),
      ).resolves.toBeNull();
      expect(logged).toEqual([
        `Call to 'sendRichMessage' failed! (${code}: Bad Request)`,
      ]);
    },
  );

  it("throws on a refusal that is not a 400 or a 404", async (): Promise<void> => {
    const { api } = fakeApi([refused(403)]);

    await expect(
      sendRichReply(api, "1", TABLE, () => undefined),
    ).rejects.toThrow(
      "reply failed after 0 of 1 part(s) sent: Call to 'sendRichMessage' failed! (403: Bad Request)",
    );
  });

  it("throws instead of falling back once a part went out", async (): Promise<void> => {
    const { api } = fakeApi([undefined, refused(400)]);
    const long = `${"x".repeat(20_000)}\n\n${TABLE}\n\n${"y".repeat(20_000)}`;

    await expect(
      sendRichReply(api, "1", long, () => undefined),
    ).rejects.toThrow("reply failed after 1 of 2 part(s) sent:");
  });

  it("names a thrown value that is not an Error", async (): Promise<void> => {
    const { api } = fakeApi(["socket closed"]);

    await expect(
      sendRichReply(api, "1", TABLE, () => undefined),
    ).rejects.toThrow("reply failed after 0 of 1 part(s) sent: socket closed");
  });

  it("keeps the original failure as the cause of the error it throws", async (): Promise<void> => {
    const failure = new Error("socket closed");
    const { api } = fakeApi([failure]);

    await expect(
      sendRichReply(api, "1", TABLE, () => undefined),
    ).rejects.toMatchObject({ cause: failure });
  });

  it("gives the text path back on a refusal when no one listens for it", async (): Promise<void> => {
    const { api } = fakeApi([refused(400)]);

    await expect(sendRichReply(api, "1", TABLE, () => undefined)).resolves.toBe(
      null,
    );
  });
});

describe("rich-reply › editRichMessage", () => {
  it("returns false without calling Telegram when the text has no table", async (): Promise<void> => {
    const { api, calls } = fakeApi();

    await expect(editRichMessage(api, "1", 7, PLAIN)).resolves.toBe(false);
    expect(calls).toEqual([]);
  });

  it("edits the message into a Rich Message", async (): Promise<void> => {
    const { api, calls } = fakeApi();

    await expect(editRichMessage(api, "1", 7, TABLE)).resolves.toBe(true);
    expect(calls).toEqual([
      {
        method: "editMessageText",
        chatId: "1",
        messageId: 7,
        html: richMessageParts(TABLE)?.[0],
      },
    ]);
  });

  it("returns false when the table needs more than one message", async (): Promise<void> => {
    const { api, calls } = fakeApi();
    const long = `${"x".repeat(20_000)}\n\n${TABLE}\n\n${"y".repeat(20_000)}`;

    await expect(editRichMessage(api, "1", 7, long)).resolves.toBe(false);
    expect(calls).toEqual([]);
  });

  it("returns false to fall back to a text edit when Telegram refuses it", async (): Promise<void> => {
    const { api } = fakeApi([refused(400)]);

    await expect(editRichMessage(api, "1", 7, TABLE)).resolves.toBe(false);
  });

  it("returns true and keeps the table when Telegram says the message is not modified", async (): Promise<void> => {
    const { api } = fakeApi([refused(400, NOT_MODIFIED)]);
    const onRefused = vi.fn<(error: string) => void>();

    await expect(editRichMessage(api, "1", 7, TABLE, onRefused)).resolves.toBe(
      true,
    );
    expect(onRefused).not.toHaveBeenCalled();
  });

  it("reports the refusal it falls back from", async (): Promise<void> => {
    const refusal = refused(400, "Bad Request: no rich");
    const { api } = fakeApi([refusal]);
    const onRefused = vi.fn<(error: string) => void>();

    await expect(editRichMessage(api, "1", 7, TABLE, onRefused)).resolves.toBe(
      false,
    );
    expect(onRefused).toHaveBeenCalledWith(refusal.message);
  });

  it("throws on a not modified answer that is not a 400", async (): Promise<void> => {
    const { api } = fakeApi([refused(403, NOT_MODIFIED)]);

    await expect(editRichMessage(api, "1", 7, TABLE)).rejects.toBeInstanceOf(
      GrammyError,
    );
  });

  it("throws on any other failure", async (): Promise<void> => {
    const { api } = fakeApi([refused(403)]);

    await expect(editRichMessage(api, "1", 7, TABLE)).rejects.toBeInstanceOf(
      GrammyError,
    );
  });
});
