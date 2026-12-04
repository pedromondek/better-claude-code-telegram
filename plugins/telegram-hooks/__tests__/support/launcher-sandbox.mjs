import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  utimesSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

export const LAUNCHER = join(
  import.meta.dirname,
  "..",
  "..",
  "scripts",
  "bcct",
);
export const ASSET = "bcct-linux-x64";
export const UPDATE_WAIT_MS = 5000;
const EXECUTABLE = 0o755;
export const POLL_MS = 20;
const GATE_DEADLINE_MS = 30_000;
const GATE_MAX_TICKS = GATE_DEADLINE_MS / POLL_MS;
const GATE_SLEEP_SECONDS = POLL_MS / 1000;
const JOB_GRACE_MS = 1000;
const BASE_TOOLS = [
  "awk",
  "chmod",
  "date",
  "dirname",
  "find",
  "mkdir",
  "mv",
  "rm",
];

export async function waitUntil(condition, timeoutMs = UPDATE_WAIT_MS) {
  const deadline = Date.now() + timeoutMs;

  while (!condition() && Date.now() < deadline) {
    await new Promise((resolve) => setTimeout(resolve, POLL_MS));
  }
}

export const sha256 = (text) => createHash("sha256").update(text).digest("hex");

export function which(name) {
  const result = spawnSync("sh", ["-c", `command -v ${name}`], {
    encoding: "utf8",
  });

  return result.stdout.trim();
}

const escapeRegExp = (text) => text.replaceAll(/[.*+?^${}()|[\]\\]/gu, "\\$&");

const SHELLS = { sh: which("sh"), bash: which("bash") };

function writeExecutable(file, body) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, body);
  chmodSync(file, EXECUTABLE);
}

export function channelFolder(version) {
  if (!version.includes("-")) {
    return "stable";
  }

  return version.split("-")[1].startsWith("alpha")
    ? "unstable/alpha"
    : "unstable/beta";
}

function storeLauncher() {
  return [
    "#!/bin/sh",
    "PATH=/usr/bin:/bin",
    'bin_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)',
    'current=$(cat "$bin_dir/current")',
    'exec "$bin_dir/versions/$current/bcct" "$@"',
    "",
  ].join("\n");
}

export function launcherSandbox() {
  const folder = mkdtempSync(join(tmpdir(), "bcct-launcher-update-"));
  const plugin = join(folder, "plugin");
  const app = join(folder, "app");
  const bin = join(app, "bin");
  const releases = join(folder, "releases");
  const log = join(folder, "log");
  const tools = join(folder, "tools");
  const toolbox = join(folder, "toolbox");
  const gate = join(folder, "gate");
  const realCurl = which("curl");

  mkdirSync(log, { recursive: true });
  mkdirSync(join(folder, "home"));
  mkdirSync(join(plugin, "scripts"), { recursive: true });
  copyFileSync(LAUNCHER, join(plugin, "scripts", "bcct"));
  chmodSync(join(plugin, "scripts", "bcct"), EXECUTABLE);

  const fakeBinary = (version) =>
    [
      "#!/bin/sh",
      "PATH=/usr/bin:/bin",
      `if [ "$1" = --version ]; then echo 'bcct ${version}'; exit 0; fi`,
      'if [ "$1" = self-install ]; then',
      `  printf '%s\\n' "${version} $0 $*" >> "${log}/self-install"`,
      `  printf '%s\\n' "$PPID" >> "${log}/workers"`,
      '  if [ -n "${BCCT_TEST_SELF_INSTALL_EXIT:-}" ]; then exit "$BCCT_TEST_SELF_INSTALL_EXIT"; fi',
      '  installed=$("$2" --version)',
      "  installed=${installed#bcct }",
      '  case "$installed" in *-alpha*) folder=unstable/alpha ;; *-*) folder=unstable/beta ;; *) folder=stable ;; esac',
      '  target="$BETTER_CC_TELEGRAM_DIR/bin/versions/$folder/$installed"',
      '  mkdir -p "$target"',
      '  cp "$2" "$target/bcct"',
      '  chmod 755 "$target/bcct"',
      `  printf '%s/%s\\n' "$folder" "$installed" > "$BETTER_CC_TELEGRAM_DIR/bin/current"`,
      "  exit 0",
      "fi",
      `printf '%s\\n' "${version} $*" >> "${log}/runs"`,
      `echo 'bcct ${version} stderr' >&2`,
      "exit 0",
      "",
    ].join("\n");

  const lines = (name) => {
    const file = join(log, name);

    return existsSync(file)
      ? readFileSync(file, "utf8").split("\n").filter(Boolean)
      : [];
  };

  const tool = (name, body) =>
    writeExecutable(join(tools, name), `#!/bin/sh\n${body}\n`);

  tool(
    "uname",
    [
      'case "$1" in',
      '  -s) echo "${BCCT_TEST_SYSTEM:-Linux}" ;;',
      '  -m) echo "${BCCT_TEST_MACHINE:-x86_64}" ;;',
      "esac",
    ].join("\n"),
  );
  tool(
    "curl",
    [
      `printf '%s\\n' "$*" >> "${log}/downloads"`,
      'if [ -n "${BCCT_TEST_GATE:-}" ]; then',
      `  waited=0`,
      `  while [ ! -e "$BCCT_TEST_GATE" ]; do`,
      `    [ -d "${folder}" ] && [ "$waited" -lt ${GATE_MAX_TICKS} ] || exit 75`,
      `    /bin/sleep ${GATE_SLEEP_SECONDS}`,
      "    waited=$((waited + 1))",
      "  done",
      "fi",
      `exec "${realCurl}" "$@"`,
    ].join("\n"),
  );

  const sandbox = {
    folder,
    plugin,
    app,
    bin,
    log,
    gate,
    releasesUrl: `file://${releases}`,
    record: join(bin, "update.json"),
    lock: join(bin, "update.lock"),
    fakeBinary,
    pluginVersion(version) {
      mkdirSync(join(plugin, ".claude-plugin"), { recursive: true });
      writeFileSync(
        join(plugin, ".claude-plugin", "plugin.json"),
        `${JSON.stringify(
          {
            name: "telegram-hooks",
            version,
            author: { name: "usuario.teste" },
          },
          null,
          2,
        )}\n`,
      );
    },
    checksums(entries) {
      writeFileSync(
        join(plugin, "checksums.txt"),
        [
          "# version asset sha256",
          ...entries.map(({ version, asset, hash }) =>
            [version, asset, hash].join(" "),
          ),
          "",
        ].join("\n"),
      );
    },
    store(version, { binaryName = "bcct" } = {}) {
      const current = `${channelFolder(version)}/${version}`;

      writeExecutable(join(bin, "bcct"), storeLauncher());
      writeExecutable(
        join(bin, "versions", current, binaryName),
        fakeBinary(version),
      );
      writeFileSync(join(bin, "current"), `${current}\n`);
    },
    release(version, asset = ASSET) {
      writeExecutable(
        join(releases, `v${version}`, asset),
        fakeBinary(version),
      );

      return sha256(fakeBinary(version));
    },
    published(version, asset = ASSET) {
      const hash = sandbox.release(version, asset);

      sandbox.checksums([
        { version, asset: "bcct-other", hash: "0".repeat(64) },
        { version, asset, hash },
      ]);

      return hash;
    },
    tool,
    toolboxWith(names, fakes = []) {
      mkdirSync(toolbox, { recursive: true });

      for (const name of [...BASE_TOOLS, ...names]) {
        symlinkSync(which(name), join(toolbox, name));
      }

      for (const name of ["uname", ...fakes]) {
        symlinkSync(join(tools, name), join(toolbox, name));
      }

      return toolbox;
    },
    environment(env = {}) {
      return {
        PATH: `${tools}:/usr/bin:/bin`,
        HOME: join(folder, "home"),
        BETTER_CC_TELEGRAM_DIR: app,
        BETTER_CC_TELEGRAM_RELEASES_ROOT: `file://${releases}`,
        ...env,
      };
    },
    run({ env = {}, shell = "sh", args = ["hook", "stop"], timeout } = {}) {
      return spawnSync(
        SHELLS[shell],
        [join(plugin, "scripts", "bcct"), ...args],
        {
          env: sandbox.environment(env),
          input: '{"session_id":"s1"}',
          encoding: "utf8",
          timeout,
        },
      );
    },
    runAsync({ env = {}, shell = "sh", detached = false } = {}) {
      return new Promise((resolve) => {
        const child = spawn(
          SHELLS[shell],
          [join(plugin, "scripts", "bcct"), "hook", "stop"],
          { env: sandbox.environment(env), stdio: "ignore", detached },
        );

        child.on("close", (status) => resolve({ status, pid: child.pid }));
      });
    },
    async settle() {
      const deadline = Date.now() + UPDATE_WAIT_MS;

      while (existsSync(sandbox.lock)) {
        if (Date.now() > deadline) {
          throw new Error("the background update did not finish");
        }

        await new Promise((resolve) => setTimeout(resolve, POLL_MS));
      }

      return sandbox.state();
    },
    state() {
      return existsSync(sandbox.record)
        ? JSON.parse(readFileSync(sandbox.record, "utf8"))
        : undefined;
    },
    writeState(state, minutesAgo) {
      mkdirSync(bin, { recursive: true });
      writeFileSync(sandbox.record, `${JSON.stringify(state)}\n`);
      sandbox.age(sandbox.record, minutesAgo);
    },
    age(path, minutesAgo) {
      const time = new Date(Date.now() - minutesAgo * 60_000);

      utimesSync(path, time, time);
    },
    current() {
      return readFileSync(join(bin, "current"), "utf8").trim();
    },
    runs: () => lines("runs"),
    downloads: () => lines("downloads"),
    selfInstalls: () => lines("self-install"),
    deadlines: () => lines("deadlines"),
    workerPids: () => lines("workers").map(Number),
    open() {
      writeFileSync(gate, "");
    },
    async remove() {
      if (existsSync(folder)) {
        writeFileSync(gate, "");
      }

      const deadline = Date.now() + JOB_GRACE_MS;

      while (existsSync(sandbox.lock) && Date.now() < deadline) {
        await new Promise((resolve) => setTimeout(resolve, POLL_MS));
      }

      spawnSync("pkill", ["-9", "-f", "--", escapeRegExp(folder)]);
      rmSync(folder, { recursive: true, force: true });
    },
  };

  return sandbox;
}
