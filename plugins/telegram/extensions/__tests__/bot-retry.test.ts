import { HttpError, InputFile, type ApiCallFn } from "grammy";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  RETRY,
  botClient,
  installRetries,
  networkRetry,
} from "../bot-retry.ts";

type Prev = (
  method: string,
  payload: Record<string, unknown>,
  signal?: AbortSignal,
) => Promise<Record<string, unknown>>;

const OK = { ok: true, result: true };
const networkError = (): HttpError =>
  new HttpError(
    "Network request for 'sendMessage' failed!",
    new Error("ECONNRESET"),
  );

function sleeps(): { waits: number[]; sleep: (ms: number) => Promise<void> } {
  const waits: number[] = [];

  return {
    waits,
    sleep: (ms: number): Promise<void> => {
      waits.push(ms);

      return Promise.resolve();
    },
  };
}

function fakeTimeouts(): void {
  vi.useFakeTimers();
  vi.spyOn(AbortSignal, "timeout").mockImplementation(
    (ms: number): AbortSignal => {
      const controller = new AbortController();

      setTimeout(() => controller.abort(), ms);

      return controller.signal;
    },
  );
}

function failing(
  times: number,
  error: () => Error = networkError,
): {
  prev: Prev;
  signals: (AbortSignal | undefined)[];
} {
  const signals: (AbortSignal | undefined)[] = [];
  let left = times;

  return {
    signals,
    prev: (_method, _payload, signal): ReturnType<Prev> => {
      signals.push(signal);

      if (left > 0) {
        left -= 1;

        return Promise.reject(error());
      }

      return Promise.resolve(OK);
    },
  };
}

const retry =
  (sleep: (ms: number) => Promise<void>, callTimeoutMs = 60_000) =>
  (
    prev: Prev,
    method: string,
    payload: Record<string, unknown>,
    signal?: AbortSignal,
  ): Promise<unknown> =>
    networkRetry({ retries: 3, callTimeoutMs, backoffMs: 3000, sleep })(
      prev as unknown as ApiCallFn,
      method as never,
      payload as never,
      signal as unknown as Parameters<ApiCallFn>[2],
    );

describe("botClient", () => {
  it("gives every call the upload timeout of 5 minutes", (): void => {
    expect(botClient(undefined)).toEqual({ timeoutSeconds: 300 });
  });

  it("takes the Bot API root when it is set", (): void => {
    expect(botClient("http://127.0.0.1:9000")).toEqual({
      timeoutSeconds: 300,
      apiRoot: "http://127.0.0.1:9000",
    });
  });

  it("ignores an empty Bot API root", (): void => {
    expect(botClient("")).toEqual({ timeoutSeconds: 300 });
  });
});

describe("networkRetry", () => {
  beforeEach(fakeTimeouts);

  afterEach((): void => {
    vi.useRealTimers();
  });

  it("waits the backoff on the real clock when no sleep is given", async (): Promise<void> => {
    const { prev, signals } = failing(1);
    const answer = networkRetry({
      retries: 3,
      callTimeoutMs: 60_000,
      backoffMs: 3000,
    })(prev as unknown as ApiCallFn, "sendMessage" as never, {} as never);

    await vi.advanceTimersByTimeAsync(2999);
    expect(signals).toHaveLength(1);

    await vi.advanceTimersByTimeAsync(1);
    await expect(answer).resolves.toBe(OK);
    expect(signals).toHaveLength(2);
  });

  it("gives a call with text, numbers and empty fields the call timeout", async (): Promise<void> => {
    const { sleep } = sleeps();
    const { prev, signals } = failing(0);

    await expect(
      retry(sleep)(prev, "sendMessage", {
        chat_id: 42,
        text: "hi",
        reply_markup: null,
        link_preview_options: { is_disabled: true },
      }),
    ).resolves.toBe(OK);
    expect(signals[0]).toBeInstanceOf(AbortSignal);
  });

  it("returns the answer of the first call that works", async (): Promise<void> => {
    const { waits, sleep } = sleeps();
    const { prev, signals } = failing(0);

    await expect(retry(sleep)(prev, "sendMessage", {})).resolves.toBe(OK);
    expect(signals).toHaveLength(1);
    expect(waits).toEqual([]);
  });

  it("sends a call again after a network error, doubling the wait", async (): Promise<void> => {
    const { waits, sleep } = sleeps();
    const { prev, signals } = failing(3);

    await expect(retry(sleep)(prev, "sendMessage", {})).resolves.toBe(OK);
    expect(signals).toHaveLength(4);
    expect(waits).toEqual([3000, 6000, 12_000]);
  });

  it("gives up after 3 retries, so the error reaches Claude", async (): Promise<void> => {
    const { waits, sleep } = sleeps();
    const { prev, signals } = failing(4);

    await expect(retry(sleep)(prev, "sendMessage", {})).rejects.toBeInstanceOf(
      HttpError,
    );
    expect(signals).toHaveLength(4);
    expect(waits).toEqual([3000, 6000, 12_000]);
  });

  it("does not retry an error that is not a network error", async (): Promise<void> => {
    const { waits, sleep } = sleeps();
    const { prev, signals } = failing(1, () => new Error("bad payload"));

    await expect(retry(sleep)(prev, "sendMessage", {})).rejects.toThrow(
      "bad payload",
    );
    expect(signals).toHaveLength(1);
    expect(waits).toEqual([]);
  });

  it("does not retry once the caller aborted", async (): Promise<void> => {
    const { waits, sleep } = sleeps();
    const { prev, signals } = failing(1);
    const caller = new AbortController();

    caller.abort();

    await expect(
      retry(sleep)(prev, "getUpdates", {}, caller.signal),
    ).rejects.toBeInstanceOf(HttpError);
    expect(signals).toHaveLength(1);
    expect(waits).toEqual([]);
  });

  it("aborts a call without a file after the call timeout", async (): Promise<void> => {
    const { sleep } = sleeps();
    const signals: AbortSignal[] = [];
    const prev: Prev = (_method, _payload, signal) =>
      new Promise((_resolve, reject) => {
        signals.push(signal as AbortSignal);
        signal?.addEventListener("abort", () => reject(networkError()));
      });

    const failure = retry(sleep, 20)(prev, "sendMessage", {
      text: "hi",
    }).catch((error: unknown) => error);

    await vi.advanceTimersByTimeAsync(100);
    expect(await failure).toBeInstanceOf(HttpError);
    expect(signals).toHaveLength(4);
    expect(signals.every((signal) => signal.aborted)).toBe(true);
  });

  it("keeps the caller's signal in the call timeout", async (): Promise<void> => {
    const { sleep } = sleeps();
    const { prev, signals } = failing(0);
    const caller = new AbortController();

    await retry(sleep)(prev, "sendMessage", {}, caller.signal);
    caller.abort();

    expect(signals[0]?.aborted).toBe(true);
  });

  it.each([
    ["a file", { document: new InputFile(Buffer.from("x"), "a.txt") }],
    [
      "a file inside a media group",
      { media: [{ type: "photo", media: new InputFile(Buffer.from("x")) }] },
    ],
  ])(
    "leaves a call that uploads %s to the client timeout",
    async (_case, payload): Promise<void> => {
      const { sleep } = sleeps();
      const { prev, signals } = failing(0);
      const caller = new AbortController();

      await retry(sleep)(prev, "sendDocument", payload);
      await retry(sleep)(prev, "sendDocument", payload, caller.signal);

      expect(signals).toEqual([undefined, caller.signal]);
    },
  );
});

describe("installRetries", () => {
  function client(base: Prev): {
    config: { use: (...transformers: unknown[]) => void };
    call: () => Prev;
  } {
    let call = base;

    return {
      config: {
        use: (...transformers: unknown[]): void => {
          for (const transformer of transformers as ((
            prev: Prev,
            ...args: Parameters<Prev>
          ) => ReturnType<Prev>)[]) {
            const prev = call;

            call = (method, payload, signal): ReturnType<Prev> =>
              transformer(prev, method, payload, signal);
          }
        },
      },
      call: (): Prev => call,
    };
  }

  beforeEach(fakeTimeouts);

  afterEach((): void => {
    vi.useRealTimers();
  });

  it("gives each send its own 60 s timeout, so the retry_after waits do not use it up", async (): Promise<void> => {
    const sends: number[] = [];
    const rateLimited = {
      ok: false,
      error_code: 429,
      description: "Too Many Requests: retry after 30",
      parameters: { retry_after: 30 },
    };
    const prev: Prev = () => {
      sends.push(Date.now());

      return Promise.resolve(sends.length <= 2 ? rateLimited : OK);
    };
    const { config, call } = client(prev);

    installRetries(config, { sleep: sleeps().sleep });

    const answer = call()("sendMessage", { text: "hi" });

    await vi.advanceTimersByTimeAsync(61_000);

    await expect(answer).resolves.toBe(OK);
    expect(sends).toHaveLength(3);
  });

  it("gives a call without a file a timeout of 60 seconds", async (): Promise<void> => {
    const timeout = vi.spyOn(AbortSignal, "timeout");
    const { prev } = failing(0);
    const { config, call } = client(prev);

    installRetries(config, { sleep: sleeps().sleep });
    await call()("sendMessage", { text: "hi" });

    expect(timeout).toHaveBeenCalledWith(60_000);
  });

  it("gives up after 3 network retries, so the error reaches Claude", async (): Promise<void> => {
    const { waits, sleep } = sleeps();
    const { prev, signals } = failing(4);
    const { config, call } = client(prev);

    installRetries(config, { sleep });

    await expect(call()("sendMessage", {})).rejects.toBeInstanceOf(HttpError);
    expect(signals).toHaveLength(RETRY.attempts + 1);
    expect(waits).toEqual([3000, 6000, 12_000]);
  });

  it("shares the 3 network retries of one call across a 429 in between", async (): Promise<void> => {
    const { waits, sleep } = sleeps();
    const answers: (() => Promise<Record<string, unknown>>)[] = [
      (): Promise<Record<string, unknown>> => Promise.reject(networkError()),
      (): Promise<Record<string, unknown>> => Promise.reject(networkError()),
      (): Promise<Record<string, unknown>> => Promise.reject(networkError()),
      (): Promise<Record<string, unknown>> =>
        Promise.resolve({
          ok: false,
          error_code: 429,
          description: "Too Many Requests: retry after 1",
          parameters: { retry_after: 1 },
        }),
      (): Promise<Record<string, unknown>> => Promise.reject(networkError()),
    ];
    let sends = 0;
    const prev: Prev = () => {
      sends += 1;

      return answers.shift()?.() ?? Promise.resolve(OK);
    };
    const { config, call } = client(prev);

    installRetries(config, { sleep });

    const outcome = call()("sendMessage", {}).catch((error: unknown) => error);

    await vi.advanceTimersByTimeAsync(2000);

    expect(await outcome).toBeInstanceOf(HttpError);
    expect(sends).toBe(5);
    expect(waits).toEqual([3000, 6000, 12_000]);
  });

  it("starts the network retries again on the next call", async (): Promise<void> => {
    const { waits, sleep } = sleeps();
    let sends = 0;
    const prev: Prev = () => {
      sends += 1;

      return sends % 4 === 0
        ? Promise.resolve(OK)
        : Promise.reject(networkError());
    };
    const { config, call } = client(prev);

    installRetries(config, { sleep });

    await expect(call()("sendMessage", {})).resolves.toBe(OK);
    await expect(call()("sendMessage", {})).resolves.toBe(OK);
    expect(waits).toEqual([3000, 6000, 12_000, 3000, 6000, 12_000]);
  });

  it("delivers a call after a network error and a 5xx", async (): Promise<void> => {
    const { sleep } = sleeps();
    const answers: (() => Promise<Record<string, unknown>>)[] = [
      (): Promise<Record<string, unknown>> => Promise.reject(networkError()),
      (): Promise<Record<string, unknown>> =>
        Promise.resolve({
          ok: false,
          error_code: 502,
          description: "Bad Gateway",
        }),
    ];
    const prev: Prev = () => answers.shift()?.() ?? Promise.resolve(OK);
    const { config, call } = client(prev);

    installRetries(config, { sleep });

    const answer = call()("sendMessage", {});

    await vi.advanceTimersByTimeAsync(10_000);
    expect(await answer).toBe(OK);
  });
});
