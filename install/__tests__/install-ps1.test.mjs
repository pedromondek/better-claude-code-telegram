import { spawnSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";

import { PACKAGE, REPOSITORY } from "../../npm/shim/shim.constants.mjs";
import {
  FAKE_BINARY,
  powershellPath,
  releaseFixture,
  sha256,
} from "./support/release-fixture.mjs";

const SCRIPT = join(import.meta.dirname, "..", "install.ps1");
const ASSET = "bcct-win32-x64.exe";
const TOOL_TIMEOUT = 30_000;

let pwsh;
let fixture;

beforeAll(() => {
  pwsh = powershellPath();
});

beforeEach(() => {
  fixture = releaseFixture();
});

afterEach(() => {
  fixture.remove();
});

function install(args = [], { env = {}, architecture = "AMD64" } = {}) {
  const result = spawnSync(
    pwsh,
    ["-NoLogo", "-NoProfile", "-NonInteractive", "-File", SCRIPT, ...args],
    {
      encoding: "utf8",
      env: {
        PATH: process.env.PATH,
        HOME: join(fixture.folder, "home"),
        TMPDIR: fixture.temporary,
        PROCESSOR_ARCHITECTURE: architecture,
        BCCT_INSTALL_REGISTRY: fixture.registryUrl,
        BCCT_INSTALL_RELEASES: fixture.releasesUrl,
        BCCT_CALLS: fixture.calls,
        LANG: "en_US.UTF-8",
        ...env,
      },
    },
  );

  return {
    ...result,
    calls: fixture.readCalls(),
    temporary: readdirSync(fixture.temporary),
  };
}

describe("install.ps1", { timeout: TOOL_TIMEOUT }, () => {
  it("names the npm package and the repository of the shim", () => {
    const script = readFileSync(SCRIPT, "utf8");

    expect(script).toContain(`$Package = '${PACKAGE}'`);
    expect(script).toContain(`$Repository = '${REPOSITORY}'`);
  });

  it("keeps the script in ASCII, which Windows PowerShell 5.1 reads from a Release asset without mangling", () => {
    const outsideAscii = [...readFileSync(SCRIPT, "utf8")].filter(
      (character) =>
        !["\t", "\n", "\r"].includes(character) &&
        (character < " " || character > "~"),
    );

    expect(outsideAscii).toEqual([]);
  });

  it("installs the version of the latest tag, checked against checksums.txt, then runs the setup", () => {
    fixture.registry({ latest: "0.1.0-beta.2", beta: "0.1.0-beta.2" });
    fixture.release("0.1.0-beta.2", { asset: ASSET });

    const { status, calls, stderr, temporary } = install();

    expect(stderr).toBe("");
    expect(status).toBe(0);
    expect(temporary).toEqual([]);
    expect(calls).toHaveLength(2);
    expect(calls[0]).toMatch(
      new RegExp(
        `^self-install \\S+bcct\\.exe --sha256 ${sha256(FAKE_BINARY)} --from release$`,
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

  it("takes the arm64 binary on Windows on Arm", () => {
    fixture.release("0.2.0", { asset: "bcct-win32-arm64.exe" });

    const { status } = install(["0.2.0"], { architecture: "ARM64" });

    expect(status).toBe(0);
  });

  it("installs nothing when the binary does not match checksums.txt", () => {
    fixture.release("0.2.0", { asset: ASSET, hash: "f".repeat(64) });

    const { status, stderr, calls, temporary } = install(["0.2.0"]);

    expect(status).toBe(1);
    expect(calls).toEqual([]);
    expect(temporary).toEqual([]);
    expect(stderr).toBe(
      `✗ bcct-win32-x64.exe does not match the hash in checksums.txt (expected ${"f".repeat(64)}, got ${sha256(FAKE_BINARY)}); nothing was installed.\n`,
    );
  });

  it("names the asset when checksums.txt has no hash for it", () => {
    fixture.release("0.2.0", { asset: "bcct-win32-arm64.exe" });

    const { status, stderr, calls } = install(["0.2.0"]);

    expect(status).toBe(1);
    expect(calls).toEqual([]);
    expect(stderr).toBe(
      "✗ The checksums.txt of v0.2.0 has no hash for bcct-win32-x64.exe.\n",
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
    const { status, stderr } = install(["9.9.9"]);

    expect(status).toBe(1);
    expect(stderr).toBe(
      `✗ Could not download ${fixture.releasesUrl}/v9.9.9/checksums.txt.\n`,
    );
  });

  it("names the processor that has no binary", () => {
    const { status, stderr } = install(["0.2.0"], { architecture: "x86" });

    expect(status).toBe(1);
    expect(stderr).toBe("✗ bcct has no binary for Windows on x86.\n");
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
      `✗ bcct-win32-x64.exe não bate com o hash do checksums.txt (esperado ${"f".repeat(64)}, veio ${sha256(FAKE_BINARY)}); nada foi instalado.\n`,
    );
  });
});
