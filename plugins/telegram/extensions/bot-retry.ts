import { autoRetry } from "@grammyjs/auto-retry";
import { HttpError, InputFile, type ApiCallFn, type Transformer } from "grammy";

type GrammySignal = Parameters<ApiCallFn>[2];

const nativeSignal = (signal: GrammySignal): AbortSignal | undefined =>
  signal as unknown as AbortSignal | undefined;

const grammySignal = (signal: AbortSignal | undefined): GrammySignal =>
  signal as unknown as GrammySignal;

export const RETRY = {
  attempts: 3,
  maxDelaySeconds: 30,
  callTimeoutMs: 60_000,
  uploadTimeoutSeconds: 300,
  firstBackoffMs: 3000,
} as const;

export interface BotClientOptions {
  timeoutSeconds: number;
  apiRoot?: string;
}

export interface NetworkRetryOptions {
  retries: number;
  callTimeoutMs: number;
  backoffMs: number;
  sleep?: (ms: number) => Promise<void>;
  budget?: { used: number };
}

interface TransformerTarget {
  use: (...transformers: Transformer[]) => unknown;
}

const realSleep = (ms: number): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, ms));

export function botClient(apiRoot: string | undefined): BotClientOptions {
  return {
    timeoutSeconds: RETRY.uploadTimeoutSeconds,
    ...(apiRoot ? { apiRoot } : {}),
  };
}

function carriesFile(value: unknown): boolean {
  if (value instanceof InputFile) return true;

  if (typeof value !== "object" || value === null) return false;

  return Object.values(value).some(carriesFile);
}

function callSignal(
  payload: unknown,
  caller: AbortSignal | undefined,
  timeoutMs: number,
): AbortSignal | undefined {
  if (carriesFile(payload)) return caller;

  const timeout = AbortSignal.timeout(timeoutMs);

  return caller === undefined ? timeout : AbortSignal.any([caller, timeout]);
}

export function networkRetry({
  retries,
  callTimeoutMs,
  backoffMs,
  sleep = realSleep,
  budget,
}: NetworkRetryOptions): Transformer {
  return async (prev, method, payload, signal) => {
    const spent = budget ?? { used: 0 };

    for (;;) {
      try {
        return await prev(
          method,
          payload,
          grammySignal(
            callSignal(payload, nativeSignal(signal), callTimeoutMs),
          ),
        );
      } catch (error) {
        const retryable =
          error instanceof HttpError && signal?.aborted !== true;

        if (!retryable || spent.used >= retries) throw error;

        await sleep(backoffMs * 2 ** spent.used);
        spent.used += 1;
      }
    }
  };
}

export function installRetries(
  config: TransformerTarget,
  { sleep }: { sleep?: (ms: number) => Promise<void> } = {},
): void {
  const rateRetry = autoRetry({
    maxRetryAttempts: RETRY.attempts,
    maxDelaySeconds: RETRY.maxDelaySeconds,
    rethrowHttpErrors: true,
  });

  config.use((prev, method, payload, signal) => {
    const send = networkRetry({
      retries: RETRY.attempts,
      callTimeoutMs: RETRY.callTimeoutMs,
      backoffMs: RETRY.firstBackoffMs,
      sleep,
      budget: { used: 0 },
    });

    return rateRetry(
      (innerMethod, innerPayload, innerSignal) =>
        send(prev, innerMethod, innerPayload, innerSignal),
      method,
      payload,
      signal,
    );
  });
}
