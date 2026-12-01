import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  chmodSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir, userInfo } from "node:os";
import { join } from "node:path";

import { miseEnv } from "../../../.husky/__tests__/support/mise-env.mjs";
import { PACKAGE } from "../../../npm/shim/shim.constants.mjs";

export const ROOT = join(import.meta.dirname, "..", "..", "..");
export const FAKE_BINARY = [
  "#!/bin/sh",
  `printf '%s\\n' "$*" >> "$BCCT_CALLS"`,
  `if [ "$1" = setup ] && [ -n "\${BCCT_STDIN:-}" ]; then`,
  `  if [ -t 0 ]; then echo tty; else echo notty; fi > "$BCCT_STDIN"`,
  "fi",
  `if [ "$1" = setup ] && [ -n "\${BCCT_SETUP_RELEASE:-}" ]; then`,
  "  echo setup-started",
  `  while [ ! -e "$BCCT_SETUP_RELEASE" ]; do sleep 0.05; done`,
  "fi",
  `exit "\${BCCT_EXIT:-0}"`,
  "",
].join("\n");

export const sha256 = (text) => createHash("sha256").update(text).digest("hex");

function write(file, content, mode = 0o644) {
  mkdirSync(join(file, ".."), { recursive: true });
  writeFileSync(file, content);
  chmodSync(file, mode);
}

export function releaseFixture() {
  const folder = mkdtempSync(join(tmpdir(), "bcct-install-"));
  const calls = join(folder, "calls.log");
  const temporary = join(folder, "tmp");

  mkdirSync(temporary);

  return {
    folder,
    calls,
    temporary,
    stdin: join(folder, "stdin.log"),
    registryUrl: `file://${join(folder, "registry")}`,
    releasesUrl: `file://${join(folder, "releases")}`,
    registry(tags) {
      write(
        join(folder, "registry", "-", "package", PACKAGE, "dist-tags"),
        JSON.stringify(tags),
      );
    },
    release(version, { asset, hash } = {}) {
      const dir = join(folder, "releases", `v${version}`);

      write(join(dir, asset), FAKE_BINARY, 0o755);
      write(
        join(dir, "checksums.txt"),
        [
          "# version asset sha256",
          `${version} bcct-other ${"0".repeat(64)}`,
          `${version} ${asset} ${hash ?? sha256(FAKE_BINARY)}`,
          "",
        ].join("\n"),
      );
    },
    file(path, content, mode) {
      write(join(folder, path), content, mode);
    },
    readCalls() {
      try {
        return readFileSync(calls, "utf8").split("\n").filter(Boolean);
      } catch {
        return [];
      }
    },
    remove() {
      rmSync(folder, { recursive: true, force: true });
    },
  };
}

export function powershellPath() {
  const home = userInfo().homedir;
  const mise = ["mise", join(home, ".local", "bin", "mise")];
  const env = { ...process.env, ...miseEnv(ROOT) };

  for (const command of mise) {
    const result = spawnSync(command, ["which", "pwsh"], {
      cwd: ROOT,
      encoding: "utf8",
      env,
    });

    if (result.status === 0 && result.stdout.trim() !== "") {
      return result.stdout.trim();
    }
  }

  throw new Error(
    "PowerShell (pwsh) of mise.lock was not found: run `mise install` in this repository",
  );
}
