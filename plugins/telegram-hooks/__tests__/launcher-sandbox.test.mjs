import { spawn, spawnSync } from "node:child_process";
import { existsSync, rmSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

import { launcherSandbox, waitUntil } from "./support/launcher-sandbox.mjs";

const GATE_TIMEOUT_STATUS = 75;
const FAKE_CURL_EXIT_WAIT_MS = 3000;

function liveProcesses(folder) {
  const result = spawnSync("ps", ["-eo", "pid,args"], { encoding: "utf8" });

  return result.stdout.split("\n").filter((line) => line.includes(folder));
}

function blockedSandbox() {
  const sandbox = launcherSandbox();

  sandbox.store("0.1.0");
  sandbox.pluginVersion("0.2.0");
  sandbox.published("0.2.0");
  sandbox.run({ env: { BCCT_TEST_GATE: sandbox.gate } });

  return sandbox;
}

describe("launcherSandbox teardown", () => {
  it("leaves no live process and no folder when the gate never opened", async () => {
    const sandbox = blockedSandbox();

    try {
      await waitUntil(() => sandbox.downloads().length > 0);
      await waitUntil(() => liveProcesses(sandbox.folder).length > 0);
      expect(liveProcesses(sandbox.folder).length).toBeGreaterThan(0);

      await sandbox.remove();

      expect(liveProcesses(sandbox.folder)).toEqual([]);
      expect(existsSync(sandbox.folder)).toBe(false);
    } finally {
      await sandbox.remove();
    }
  });

  it("kills a process that ignores the gate", async () => {
    const sandbox = launcherSandbox();

    try {
      sandbox.tool("hang", "while :; do /bin/sleep 0.02; done");
      spawn(join(sandbox.folder, "tools", "hang"), [], {
        stdio: "ignore",
        detached: true,
      }).unref();
      await waitUntil(() => liveProcesses(sandbox.folder).length > 0);
      expect(liveProcesses(sandbox.folder).length).toBeGreaterThan(0);

      await sandbox.remove();

      expect(liveProcesses(sandbox.folder)).toEqual([]);
      expect(existsSync(sandbox.folder)).toBe(false);
    } finally {
      await sandbox.remove();
    }
  });

  it("stops the fake curl on its own once its folder is gone", async () => {
    const sandbox = launcherSandbox();
    let status;
    const child = spawn(join(sandbox.folder, "tools", "curl"), ["--version"], {
      env: { ...process.env, BCCT_TEST_GATE: sandbox.gate },
      stdio: "ignore",
    });

    child.on("close", (code) => {
      status = code;
    });

    try {
      await waitUntil(() => sandbox.downloads().length > 0);
      expect(status).toBeUndefined();

      rmSync(sandbox.folder, { recursive: true, force: true });
      await waitUntil(() => status !== undefined, FAKE_CURL_EXIT_WAIT_MS);

      expect(status).toBe(GATE_TIMEOUT_STATUS);
    } finally {
      child.kill("SIGKILL");
      await sandbox.remove();
    }
  });

  it("removes the folder of a sandbox that never started a job", async () => {
    const sandbox = launcherSandbox();

    await sandbox.remove();

    expect(liveProcesses(sandbox.folder)).toEqual([]);
    expect(existsSync(sandbox.folder)).toBe(false);
  });
});
