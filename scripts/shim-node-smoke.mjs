import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import {
  DOWNLOAD_FLAG,
  NODE_ENGINE,
  NPM_ORIGIN,
  PACKAGE,
  RELEASE_ORIGIN,
} from "../npm/shim/shim.constants.mjs";
import { platformOf, releaseUrl } from "../npm/shim/shim.mjs";
import { SHIM_BIN, SHIM_SOURCES } from "./release-npm.mjs";

export const SMOKE_LOG_VARIABLE = "SHIM_SMOKE_LOG";
export const SMOKE_VERSION = "0.0.0-smoke";
export const ORIGINS = [NPM_ORIGIN, RELEASE_ORIGIN];

const SMOKE_COMMAND = "health";
const PRELOAD_FILE = "release-preload.mjs";
const FAKE_BINARY = `#!/bin/sh\nprintf '%s\\n' "$*" >> "$${SMOKE_LOG_VARIABLE}"\n`;

function writeJson(file, value) {
  writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
}

function preloadSource({ url, binary }) {
  return [
    `const url = ${JSON.stringify(url)};`,
    `const body = Buffer.from(${JSON.stringify(binary.toString("base64"))}, "base64");`,
    "globalThis.fetch = async (requested) =>",
    "  String(requested) === url",
    "    ? {",
    "        ok: true,",
    "        status: 200,",
    "        arrayBuffer: async () =>",
    "          body.buffer.slice(body.byteOffset, body.byteOffset + body.byteLength),",
    "      }",
    "    : { ok: false, status: 404 };",
    "",
  ].join("\n");
}

function installShim(root, folder, platform, origin) {
  const modules = join(folder, "node_modules");
  const shimDir = join(modules, PACKAGE);
  const platformDir = join(modules, platform.packageName);
  const binary = Buffer.from(FAKE_BINARY);
  const hash = createHash("sha256").update(binary).digest("hex");

  for (const [file, source] of SHIM_SOURCES) {
    mkdirSync(dirname(join(shimDir, file)), { recursive: true });
    copyFileSync(join(root, source), join(shimDir, file));
  }

  writeJson(join(shimDir, "package.json"), {
    name: PACKAGE,
    version: SMOKE_VERSION,
    type: "module",
    engines: { node: NODE_ENGINE },
  });
  writeFileSync(
    join(shimDir, "checksums.txt"),
    `${SMOKE_VERSION} ${platform.asset} ${hash}\n`,
  );

  const entry = join(shimDir, SHIM_BIN);

  if (origin === RELEASE_ORIGIN) {
    const preload = join(folder, PRELOAD_FILE);

    writeFileSync(
      preload,
      preloadSource({
        url: releaseUrl(SMOKE_VERSION, platform.asset),
        binary,
      }),
    );

    return {
      args: [
        "--import",
        pathToFileURL(preload).href,
        entry,
        DOWNLOAD_FLAG,
        SMOKE_COMMAND,
      ],
      hash,
    };
  }

  mkdirSync(join(platformDir, "bin"), { recursive: true });
  writeJson(join(platformDir, "package.json"), {
    name: platform.packageName,
    version: SMOKE_VERSION,
  });
  writeFileSync(join(platformDir, "bin", platform.binary), binary, {
    mode: 0o755,
  });

  return { args: [entry, SMOKE_COMMAND], hash };
}

function readLines(file) {
  try {
    return readFileSync(file, "utf8").split("\n").filter(Boolean);
  } catch {
    return [];
  }
}

function callsProblem(lines, hash, origin) {
  const [installed, command, ...rest] = lines;
  const selfInstall =
    installed?.startsWith("self-install ") === true &&
    installed.endsWith(` --sha256 ${hash} --from ${origin}`);

  return selfInstall && command === SMOKE_COMMAND && rest.length === 0
    ? []
    : [
        `bcct got ${JSON.stringify(lines)}, not the self-install from ${origin} followed by "${SMOKE_COMMAND}"`,
      ];
}

export function runSmoke({
  root,
  origin = NPM_ORIGIN,
  node = process.execPath,
  platform = process.platform,
  arch = process.arch,
  spawn = spawnSync,
}) {
  const target = platformOf(platform, arch);

  if (target === null || platform === "win32") {
    throw new Error(
      `the smoke runs on Linux or macOS, not ${platform}-${arch}`,
    );
  }

  const folder = mkdtempSync(join(tmpdir(), "bcct-shim-smoke-"));

  try {
    const { args, hash } = installShim(root, folder, target, origin);
    const log = join(folder, "calls.log");
    const result = spawn(node, args, {
      cwd: folder,
      encoding: "utf8",
      env: {
        ...process.env,
        HOME: join(folder, "home"),
        BETTER_CC_TELEGRAM_DIR: join(folder, "app"),
        [SMOKE_LOG_VARIABLE]: log,
      },
    });

    if (result.error !== undefined) {
      throw result.error;
    }

    if (result.status !== 0) {
      return [
        `the shim exited with ${result.status}: ${String(result.stderr).trim()}`,
      ];
    }

    return callsProblem(readLines(log), hash, origin);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

export function run({ root, out, err, smoke = runSmoke }) {
  try {
    const problems = ORIGINS.flatMap((origin) =>
      smoke({ root, origin }).map((problem) => `[${origin}] ${problem}`),
    );

    for (const problem of problems) {
      err(`✗ ${problem}`);
    }

    if (problems.length === 0) {
      out(
        `✓ The npm shim installs and runs bcct from npm and from the release on Node ${process.version}`,
      );
    }

    return problems.length === 0 ? 0 : 1;
  } catch (error) {
    err(`✗ ${error instanceof Error ? error.message : String(error)}`);

    return 1;
  }
}

const entryPoint = process.argv[1];

if (entryPoint && import.meta.url === pathToFileURL(entryPoint).href) {
  process.exitCode = run({
    root: resolve(dirname(entryPoint), ".."),
    out: (line) => console.log(line),
    err: (line) => console.error(line),
  });
}
