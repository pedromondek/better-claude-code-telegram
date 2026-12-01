import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { describe, expect, it } from "vitest";

import { COMMAND } from "../../npm/shim/shim.constants.mjs";
import { platformOf, releaseUrl } from "../../npm/shim/shim.mjs";
import { SHIM_SOURCES } from "../release-npm.mjs";
import {
  ORIGINS,
  SMOKE_LOG_VARIABLE,
  SMOKE_VERSION,
  run,
  runSmoke,
} from "../shim-node-smoke.mjs";

const ROOT = join(import.meta.dirname, "..", "..");
const ENTRY_SUFFIX = `/bin/${COMMAND}.mjs`;
const PRELOAD_FLAG = "--import";
const SMOKE_PLATFORM = platformOf("linux", "x64");

function entryOf(args) {
  return args.find((arg) => arg.endsWith(ENTRY_SUFFIX));
}

function hashOf(args) {
  const checksums = readFileSync(
    join(dirname(entryOf(args)), "..", "checksums.txt"),
    "utf8",
  );

  return checksums.trim().split(" ")[2];
}

function selfInstallLine(args, origin) {
  return `self-install x --sha256 ${hashOf(args)} --from ${origin}`;
}

function fakeSpawn({
  status = 0,
  stderr = "",
  error = undefined,
  lines = [],
  inspect = () => {},
} = {}) {
  const calls = [];

  return {
    calls,
    spawn: (node, args, options) => {
      calls.push({ node, args, options });
      inspect(args, options);

      const written = typeof lines === "function" ? lines(args) : lines;

      for (const line of written) {
        appendFileSync(options.env[SMOKE_LOG_VARIABLE], `${line}\n`);
      }

      return { status, stderr, error };
    },
  };
}

function mjsUrlOf(args) {
  return args[args.indexOf(PRELOAD_FLAG) + 1];
}

describe("shim node smoke › from npm", () => {
  it("runs the shim entry point, which installs and runs bcct", () => {
    expect(runSmoke({ root: ROOT })).toEqual([]);
  });

  it("runs the installed entry point with the given Node and the health command", () => {
    const fake = fakeSpawn();

    runSmoke({ root: ROOT, node: "/opt/node20/bin/node", spawn: fake.spawn });

    expect(fake.calls).toHaveLength(1);
    expect(fake.calls[0].node).toBe("/opt/node20/bin/node");
    expect(fake.calls[0].args[0]).toMatch(
      /node_modules\/@pedromondek\/better-claude-code-telegram\/bin\/better-claude-code-telegram\.mjs$/u,
    );
    expect(fake.calls[0].args.slice(1)).toEqual(["health"]);
  });

  it("installs the files release:npm publishes for the shim, beside the platform package", () => {
    const seen = [];
    const fake = fakeSpawn({
      inspect: (args) => {
        const shimDir = join(dirname(entryOf(args)), "..");

        seen.push(
          ...SHIM_SOURCES.map(([file]) => existsSync(join(shimDir, file))),
          existsSync(
            join(
              shimDir,
              "..",
              "..",
              ...SMOKE_PLATFORM.packageName.split("/"),
              "bin",
              SMOKE_PLATFORM.binary,
            ),
          ),
        );
      },
    });

    runSmoke({ root: ROOT, platform: "linux", arch: "x64", spawn: fake.spawn });

    expect(seen).toEqual([...SHIM_SOURCES.map(() => true), true]);
  });

  it("names the exit code and the error output when the shim fails", () => {
    const fake = fakeSpawn({ status: 1, stderr: "SyntaxError: boom\n" });

    expect(runSmoke({ root: ROOT, spawn: fake.spawn })).toEqual([
      "the shim exited with 1: SyntaxError: boom",
    ]);
  });

  it("throws the spawn error when Node cannot start", () => {
    const fake = fakeSpawn({ error: new Error("spawn ENOENT") });

    expect(() => runSmoke({ root: ROOT, spawn: fake.spawn })).toThrow(
      "spawn ENOENT",
    );
  });

  it("names an empty call list when bcct never runs", () => {
    const fake = fakeSpawn();

    expect(runSmoke({ root: ROOT, spawn: fake.spawn })).toEqual([
      'bcct got [], not the self-install from npm followed by "health"',
    ]);
  });

  it("names the calls bcct got when they are not the self-install and the command", () => {
    const fake = fakeSpawn({ lines: ["health"] });

    expect(runSmoke({ root: ROOT, spawn: fake.spawn })).toEqual([
      'bcct got ["health"], not the self-install from npm followed by "health"',
    ]);
  });

  it("refuses a self-install that says it came from the release", () => {
    const fake = fakeSpawn({
      lines: (args) => [selfInstallLine(args, "release"), "health"],
    });

    expect(runSmoke({ root: ROOT, spawn: fake.spawn })).toHaveLength(1);
  });

  it("refuses a call after the command", () => {
    const fake = fakeSpawn({
      lines: (args) => [selfInstallLine(args, "npm"), "health", "health"],
    });

    expect(runSmoke({ root: ROOT, spawn: fake.spawn })).toHaveLength(1);
  });

  it("refuses a self-install with another hash", () => {
    const fake = fakeSpawn({
      lines: () => [
        `self-install x --sha256 ${"0".repeat(64)} --from npm`,
        "health",
      ],
    });

    expect(runSmoke({ root: ROOT, spawn: fake.spawn })).toHaveLength(1);
  });

  it("accepts the self-install from npm followed by the command and nothing else", () => {
    const fake = fakeSpawn({
      lines: (args) => [selfInstallLine(args, "npm"), "health"],
    });

    expect(runSmoke({ root: ROOT, spawn: fake.spawn })).toEqual([]);
  });

  it("refuses a platform whose fake binary would need an executable format", () => {
    expect(() =>
      runSmoke({ root: ROOT, platform: "win32", arch: "x64" }),
    ).toThrow("the smoke runs on Linux or macOS, not win32-x64");
  });

  it("refuses a platform with no bcct package", () => {
    expect(() =>
      runSmoke({ root: ROOT, platform: "freebsd", arch: "x64" }),
    ).toThrow("the smoke runs on Linux or macOS, not freebsd-x64");
  });
});

describe("shim node smoke › from the release", () => {
  it("runs the shim, without the platform package, so it downloads the binary of the release", () => {
    expect(runSmoke({ root: ROOT, origin: "release" })).toEqual([]);
  });

  it("runs the entry point with a preload and the download flag before the command", () => {
    const seen = [];
    const fake = fakeSpawn({
      inspect: (args) => {
        const shimDir = join(dirname(entryOf(args)), "..");

        seen.push(
          existsSync(
            join(shimDir, "..", "..", ...SMOKE_PLATFORM.packageName.split("/")),
          ),
        );
      },
    });

    runSmoke({
      root: ROOT,
      origin: "release",
      node: "/opt/node20/bin/node",
      platform: "linux",
      arch: "x64",
      spawn: fake.spawn,
    });

    const [{ node, args }] = fake.calls;

    expect(node).toBe("/opt/node20/bin/node");
    expect(args.slice(0, 2)).toEqual([PRELOAD_FLAG, mjsUrlOf(args)]);
    expect(mjsUrlOf(args)).toMatch(/^file:\/\/\/.+\.mjs$/u);
    expect(args.slice(2)).toEqual([
      entryOf(args),
      "--download-binary",
      "health",
    ]);
    expect(seen).toEqual([false]);
  });

  it("serves the fake binary only for the release url of the smoke version", () => {
    const answers = [];
    const fake = fakeSpawn({
      inspect: (args) => {
        const probe = (url) =>
          spawnSync(
            process.execPath,
            [
              PRELOAD_FLAG,
              mjsUrlOf(args),
              "-e",
              `fetch(${JSON.stringify(url)}).then(async (response) => {
                const bytes = response.ok ? Buffer.from(await response.arrayBuffer()) : Buffer.alloc(0);
                process.stdout.write(JSON.stringify({ ok: response.ok, status: response.status, hash: require("node:crypto").createHash("sha256").update(bytes).digest("hex") }));
              });`,
            ],
            { encoding: "utf8" },
          ).stdout;

        answers.push(
          JSON.parse(probe(releaseUrl(SMOKE_VERSION, SMOKE_PLATFORM.asset))),
          JSON.parse(probe(releaseUrl("9.9.9", SMOKE_PLATFORM.asset))),
          JSON.parse(probe(releaseUrl(SMOKE_VERSION, "bcct-other"))),
        );
        answers.push(hashOf(args));
      },
    });

    runSmoke({
      root: ROOT,
      origin: "release",
      platform: "linux",
      arch: "x64",
      spawn: fake.spawn,
    });

    const empty = createHash("sha256").update(Buffer.alloc(0)).digest("hex");

    expect(answers[0]).toEqual({ ok: true, status: 200, hash: answers[3] });
    expect(answers[0].hash).not.toBe(empty);
    expect(answers[1]).toEqual({ ok: false, status: 404, hash: empty });
    expect(answers[2]).toEqual({ ok: false, status: 404, hash: empty });
  });

  it("names the calls bcct got when the self-install does not say it came from the release", () => {
    const fake = fakeSpawn({
      lines: (args) => [selfInstallLine(args, "npm"), "health"],
    });

    expect(
      runSmoke({ root: ROOT, origin: "release", spawn: fake.spawn }),
    ).toHaveLength(1);
    expect(
      runSmoke({ root: ROOT, origin: "release", spawn: fake.spawn })[0],
    ).toContain('not the self-install from release followed by "health"');
  });

  it("accepts the self-install from the release followed by the command", () => {
    const fake = fakeSpawn({
      lines: (args) => [selfInstallLine(args, "release"), "health"],
    });

    expect(
      runSmoke({ root: ROOT, origin: "release", spawn: fake.spawn }),
    ).toEqual([]);
  });
});

describe("shim node smoke › run", () => {
  function runWith(smoke) {
    const out = [];
    const err = [];
    const code = run({
      root: ROOT,
      out: (line) => out.push(line),
      err: (line) => err.push(line),
      smoke,
    });

    return { code, out, err };
  }

  it("smokes the shim from every origin and prints the success line with exit 0", () => {
    const origins = [];
    const { code, out, err } = runWith(({ origin }) => {
      origins.push(origin);

      return [];
    });

    expect(origins).toEqual(ORIGINS);
    expect(ORIGINS).toEqual(["npm", "release"]);
    expect(code).toBe(0);
    expect(err).toEqual([]);
    expect(out).toEqual([
      `✓ The npm shim installs and runs bcct from npm and from the release on Node ${process.version}`,
    ]);
  });

  it("prints each problem with its origin and exits 1 without the success line", () => {
    const { code, out, err } = runWith(({ origin }) =>
      origin === "release" ? ["bcct got []"] : [],
    );

    expect(code).toBe(1);
    expect(out).toEqual([]);
    expect(err).toEqual(["✗ [release] bcct got []"]);
  });

  it("prints a thrown error and exits 1", () => {
    const { code, out, err } = runWith(() => {
      throw new Error("spawn ENOENT");
    });

    expect(code).toBe(1);
    expect(out).toEqual([]);
    expect(err).toEqual(["✗ spawn ENOENT"]);
  });

  it("prints a thrown value that is not an error and exits 1", () => {
    const thrown = "plain text";
    const { code, err } = runWith(() => {
      throw thrown;
    });

    expect(code).toBe(1);
    expect(err).toEqual(["✗ plain text"]);
  });

  it("runs the real smoke from the repository root with exit 0", () => {
    const out = [];
    const err = [];

    expect(
      run({ root: ROOT, out: (l) => out.push(l), err: (l) => err.push(l) }),
    ).toBe(0);
    expect(err).toEqual([]);
    expect(out).toHaveLength(1);
  });
});
