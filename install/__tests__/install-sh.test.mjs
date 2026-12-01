import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { PACKAGE, REPOSITORY } from "../../npm/shim/shim.constants.mjs";
import {
  FAKE_BINARY,
  releaseFixture,
  sha256,
} from "./support/release-fixture.mjs";

const SCRIPT = join(import.meta.dirname, "..", "install.sh");
const ASSET = "bcct-linux-x64";
const TOOL_TIMEOUT = 30_000;

const hasUtilLinuxScript =
  spawnSync("script", ["--version"], { encoding: "utf8" }).stdout?.includes(
    "util-linux",
  ) ?? false;

let fixture;

beforeEach(() => {
  fixture = releaseFixture();
});

afterEach(() => {
  fixture.remove();
});

function environment(env = {}, { system = "Linux", machine = "x86_64" } = {}) {
  fixture.file(
    "bin/uname",
    `#!/bin/sh\ncase "$1" in -s) echo ${system} ;; -m) echo ${machine} ;; esac\n`,
    0o755,
  );

  return {
    PATH: `${join(fixture.folder, "bin")}:${process.env.PATH}`,
    HOME: join(fixture.folder, "home"),
    TMPDIR: fixture.temporary,
    BCCT_INSTALL_REGISTRY: fixture.registryUrl,
    BCCT_INSTALL_RELEASES: fixture.releasesUrl,
    BCCT_CALLS: fixture.calls,
    LANG: "en_US.UTF-8",
    ...env,
  };
}

function install(args = [], { env = {}, system, machine } = {}) {
  const result = spawnSync("sh", [SCRIPT, ...args], {
    encoding: "utf8",
    env: environment(env, { system, machine }),
  });

  return {
    ...result,
    calls: fixture.readCalls(),
    temporary: readdirSync(fixture.temporary),
  };
}

describe("install.sh", { timeout: TOOL_TIMEOUT }, () => {
  it("names the npm package and the repository of the shim", () => {
    const script = readFileSync(SCRIPT, "utf8");

    expect(script).toContain(`PACKAGE="${PACKAGE}"`);
    expect(script).toContain(`REPOSITORY="${REPOSITORY}"`);
  });

  it("installs the version of the latest tag, checked against checksums.txt, then runs the setup", () => {
    fixture.registry({ latest: "0.1.0-beta.2", beta: "0.1.0-beta.2" });
    fixture.release("0.1.0-beta.2", { asset: ASSET });

    const { status, calls, temporary } = install();

    expect(status).toBe(0);
    expect(temporary).toEqual([]);
    expect(calls).toHaveLength(2);
    expect(calls[0]).toMatch(
      new RegExp(
        `^self-install \\S+/bcct --sha256 ${sha256(FAKE_BINARY)} --from release$`,
        "u",
      ),
    );
    expect(calls[1]).toBe("setup");
  });

  it("installs the version of the tag given as argument", () => {
    fixture.registry({ latest: "0.1.0-beta.2", alpha: "0.1.0-alpha.3" });
    fixture.release("0.1.0-alpha.3", { asset: ASSET });

    const { status, calls } = install(["alpha"]);

    expect(status).toBe(0);
    expect(calls.at(-1)).toBe("setup");
  });

  it("installs an exact version without asking npm for the tags", () => {
    fixture.release("0.1.0-beta.1", { asset: ASSET });

    const { status, calls } = install(["0.1.0-beta.1"]);

    expect(status).toBe(0);
    expect(calls).toHaveLength(2);
  });

  it.each([
    ["Linux", "aarch64", "bcct-linux-arm64"],
    ["Darwin", "arm64", "bcct-darwin-arm64"],
    ["Darwin", "x86_64", "bcct-darwin-x64"],
  ])(
    "takes the binary of %s on %s from the Release",
    (system, machine, asset) => {
      fixture.release("0.2.0", { asset });

      const { status } = install(["0.2.0"], { system, machine });

      expect(status).toBe(0);
    },
  );

  it("installs nothing when the binary does not match checksums.txt", () => {
    fixture.release("0.2.0", { asset: ASSET, hash: "f".repeat(64) });

    const { status, stderr, calls, temporary } = install(["0.2.0"]);

    expect(status).toBe(1);
    expect(calls).toEqual([]);
    expect(temporary).toEqual([]);
    expect(stderr).toBe(
      `✗ bcct-linux-x64 does not match the hash in checksums.txt (expected ${"f".repeat(64)}, got ${sha256(FAKE_BINARY)}); nothing was installed.\n`,
    );
  });

  it("names the asset when checksums.txt has no hash for it", () => {
    fixture.release("0.2.0", { asset: "bcct-linux-arm64" });

    const { status, stderr, calls, temporary } = install(["0.2.0"]);

    expect(status).toBe(1);
    expect(calls).toEqual([]);
    expect(temporary).toEqual([]);
    expect(stderr).toBe(
      "✗ The checksums.txt of v0.2.0 has no hash for bcct-linux-x64.\n",
    );
  });

  it("names the tag npm does not have", () => {
    fixture.registry({ latest: "0.2.0" });

    const { status, stderr } = install(["rc"]);

    expect(status).toBe(1);
    expect(stderr).toBe(
      "✗ npm has no rc tag for @pedromondek/better-claude-code-telegram.\n",
    );
  });

  it("names the Release it could not download from", () => {
    const { status, stderr, temporary } = install(["9.9.9"]);

    expect(status).toBe(1);
    expect(temporary).toEqual([]);
    expect(stderr).toBe(
      `✗ Could not download ${fixture.releasesUrl}/v9.9.9/checksums.txt.\n`,
    );
  });

  it("points Windows and other systems to their way to install", () => {
    const { status, stderr } = install(["0.2.0"], { system: "FreeBSD" });

    expect(status).toBe(1);
    expect(stderr).toBe(
      "✗ bcct has no binary for FreeBSD x86_64. On Windows, run install.ps1 in PowerShell.\n",
    );
  });

  it("stops before the setup when the self-install fails, with its exit code", () => {
    fixture.release("0.2.0", { asset: ASSET });

    const { status, calls, temporary } = install(["0.2.0"], {
      env: { BCCT_EXIT: "4" },
    });

    expect(status).toBe(4);
    expect(calls).toHaveLength(1);
    expect(temporary).toEqual([]);
  });

  it("speaks Brazilian Portuguese when the system language is pt-BR", () => {
    fixture.release("0.2.0", { asset: ASSET, hash: "f".repeat(64) });

    const { stderr } = install(["0.2.0"], { env: { LANG: "pt_BR.UTF-8" } });

    expect(stderr).toBe(
      `✗ bcct-linux-x64 não bate com o hash do checksums.txt (esperado ${"f".repeat(64)}, veio ${sha256(FAKE_BINARY)}); nada foi instalado.\n`,
    );
  });

  it.each([
    ["SIGHUP", 129],
    ["SIGINT", 130],
    ["SIGTERM", 143],
  ])(
    "removes the temporary folder and exits on %s with code %i when interrupted during the setup",
    async (signal, code) => {
      fixture.release("0.2.0", { asset: ASSET });

      const release = join(fixture.folder, "release-setup");
      const child = spawn("sh", ["-s", "0.2.0"], {
        detached: true,
        env: environment({ BCCT_SETUP_RELEASE: release }),
      });

      child.stdin.end(readFileSync(SCRIPT));
      child.stdout.on("data", (chunk) => {
        if (String(chunk).includes("setup-started")) {
          process.kill(-child.pid, signal);
          writeFileSync(release, "");
        }
      });

      const [status] = await once(child, "close");

      expect(status).toBe(code);
      expect(readdirSync(fixture.temporary)).toEqual([]);
    },
  );

  describe.skipIf(!hasUtilLinuxScript)("terminal of the setup", () => {
    it("gives the setup the stdin of sh when there is no terminal", () => {
      fixture.release("0.2.0", { asset: ASSET });

      const { status } = spawnSync("setsid", ["-w", "sh", SCRIPT, "0.2.0"], {
        encoding: "utf8",
        env: environment({ BCCT_STDIN: fixture.stdin }),
      });

      expect(status).toBe(0);
      expect(readFileSync(fixture.stdin, "utf8")).toBe("notty\n");
    });

    it("gives the setup the terminal when the script comes through a pipe", () => {
      fixture.release("0.2.0", { asset: ASSET });

      const { status } = spawnSync(
        "script",
        ["-qec", `cat '${SCRIPT}' | sh -s 0.2.0`, "/dev/null"],
        {
          encoding: "utf8",
          env: environment({ BCCT_STDIN: fixture.stdin }),
        },
      );

      expect(status).toBe(0);
      expect(readFileSync(fixture.stdin, "utf8")).toBe("tty\n");
    });
  });
});
