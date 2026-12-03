import {
  existsSync,
  mkdirSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { PLATFORMS, REPOSITORY } from "../../../npm/shim/shim.constants.mjs";
import {
  ASSET,
  LAUNCHER,
  UPDATE_WAIT_MS,
  launcherSandbox,
  waitUntil,
} from "./support/launcher-sandbox.mjs";

const ROOT = join(import.meta.dirname, "..", "..", "..");
const HOOK_RS = join(ROOT, "rust", "crates", "bcct", "src", "hook.rs");
const LIB_RS = join(ROOT, "rust", "crates", "bcct", "src", "lib.rs");
const INSTALL_SH = join(ROOT, "install", "install.sh");
const UPDATE_RS = join(ROOT, "rust", "crates", "bcct", "src", "update.rs");
const MAPPING_LINE = /^\s*[\w |*]+\) (?:os|arch)=\w+ ;;$/u;
const RETRY_MINUTES = 60;
const LOCK_STALE_MINUTES = 10;
const DOWNLOAD_SECONDS = 300;
const PARALLEL_CALLS = 5;
const STALE_CALLS = 12;
const WINDOW_SECONDS = LOCK_STALE_MINUTES * 60;
const BOUNDARY = 1_800_000_000;
const EPOCH = BOUNDARY + WINDOW_SECONDS / 2;
const PINNED = { BCCT_TEST_EPOCH: String(EPOCH) };
const PLATFORM_CASES = [
  ["Linux", "x86_64", "bcct-linux-x64"],
  ["Linux", "aarch64", "bcct-linux-arm64"],
  ["Darwin", "arm64", "bcct-darwin-arm64"],
  ["Darwin", "x86_64", "bcct-darwin-x64"],
  ["MINGW64_NT-10.0-26100", "x86_64", "bcct-win32-x64.exe"],
  ["MSYS_NT-10.0-26100", "aarch64", "bcct-win32-arm64.exe"],
  ["CYGWIN_NT-10.0", "amd64", "bcct-win32-x64.exe"],
];
const FAKE_WGET = [
  'printf \'%s\\n\' "$*" >> "$BCCT_TEST_LOG/downloads"',
  "for last; do :; done",
  'while [ "$1" != -O ]; do shift; done',
  '/bin/cp "${last#file://}" "$2"',
].join("\n");

let sandbox;

beforeEach(() => {
  sandbox = launcherSandbox();
  sandbox.tool("wget", FAKE_WGET);
});

afterEach(async () => {
  try {
    await sandbox.settle();
  } finally {
    await sandbox.remove();
  }
});

function isAlive(pid) {
  try {
    process.kill(pid, 0);

    return true;
  } catch {
    return false;
  }
}

function wgetArguments() {
  return `-q -t 1 -T ${DOWNLOAD_SECONDS} -O ${sandbox.lock}/${ASSET} ${sandbox.releasesUrl}/v0.2.0/${ASSET}`;
}

function failedWith(reason, version = "0.2.0") {
  return { version, state: "failed", reason, time: expect.any(Number) };
}

function expectUntouched() {
  expect(sandbox.state()).toBeUndefined();
  expect(sandbox.downloads()).toEqual([]);
  expect(sandbox.selfInstalls()).toEqual([]);
}

function guardOfWindow(offset, epoch = EPOCH) {
  const window = Math.floor(epoch / WINDOW_SECONDS) + offset;

  return `${sandbox.lock}.takeover.${window}`;
}

function pinClock() {
  sandbox.tool(
    "date",
    [
      'if [ -n "${BCCT_TEST_EPOCH:-}" ] && [ "${1:-}" = +%s ]; then',
      '  [ -z "${BCCT_TEST_DATE_PAUSE:-}" ] || /bin/sleep "$BCCT_TEST_DATE_PAUSE"',
      '  echo "$BCCT_TEST_EPOCH"',
      "  exit 0",
      "fi",
      'exec /bin/date "$@"',
    ].join("\n"),
  );
  sandbox.tool(
    "find",
    [
      'found=$(/usr/bin/find "$@")',
      '[ -z "${BCCT_TEST_FIND_PAUSE:-}" ] || /bin/sleep "$BCCT_TEST_FIND_PAUSE"',
      '[ -z "$found" ] || printf "%s\\n" "$found"',
    ].join("\n"),
  );
}

function newerPlugin() {
  sandbox.store("0.1.1");
  sandbox.pluginVersion("0.2.0");

  return sandbox.published("0.2.0");
}

describe(
  "the bcct launcher › binary update",
  { timeout: UPDATE_WAIT_MS * 2 },
  () => {
    it("installs the binary of a newer plugin in the background for the next call", async () => {
      const hash = newerPlugin();
      const before = Math.floor(Date.now() / 1000);

      const first = sandbox.run();
      const state = await sandbox.settle();
      const second = sandbox.run();

      expect(first.status).toBe(0);
      expect(first.stdout).toBe("");
      expect(first.stderr).toBe("bcct 0.1.1 stderr\n");
      expect(state).toEqual({
        version: "0.2.0",
        state: "done",
        time: expect.any(Number),
      });
      expect(state.time).toBeGreaterThanOrEqual(before);
      expect(sandbox.downloads()).toEqual([
        expect.stringContaining(`${sandbox.releasesUrl}/v0.2.0/${ASSET} `),
      ]);
      const downloaded = join(sandbox.lock, ASSET);
      expect(sandbox.selfInstalls()).toEqual([
        `0.2.0 ${downloaded} self-install ${downloaded} --sha256 ${hash} --from release --if-active 0.1.1`,
      ]);
      expect(sandbox.current()).toBe("stable/0.2.0");
      expect(second.stderr).toBe("bcct 0.2.0 stderr\n");
      expect(sandbox.runs()).toEqual(["0.1.1 hook stop", "0.2.0 hook stop"]);
      expect(sandbox.downloads()).toHaveLength(1);
    });

    it.each(["sh", "bash"])(
      "returns from the hook under %s before the download ends",
      async (shell) => {
        newerPlugin();

        const result = sandbox.run({
          shell,
          env: { BCCT_TEST_GATE: sandbox.gate },
          timeout: UPDATE_WAIT_MS,
        });

        expect(result.error).toBeUndefined();
        expect(result.status).toBe(0);
        expect(sandbox.state()).toEqual({
          version: "0.2.0",
          state: "running",
          time: expect.any(Number),
        });
        expect(sandbox.current()).toBe("stable/0.1.1");

        sandbox.open();

        expect(await sandbox.settle()).toMatchObject({ state: "done" });
        expect(sandbox.current()).toBe("stable/0.2.0");
      },
    );

    it("finishes the update after the process group of the hook gets a hangup", async () => {
      newerPlugin();

      const { status, pid } = await sandbox.runAsync({
        env: { BCCT_TEST_GATE: sandbox.gate },
        detached: true,
      });
      process.kill(-pid, "SIGHUP");
      sandbox.open();

      expect(status).toBe(0);
      expect(await sandbox.settle()).toMatchObject({ state: "done" });
      expect(sandbox.current()).toBe("stable/0.2.0");
    });

    it("starts one download when many hooks of a newer plugin fire together", async () => {
      newerPlugin();

      const calls = await Promise.all(
        Array.from({ length: PARALLEL_CALLS }, () =>
          sandbox.runAsync({ env: { BCCT_TEST_GATE: sandbox.gate } }),
        ),
      );
      sandbox.open();
      const state = await sandbox.settle();

      expect(calls.map(({ status }) => status)).toEqual(
        Array(PARALLEL_CALLS).fill(0),
      );
      expect(state).toMatchObject({ state: "done" });
      expect(sandbox.downloads()).toHaveLength(1);
      expect(sandbox.selfInstalls()).toHaveLength(1);
      expect(sandbox.runs()).toHaveLength(PARALLEL_CALLS);
    });

    it.each([
      ["0.2.0", "0.1.1"],
      ["0.10.0", "0.9.0"],
      ["1.0.0", "0.99.99"],
      ["0.2.0", "0.2.0-rc.1"],
      ["0.2.0-beta.1", "0.2.0-alpha.5"],
      ["0.2.0-beta.10", "0.2.0-beta.2"],
      ["0.2.0-alpha.1", "0.2.0-alpha"],
      ["0.2.0-alpha", "0.2.0-1"],
    ])(
      "starts the update when the plugin %s is newer than the binary %s",
      async (plugin, binary) => {
        sandbox.store(binary);
        sandbox.pluginVersion(plugin);
        sandbox.checksums([]);

        sandbox.run();

        expect(await sandbox.settle()).toEqual(failedWith("checksum", plugin));
      },
    );

    it.each([
      ["0.1.1", "0.1.1"],
      ["0.1.0", "0.1.1"],
      ["0.2.0-rc.1", "0.2.0"],
      ["0.2.0-beta.2", "0.2.0-beta.10"],
      ["0.2.0-alpha.9", "0.2.0-beta.1"],
      ["0.2.0-1", "0.2.0-alpha"],
      ["0.9.0", "0.10.0"],
      ["next", "0.1.1"],
      ["0.2", "0.1.1"],
    ])(
      "leaves the binary alone when the plugin %s is not newer than the binary %s",
      (plugin, binary) => {
        sandbox.store(binary);
        sandbox.pluginVersion(plugin);
        sandbox.published(plugin);

        const result = sandbox.run();

        expect(result.status).toBe(0);
        expect(sandbox.runs()).toEqual([`${binary} hook stop`]);
        expectUntouched();
      },
    );

    it("leaves the binary alone when the plugin has no checksums.txt", () => {
      sandbox.store("0.1.1");
      sandbox.pluginVersion("0.2.0");

      const result = sandbox.run();

      expect(result.status).toBe(0);
      expectUntouched();
    });

    it.each([
      ["no plugin.json", () => undefined],
      ["a plugin.json without version", () => sandbox.pluginVersion(undefined)],
      ["a plugin.json with an empty version", () => sandbox.pluginVersion("")],
    ])("leaves the binary alone when the plugin has %s", (_name, prepare) => {
      sandbox.store("0.1.1");
      sandbox.published("0.2.0");
      prepare();

      const result = sandbox.run();

      expect(result.status).toBe(0);
      expectUntouched();
    });

    it.each([
      ["no current file", () => rmSync(join(sandbox.bin, "current"))],
      [
        "an empty current file",
        () => writeFileSync(join(sandbox.bin, "current"), ""),
      ],
      [
        "a current file without its binary",
        () => writeFileSync(join(sandbox.bin, "current"), "stable/0.1.0\n"),
      ],
    ])("leaves the binary alone when the Store has %s", (_name, breakStore) => {
      newerPlugin();
      breakStore();

      const result = sandbox.run({ env: { BETTER_CC_TELEGRAM_BIN: "" } });

      expect(result.status).not.toBe(0);
      expectUntouched();
    });

    it("records the failed download and keeps the binary when offline", async () => {
      sandbox.store("0.1.1");
      sandbox.pluginVersion("0.2.0");
      sandbox.checksums([
        { version: "0.2.0", asset: ASSET, hash: "a".repeat(64) },
      ]);

      const result = sandbox.run();

      expect(result.status).toBe(0);
      expect(await sandbox.settle()).toEqual(failedWith("download"));
      expect(sandbox.downloads()).toHaveLength(1);
      expect(sandbox.selfInstalls()).toEqual([]);
      expect(sandbox.current()).toBe("stable/0.1.1");
    });

    it("records the hash mismatch and installs nothing when the download differs from checksums.txt", async () => {
      sandbox.store("0.1.1");
      sandbox.pluginVersion("0.2.0");
      sandbox.release("0.2.0");
      sandbox.checksums([
        { version: "0.2.0", asset: ASSET, hash: "f".repeat(64) },
      ]);

      sandbox.run();

      expect(await sandbox.settle()).toEqual(failedWith("hash"));
      expect(sandbox.downloads()).toHaveLength(1);
      expect(sandbox.selfInstalls()).toEqual([]);
      expect(sandbox.current()).toBe("stable/0.1.1");
    });

    it("records the missing checksum line without downloading", async () => {
      sandbox.store("0.1.1");
      sandbox.pluginVersion("0.2.0");
      sandbox.release("0.2.0");
      sandbox.checksums([
        { version: "0.2.0", asset: "bcct-linux-arm64", hash: "0".repeat(64) },
        { version: "0.1.9", asset: ASSET, hash: "0".repeat(64) },
      ]);

      sandbox.run();

      expect(await sandbox.settle()).toEqual(failedWith("checksum"));
      expect(sandbox.downloads()).toEqual([]);
    });

    it("records the failed self-install and keeps the binary", async () => {
      newerPlugin();

      sandbox.run({ env: { BCCT_TEST_SELF_INSTALL_EXIT: "1" } });

      expect(await sandbox.settle()).toEqual(failedWith("self-install"));
      expect(sandbox.selfInstalls()).toHaveLength(1);
      expect(sandbox.current()).toBe("stable/0.1.1");
    });

    it("records the kept version when the self-install exits with the kept code", async () => {
      newerPlugin();

      sandbox.run({ env: { BCCT_TEST_SELF_INSTALL_EXIT: "3" } });

      expect(await sandbox.settle()).toEqual({
        version: "0.2.0",
        state: "kept",
        time: expect.any(Number),
      });
      expect(sandbox.current()).toBe("stable/0.1.1");
    });

    it.each([
      ["FreeBSD", "x86_64"],
      ["Linux", "riscv64"],
    ])(
      "records the platform without a binary on %s %s and downloads nothing",
      async (system, machine) => {
        newerPlugin();

        sandbox.run({
          env: { BCCT_TEST_SYSTEM: system, BCCT_TEST_MACHINE: machine },
        });

        expect(await sandbox.settle()).toEqual(failedWith("platform"));
        expect(sandbox.downloads()).toEqual([]);
      },
    );

    it("waits an hour before trying again a version whose update failed", () => {
      const failed = {
        version: "0.2.0",
        state: "failed",
        reason: "download",
        time: 1,
      };
      newerPlugin();
      sandbox.writeState(failed, RETRY_MINUTES - 1);

      sandbox.run();

      expect(sandbox.state()).toEqual(failed);
      expect(sandbox.downloads()).toEqual([]);
    });

    it("tries again at the session start a version whose update failed a minute ago", async () => {
      newerPlugin();
      sandbox.writeState(
        { version: "0.2.0", state: "failed", reason: "download", time: 1 },
        1,
      );

      const result = sandbox.run({ args: ["hook", "session-start"] });

      expect(result.status).toBe(0);
      expect(await sandbox.settle()).toMatchObject({
        version: "0.2.0",
        state: "done",
      });
      expect(sandbox.downloads()).toHaveLength(1);
      expect(sandbox.runs()).toEqual(["0.1.1 hook session-start"]);
    });

    it("keeps the previous failure reason in the running record of a session start retry", async () => {
      newerPlugin();
      sandbox.writeState(
        { version: "0.2.0", state: "failed", reason: "download", time: 1 },
        1,
      );

      sandbox.run({
        args: ["hook", "session-start"],
        env: { BCCT_TEST_GATE: sandbox.gate },
      });

      expect(sandbox.state()).toEqual({
        version: "0.2.0",
        state: "running",
        reason: "download",
        time: expect.any(Number),
      });

      sandbox.open();

      expect(await sandbox.settle()).toEqual({
        version: "0.2.0",
        state: "done",
        time: expect.any(Number),
      });
    });

    it.each([
      [
        "a failure of another version",
        { version: "0.1.9", state: "failed", reason: "download", time: 1 },
      ],
      [
        "a failure with no reason",
        { version: "0.2.0", state: "failed", time: 1 },
      ],
      [
        "a run that never finished",
        { version: "0.2.0", state: "running", reason: "hash", time: 1 },
      ],
      ["no record", undefined],
    ])(
      "writes a running record with no reason at the session start after %s",
      async (_name, previous) => {
        newerPlugin();
        if (previous) {
          sandbox.writeState(previous, 1);
        }

        sandbox.run({
          args: ["hook", "session-start"],
          env: { BCCT_TEST_GATE: sandbox.gate },
        });

        expect(sandbox.state()).toEqual({
          version: "0.2.0",
          state: "running",
          time: expect.any(Number),
        });

        sandbox.open();
        await sandbox.settle();
      },
    );

    it("writes a running record with no reason when another call retries a failed version", async () => {
      newerPlugin();
      sandbox.writeState(
        { version: "0.2.0", state: "failed", reason: "download", time: 1 },
        RETRY_MINUTES + 1,
      );

      sandbox.run({ env: { BCCT_TEST_GATE: sandbox.gate } });

      expect(sandbox.state()).toEqual({
        version: "0.2.0",
        state: "running",
        time: expect.any(Number),
      });

      sandbox.open();
      await sandbox.settle();
    });

    it("starts one download and one self-install when many calls find a stale lock", async () => {
      newerPlugin();
      mkdirSync(sandbox.lock);
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES + 1);

      const calls = Array.from({ length: STALE_CALLS }, () =>
        sandbox.runAsync({ env: { BCCT_TEST_GATE: sandbox.gate } }),
      );
      await Promise.all(calls);
      sandbox.open();

      expect(await sandbox.settle()).toMatchObject({ state: "done" });
      expect(sandbox.downloads()).toHaveLength(1);
      expect(sandbox.selfInstalls()).toHaveLength(1);
    });

    it("verifies the download when the app folder path has a backslash", async () => {
      newerPlugin();
      const linked = join(sandbox.folder, "back\\slash");
      symlinkSync(sandbox.app, linked);

      sandbox.run({ env: { BETTER_CC_TELEGRAM_DIR: linked } });

      expect(await sandbox.settle()).toMatchObject({
        version: "0.2.0",
        state: "done",
      });
      expect(sandbox.current()).toBe("stable/0.2.0");
    });

    it.each([
      ["hook", "stop"],
      ["session-start", "hook"],
      ["health", "session-start"],
    ])("keeps the hour of wait for the arguments %s %s", (first, second) => {
      newerPlugin();
      sandbox.writeState(
        { version: "0.2.0", state: "failed", reason: "download", time: 1 },
        1,
      );

      sandbox.run({ args: [first, second] });

      expect(sandbox.state()).toMatchObject({ state: "failed" });
      expect(sandbox.downloads()).toEqual([]);
    });

    it("skips the update at the session start while another one holds the lock", () => {
      newerPlugin();
      mkdirSync(sandbox.lock);
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES - 1);

      const result = sandbox.run({ args: ["hook", "session-start"] });
      rmSync(sandbox.lock, { recursive: true });

      expect(result.status).toBe(0);
      expectUntouched();
    });

    it.each([
      ["an hour after the failure", "0.2.0", "failed", RETRY_MINUTES + 1],
      ["right after a failure of another version", "0.1.9", "failed", 0],
      ["right after a run that never finished", "0.2.0", "running", 0],
    ])("tries again %s", async (_name, version, state, minutesAgo) => {
      newerPlugin();
      sandbox.writeState(
        { version, state, reason: "download", time: 1 },
        minutesAgo,
      );

      sandbox.run();

      expect(await sandbox.settle()).toMatchObject({
        version: "0.2.0",
        state: "done",
      });
      expect(sandbox.downloads()).toHaveLength(1);
    });

    it("skips the update while another one holds the lock", () => {
      newerPlugin();
      mkdirSync(sandbox.lock);
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES - 1);

      const result = sandbox.run();
      const runs = sandbox.runs();
      rmSync(sandbox.lock, { recursive: true });

      expect(result.status).toBe(0);
      expect(runs).toEqual(["0.1.1 hook stop"]);
      expectUntouched();
    });

    it("takes over a lock left for more than ten minutes", async () => {
      newerPlugin();
      mkdirSync(sandbox.lock);
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES + 1);

      sandbox.run();

      expect(await sandbox.settle()).toMatchObject({ state: "done" });
      expect(sandbox.downloads()).toHaveLength(1);
    });

    it("takes over a stale lock when a killed takeover left its guard behind", async () => {
      newerPlugin();
      mkdirSync(sandbox.lock);
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES + 1);
      mkdirSync(guardOfWindow(-2));
      pinClock();

      sandbox.run({ env: PINNED });

      expect(await sandbox.settle()).toMatchObject({ state: "done" });
      expect(sandbox.downloads()).toHaveLength(1);
    });

    it("starts one download and one self-install when many calls find a stale lock and guards of older windows", async () => {
      newerPlugin();
      mkdirSync(sandbox.lock);
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES + 1);
      mkdirSync(guardOfWindow(-2));
      mkdirSync(guardOfWindow(-3));
      pinClock();

      const calls = Array.from({ length: STALE_CALLS }, () =>
        sandbox.runAsync({ env: { ...PINNED, BCCT_TEST_GATE: sandbox.gate } }),
      );
      await Promise.all(calls);
      sandbox.open();

      expect(await sandbox.settle()).toMatchObject({ state: "done" });
      expect(sandbox.downloads()).toHaveLength(1);
      expect(sandbox.selfInstalls()).toHaveLength(1);
    });

    it("skips a stale lock while the guard of the previous window is held", () => {
      newerPlugin();
      mkdirSync(sandbox.lock);
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES + 1);
      mkdirSync(guardOfWindow(-1));
      pinClock();

      const result = sandbox.run({ env: PINNED });
      const runs = sandbox.runs();
      rmSync(sandbox.lock, { recursive: true });

      expect(result.status).toBe(0);
      expect(runs).toEqual(["0.1.1 hook stop"]);
      expectUntouched();
      expect(existsSync(guardOfWindow(0))).toBe(false);
    });

    it("skips a stale lock while a recent takeover holds its guard", () => {
      newerPlugin();
      mkdirSync(sandbox.lock);
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES + 1);
      mkdirSync(guardOfWindow(0));
      pinClock();

      const result = sandbox.run({ env: PINNED });
      const runs = sandbox.runs();
      rmSync(sandbox.lock, { recursive: true });

      expect(result.status).toBe(0);
      expect(runs).toEqual(["0.1.1 hook stop"]);
      expectUntouched();
    });

    it("lets only one of two calls across a window boundary take over a stale lock", async () => {
      newerPlugin();
      mkdirSync(sandbox.lock);
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES + 1);
      pinClock();

      const calls = [
        sandbox.runAsync({
          env: {
            BCCT_TEST_EPOCH: String(BOUNDARY),
            BCCT_TEST_FIND_PAUSE: "1",
            BCCT_TEST_GATE: sandbox.gate,
          },
        }),
        sandbox.runAsync({
          env: {
            BCCT_TEST_EPOCH: String(BOUNDARY - 1),
            BCCT_TEST_DATE_PAUSE: "0.3",
            BCCT_TEST_FIND_PAUSE: "1",
            BCCT_TEST_GATE: sandbox.gate,
          },
        }),
      ];
      await Promise.all(calls);
      sandbox.open();

      expect(await sandbox.settle()).toMatchObject({ state: "done" });
      expect(sandbox.downloads()).toHaveLength(1);
      expect(sandbox.selfInstalls()).toHaveLength(1);
    });

    it("downloads from the release root without its trailing slash", async () => {
      newerPlugin();

      sandbox.run({
        env: { BETTER_CC_TELEGRAM_RELEASES_ROOT: `${sandbox.releasesUrl}/` },
      });

      expect(await sandbox.settle()).toMatchObject({ state: "done" });
      expect(sandbox.downloads()[0]).toContain(
        `${sandbox.releasesUrl}/v0.2.0/${ASSET} `,
      );
    });

    it("updates a Windows Store, whose binary is bcct.exe, from the .exe asset", async () => {
      sandbox.store("0.1.1", { binaryName: "bcct.exe" });
      sandbox.pluginVersion("0.2.0");
      const hash = sandbox.published("0.2.0", "bcct-win32-x64.exe");

      sandbox.run({ env: { BCCT_TEST_SYSTEM: "MINGW64_NT-10.0-26100" } });

      expect(await sandbox.settle()).toMatchObject({ state: "done" });
      const downloaded = join(sandbox.lock, "bcct-win32-x64.exe");
      expect(sandbox.selfInstalls()).toEqual([
        `0.2.0 ${downloaded} self-install ${downloaded} --sha256 ${hash} --from release --if-active 0.1.1`,
      ]);
    });

    it("fails the download of a wget transfer that outlasts the download deadline", async () => {
      newerPlugin();
      sandbox.tool(
        "wget",
        [
          'printf \'%s\\n\' "$*" >> "$BCCT_TEST_LOG/downloads"',
          "trap 'kill $pending 2>/dev/null; exit 143' TERM",
          "/bin/sleep 3 &",
          "pending=$!",
          'wait "$pending"',
          FAKE_WGET,
        ].join("\n"),
      );
      sandbox.tool(
        "timeout",
        [
          'printf \'%s\\n\' "$1" >> "$BCCT_TEST_LOG/deadlines"',
          "shift",
          'exec /usr/bin/timeout 0.3 "$@"',
        ].join("\n"),
      );

      sandbox.run({
        env: {
          PATH: sandbox.toolboxWith(["sha256sum"], ["wget", "timeout"]),
          BCCT_TEST_LOG: sandbox.log,
        },
      });

      expect(await sandbox.settle()).toEqual(failedWith("download"));
      expect(sandbox.deadlines()).toEqual([String(DOWNLOAD_SECONDS)]);
      expect(sandbox.downloads()).toEqual([wgetArguments()]);
      expect(sandbox.selfInstalls()).toEqual([]);
    });

    it("keeps the lock of a worker that took over while the first one finishes", async () => {
      newerPlugin();
      const takeoverGate = `${sandbox.gate}.takeover`;

      sandbox.run({ env: { BCCT_TEST_GATE: sandbox.gate } });
      await waitUntil(() => sandbox.downloads().length === 1);
      const firstOwner = readFileSync(join(sandbox.lock, "owner"), "utf8");
      sandbox.age(sandbox.lock, LOCK_STALE_MINUTES + 1);
      sandbox.run({ env: { BCCT_TEST_GATE: takeoverGate } });
      await waitUntil(() => sandbox.downloads().length === 2);
      const secondOwner = readFileSync(join(sandbox.lock, "owner"), "utf8");

      sandbox.open();
      await waitUntil(() => sandbox.workerPids().length === 1);
      await waitUntil(() => !isAlive(sandbox.workerPids()[0]));

      expect(secondOwner).not.toBe(firstOwner);
      expect(readFileSync(join(sandbox.lock, "owner"), "utf8")).toBe(
        secondOwner,
      );

      writeFileSync(takeoverGate, "");

      expect(await sandbox.settle()).toMatchObject({ state: "done" });
      expect(sandbox.selfInstalls()).toHaveLength(2);
    });

    it.each(PLATFORM_CASES)(
      "downloads the asset of %s on %s as %s",
      async (system, machine, asset) => {
        sandbox.store("0.1.1");
        sandbox.pluginVersion("0.2.0");
        sandbox.checksums([{ version: "0.2.0", asset, hash: "a".repeat(64) }]);

        sandbox.run({
          env: { BCCT_TEST_SYSTEM: system, BCCT_TEST_MACHINE: machine },
        });

        expect(await sandbox.settle()).toEqual(failedWith("download"));
        expect(sandbox.downloads()[0]).toContain(`/v0.2.0/${asset} `);
      },
    );

    describe("with only some tools on the PATH", () => {
      it.each([
        ["wget", "sha256sum"],
        ["curl", "shasum"],
        ["curl", "openssl"],
      ])("installs through %s and %s", async (downloader, digest) => {
        newerPlugin();

        sandbox.run({
          env: {
            PATH: sandbox.toolboxWith([digest], [downloader]),
            BCCT_TEST_LOG: sandbox.log,
          },
        });

        expect(await sandbox.settle()).toMatchObject({ state: "done" });
        expect(sandbox.downloads()).toHaveLength(1);
        expect(sandbox.current()).toBe("stable/0.2.0");
      });

      it("downloads through wget with one try and the download deadline", async () => {
        newerPlugin();

        sandbox.run({
          env: {
            PATH: sandbox.toolboxWith(["sha256sum"], ["wget"]),
            BCCT_TEST_LOG: sandbox.log,
          },
        });

        expect(await sandbox.settle()).toMatchObject({ state: "done" });
        expect(sandbox.downloads()).toEqual([wgetArguments()]);
      });

      it("records the missing downloader when there is neither curl nor wget", async () => {
        newerPlugin();

        sandbox.run({ env: { PATH: sandbox.toolboxWith(["sha256sum"]) } });

        expect(await sandbox.settle()).toEqual(failedWith("downloader"));
        expect(sandbox.selfInstalls()).toEqual([]);
      });

      it("records the missing hash tool and installs nothing", async () => {
        newerPlugin();

        sandbox.run({ env: { PATH: sandbox.toolboxWith([], ["curl"]) } });

        expect(await sandbox.settle()).toEqual(failedWith("sha256-tool"));
        expect(sandbox.selfInstalls()).toEqual([]);
        expect(sandbox.current()).toBe("stable/0.1.1");
      });
    });
  },
);

describe("the bcct launcher › binary update sources", () => {
  const launcher = readFileSync(LAUNCHER, "utf8");

  it("maps Linux, macOS and their machines with the lines of install.sh", () => {
    const installLines = readFileSync(INSTALL_SH, "utf8")
      .split("\n")
      .filter((line) => MAPPING_LINE.test(line))
      .map((line) => line.trim());
    const launcherLines = launcher.split("\n").map((line) => line.trim());

    expect(installLines).toHaveLength(4);
    expect(launcherLines).toEqual(expect.arrayContaining(installLines));
  });

  it("covers every npm platform in the asset cases", () => {
    const platforms = PLATFORM_CASES.map(([, , asset]) =>
      asset.replace(/^bcct-/u, "").replace(/\.exe$/u, ""),
    );

    expect([...new Set(platforms)].toSorted()).toEqual(PLATFORMS.toSorted());
  });

  it("names the repository of the shim and the release root of bcct update", () => {
    const rootEnv = /RELEASES_ROOT_ENV: &str = "(\w+)"/u.exec(
      readFileSync(UPDATE_RS, "utf8"),
    )?.[1];

    expect(rootEnv).toBe("BETTER_CC_TELEGRAM_RELEASES_ROOT");
    expect(launcher).toContain(`REPOSITORY="${REPOSITORY}"\n`);
    expect(launcher).toContain(
      `releases="\${${rootEnv}:-https://github.com/$REPOSITORY/releases/download}"\n`,
    );
  });

  it("names the timeouts and the hook words of the binary", () => {
    const update = readFileSync(UPDATE_RS, "utf8");
    const seconds = (name) =>
      new RegExp(
        `${name}: Duration = Duration::from_secs\\((\\d+)\\)`,
        "u",
      ).exec(update)?.[1];
    const word = (source, name) =>
      new RegExp(`${name}: &str = "([\\w-]+)"`, "u").exec(
        readFileSync(source, "utf8"),
      )?.[1];

    expect(seconds("CONNECT_TIMEOUT")).toBeDefined();
    expect(seconds("BODY_TIMEOUT")).toBeDefined();
    expect(word(HOOK_RS, "HOOK_COMMAND")).toBeDefined();
    expect(word(LIB_RS, "SESSION_START")).toBeDefined();
    expect(launcher).toContain(
      `CONNECT_SECONDS=${seconds("CONNECT_TIMEOUT")}\n`,
    );
    expect(launcher).toContain(`DOWNLOAD_SECONDS=${seconds("BODY_TIMEOUT")}\n`);
    expect(launcher).toContain(
      `HOOK_COMMAND=${word(HOOK_RS, "HOOK_COMMAND")}\n`,
    );
    expect(launcher).toContain(
      `SESSION_START=${word(LIB_RS, "SESSION_START")}\n`,
    );
  });
});
