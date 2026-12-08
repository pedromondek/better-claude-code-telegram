import {
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";

import {
  formatDelay,
  isQuietTime,
  linkPreviewOptions,
  readLocale,
  readQuietHours,
} from "./config.ts";
import { describeError, messagesFor, type Messages } from "./i18n.ts";
import type { Log } from "./log.ts";
import { toTelegramHtmlChunks } from "./telegram-html.ts";

export interface WaitingPing {
  sessionId: string;
  createdAt: number;
  dueAt: number;
  text: string;
  instance?: string | null;
  kind?: WrittenKind;
  released?: boolean;
}

interface PingApi {
  sendMessage(
    chatId: string,
    text: string,
    options?: {
      parse_mode?: "HTML";
      link_preview_options?: { is_disabled: boolean };
    },
  ): Promise<unknown>;
}

interface WaitingPingOptions {
  api: PingApi;
  appDir: string;
  allowedChats: () => string[];
  log: Log;
  now?: () => number;
  messages?: () => Messages;
}

export interface WaitingPingChannel {
  tick: () => Promise<void>;
  noteInbound: () => void;
  held: () => number;
}

export const LAST_PROMPT_FILE = "last-prompt";
export const LAST_INBOUND_FILE = "last-inbound";
export const FAILURE_KIND = "failure";
export const NOTICE_KIND = "notice";
export const SENT_SUFFIX = ".sent";

type WrittenKind = typeof FAILURE_KIND | typeof NOTICE_KIND;

const WRITTEN_KINDS: ReadonlySet<string> = new Set([FAILURE_KIND, NOTICE_KIND]);
const PING_SUFFIX = /\.json$/u;
const NOTICE_RETRY_MS = 60_000;

const RATE_LIMITED_CODE = 429;
const SERVER_ERROR_CODE = 500;

function rejectedForGood(error: unknown): boolean {
  const code = (error as { error_code?: unknown } | null | undefined)
    ?.error_code;

  return (
    typeof code === "number" &&
    code !== RATE_LIMITED_CODE &&
    code < SERVER_ERROR_CODE
  );
}

function sentAsWritten(ping: WaitingPing): boolean {
  return ping.kind !== undefined;
}

function followsTheConversation(ping: WaitingPing): boolean {
  return !ping.instance && !sentAsWritten(ping);
}

export function formatWaitingPing(
  ping: WaitingPing,
  messages: Messages,
): string {
  if (sentAsWritten(ping)) return ping.text;

  const delay = formatDelay((ping.dueAt - ping.createdAt) / 60_000);

  return messages.waitingPing(
    messages.waitingWho(ping.instance ?? null),
    delay,
    ping.text,
  );
}

export function isWaitingPing(value: unknown): value is WaitingPing {
  if (typeof value !== "object" || value === null) return false;

  const ping = value as Partial<WaitingPing>;

  return (
    typeof ping.sessionId === "string" &&
    typeof ping.dueAt === "number" &&
    typeof ping.createdAt === "number" &&
    typeof ping.text === "string" &&
    (ping.kind === undefined || WRITTEN_KINDS.has(ping.kind)) &&
    (ping.released === undefined || typeof ping.released === "boolean")
  );
}

export function conversationIsOnTelegram(
  lastInboundAt: number | null,
  lastPromptAt: number | null,
): boolean {
  return lastInboundAt !== null && lastInboundAt > (lastPromptAt ?? 0);
}

export function readPingTimestamp(appDir: string, name: string): number | null {
  try {
    const value = Number(readFileSync(join(appDir, "pings", name)).toString());

    return Number.isFinite(value) ? value : null;
  } catch {
    return null;
  }
}

export function readPingText(appDir: string, name: string): string | null {
  try {
    return readFileSync(join(appDir, "pings", name)).toString();
  } catch {
    return null;
  }
}

export function conversationOnTelegram(appDir: string): boolean {
  return conversationIsOnTelegram(
    readPingTimestamp(appDir, LAST_INBOUND_FILE),
    readPingTimestamp(appDir, LAST_PROMPT_FILE),
  );
}

export function createWaitingPing({
  api,
  appDir,
  allowedChats,
  log,
  now = Date.now,
  messages = (): Messages => messagesFor(readLocale(appDir)),
}: WaitingPingOptions): WaitingPingChannel {
  const pingsDir = join(appDir, "pings");

  function pingFiles(): string[] {
    try {
      return readdirSync(pingsDir).filter((name) => name.endsWith(".json"));
    } catch {
      return [];
    }
  }

  function readPing(name: string): WaitingPing | null {
    try {
      const ping: unknown = JSON.parse(
        readFileSync(join(pingsDir, name)).toString(),
      );

      return isWaitingPing(ping) ? ping : null;
    } catch {
      return null;
    }
  }

  function discardPing(name: string): void {
    rmSync(join(pingsDir, name), { force: true });
  }

  function sentName(name: string): string {
    return name.replace(PING_SUFFIX, SENT_SUFFIX);
  }

  function repeatsLastSent(name: string, ping: WaitingPing): boolean {
    return readPingText(appDir, sentName(name)) === ping.text;
  }

  function rememberSent(name: string, ping: WaitingPing): void {
    if (sentAsWritten(ping)) return;

    try {
      writeFileSync(join(pingsDir, sentName(name)), ping.text, {
        mode: 0o600,
      });
    } catch {}
  }

  function keepForRetry(name: string, ping: WaitingPing): void {
    try {
      writeFileSync(
        join(pingsDir, name),
        JSON.stringify({
          ...ping,
          released: false,
          dueAt: now() + NOTICE_RETRY_MS,
        }),
        { mode: 0o600, flag: "wx" },
      );
    } catch {}
  }

  function noteInbound(): void {
    try {
      mkdirSync(pingsDir, { recursive: true, mode: 0o700 });
      writeFileSync(join(pingsDir, LAST_INBOUND_FILE), String(now()), {
        mode: 0o600,
      });
    } catch {}

    for (const name of pingFiles()) {
      const ping = readPing(name);

      if (ping !== null && followsTheConversation(ping)) discardPing(name);
    }
  }

  async function tick(): Promise<void> {
    const quiet = isQuietTime(new Date(now()), readQuietHours(appDir));
    const onTelegram = conversationOnTelegram(appDir);

    for (const name of pingFiles()) {
      const ping = readPing(name);

      if (
        ping !== null &&
        ping.released !== true &&
        (now() < ping.dueAt || quiet)
      ) {
        continue;
      }

      discardPing(name);

      if (ping === null || (onTelegram && followsTheConversation(ping))) {
        continue;
      }

      const text = messages();

      if (repeatsLastSent(name, ping)) {
        log(text.pingRepeated(ping.instance ?? "telegram"));
        continue;
      }

      let delivered = false;
      let passingFailure = false;
      const chunks = toTelegramHtmlChunks(formatWaitingPing(ping, text));
      const sendOptions = {
        parse_mode: "HTML" as const,
        link_preview_options: linkPreviewOptions(appDir),
      };

      for (const chatId of allowedChats()) {
        let complete = true;

        for (const chunk of chunks) {
          await api
            .sendMessage(chatId, chunk, sendOptions)
            .catch((error: unknown) => {
              complete = false;

              if (!rejectedForGood(error)) passingFailure = true;
              log(text.pingFailed(describeError(error)));
            });
        }

        if (complete) delivered = true;
      }

      if (delivered) {
        rememberSent(name, ping);
        log(text.pingSent(ping.instance ?? "telegram"));
      } else if (
        ping.kind === NOTICE_KIND &&
        (passingFailure || allowedChats().length === 0)
      ) {
        keepForRetry(name, ping);
      }
    }
  }

  function held(): number {
    const onTelegram = conversationOnTelegram(appDir);

    return pingFiles().filter((name) => {
      const ping = readPing(name);

      return (
        ping !== null &&
        (ping.released === true || now() >= ping.dueAt) &&
        (!onTelegram || !followsTheConversation(ping)) &&
        !repeatsLastSent(name, ping)
      );
    }).length;
  }

  return { tick, noteInbound, held };
}
