import { spawnSync } from "node:child_process";
import { availableParallelism } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it, vi } from "vitest";

import {
  CPU_SHARE,
  WORKER_MEMORY_BYTES,
  defaultMaxWorkers,
  resolveMaxWorkers,
} from "../../test-workers.ts";

const ROOT = join(import.meta.dirname, "..", "..");
const MIB = 1024 * 1024;
const GIB = 1024 * MIB;
const STUB = pathToFileURL(
  join(import.meta.dirname, "fixtures", "stub-available-memory.mjs"),
).href;

function resolve(cores, availableMemoryBytes) {
  return resolveMaxWorkers({
    cores,
    availableMemoryBytes,
    workerMemoryBytes: WORKER_MEMORY_BYTES,
  });
}

function childEnv(availableMemoryBytes) {
  const env = {
    ...process.env,
    NODE_OPTIONS: `--import ${STUB}`,
    STUB_AVAILABLE_MEMORY: String(availableMemoryBytes),
  };
  delete env.VITEST_MAX_WORKERS;

  return env;
}

function loadedMaxWorkers(configFile, availableMemoryBytes) {
  const script = [
    `const config = (await import(${JSON.stringify(pathToFileURL(join(ROOT, configFile)).href)})).default;`,
    "console.log(JSON.stringify(config.test.maxWorkers ?? null));",
  ].join("\n");
  const { stdout, stderr, status } = spawnSync(
    process.execPath,
    ["--input-type=module", "-e", script],
    { cwd: ROOT, encoding: "utf8", env: childEnv(availableMemoryBytes) },
  );

  expect(stderr).not.toMatch(/Error/);
  expect(status).toBe(0);

  return JSON.parse(stdout.trim());
}

describe("test-workers › constants", () => {
  it("ties the worker memory to 768 MiB and the CPU share to 0.75", () => {
    expect(WORKER_MEMORY_BYTES).toBe(768 * 1024 * 1024);
    expect(CPU_SHARE).toBe(0.75);
  });
});

describe("test-workers › resolveMaxWorkers", () => {
  it("takes 75% of the cores when memory is plentiful", () => {
    expect(resolve(8, 64 * GIB)).toBe(6);
    expect(resolve(10, 64 * GIB)).toBe(8);
  });

  it("is bound by memory when it allows fewer workers than the cores", () => {
    expect(resolve(16, 3 * GIB)).toBe(4);
    expect(resolve(10, 2 * GIB)).toBe(2);
  });

  it("never goes below 1", () => {
    expect(resolve(1, 64 * GIB)).toBe(1);
    expect(resolve(10, 100 * MIB)).toBe(1);
    expect(resolve(10, 0)).toBe(1);
  });

  it("rounds the CPU share to the nearest whole worker", () => {
    expect(resolve(2, 64 * GIB)).toBe(2);
    expect(resolve(3, 64 * GIB)).toBe(2);
    expect(resolve(6, 64 * GIB)).toBe(5);
    expect(resolve(5, 64 * GIB)).toBe(4);
  });

  it("floors the memory bound and switches at the exact edge", () => {
    expect(resolve(32, 4 * WORKER_MEMORY_BYTES - 1)).toBe(3);
    expect(resolve(32, 4 * WORKER_MEMORY_BYTES)).toBe(4);
    expect(resolve(32, 4 * WORKER_MEMORY_BYTES + 1)).toBe(4);
  });

  it("takes the memory bound when both bounds are equal", () => {
    expect(resolve(8, 6 * WORKER_MEMORY_BYTES)).toBe(6);
  });

  it("uses the worker memory it is given", () => {
    expect(
      resolveMaxWorkers({
        cores: 32,
        availableMemoryBytes: 10 * GIB,
        workerMemoryBytes: 2 * GIB,
      }),
    ).toBe(5);
  });
});

describe("test-workers › defaultMaxWorkers", () => {
  it("reads the cores and the available memory of the process", () => {
    const availableMemory = vi
      .spyOn(process, "availableMemory")
      .mockReturnValue(3 * WORKER_MEMORY_BYTES);

    expect(defaultMaxWorkers()).toBe(
      Math.min(Math.max(1, Math.round(availableParallelism() * CPU_SHARE)), 3),
    );
    expect(availableMemory).toHaveBeenCalled();
  });

  it("follows the available memory of the process when it is the bound", () => {
    vi.spyOn(process, "availableMemory").mockReturnValue(1);

    expect(defaultMaxWorkers()).toBe(1);
  });
});

describe("vitest configs › maxWorkers", () => {
  it("vitest.config.ts follows the stubbed available memory", () => {
    expect(loadedMaxWorkers("vitest.config.ts", 3 * WORKER_MEMORY_BYTES)).toBe(
      Math.min(Math.round(availableParallelism() * 0.75), 3),
    );
    expect(loadedMaxWorkers("vitest.config.ts", 1)).toBe(1);
  });

  it("vitest.config.ts takes 75% of the cores with memory to spare", () => {
    expect(loadedMaxWorkers("vitest.config.ts", 1024 * GIB)).toBe(
      Math.max(1, Math.round(availableParallelism() * 0.75)),
    );
  });

  it("vitest.config.stryker.ts keeps one worker per runner", () => {
    expect(loadedMaxWorkers("vitest.config.stryker.ts", 1024 * GIB)).toBe(1);
  });

  it("vitest.config.e2e.ts sets no worker count of its own", () => {
    expect(loadedMaxWorkers("vitest.config.e2e.ts", 1)).toBeNull();
  });
});

describe("vitest › VITEST_MAX_WORKERS", () => {
  it("wins over the maxWorkers of the config", () => {
    const script = [
      'const { createVitest } = await import("vitest/node");',
      'const vitest = await createVitest("test", { watch: false, root: process.cwd() });',
      "console.log(vitest.config.maxWorkers);",
      "await vitest.close();",
    ].join("\n");
    const { stdout, status } = spawnSync(
      process.execPath,
      ["--input-type=module", "-e", script],
      {
        cwd: ROOT,
        encoding: "utf8",
        env: { ...childEnv(1024 * GIB), VITEST_MAX_WORKERS: "2" },
      },
    );

    expect(status).toBe(0);
    expect(stdout.trim().split("\n").at(-1)).toBe("2");
  });
});
