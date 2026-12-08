import { chmodSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import {
  UPDATE_WAIT_MS,
  launcherSandbox,
} from "./support/launcher-sandbox.mjs";

const SESSION_START = ["hook", "session-start"];
const CONFIG_FILE = "better-cc-telegram.json";
const LOCK_STALE_MINUTES = 10;
const UPDATING = {
  "en-us": {
    systemMessage:
      "bcct: the plugin is on 0.2.0 and the binary on 0.1.1; the binary is being updated to 0.2.0 in the background and applies from the next session.",
    additionalContext:
      "better-claude-code-telegram: plugin 0.2.0, binary 0.1.1; the binary is being updated to 0.2.0 in the background. Tell the user it applies from the next session, with nothing to run.",
  },
  "pt-br": {
    systemMessage:
      "bcct: o plugin está na 0.2.0 e o binário na 0.1.1; o binário está sendo atualizado para a 0.2.0 em segundo plano e vale a partir da próxima sessão.",
    additionalContext:
      "better-claude-code-telegram: plugin 0.2.0, binário 0.1.1; o binário está sendo atualizado para a 0.2.0 em segundo plano. Avise o usuário que vale a partir da próxima sessão, sem nada a rodar.",
  },
};

let sandbox;

beforeEach(() => {
  sandbox = launcherSandbox();
});

afterEach(async () => {
  try {
    sandbox.open();
    await sandbox.settle();
  } finally {
    await sandbox.remove();
  }
});

function plugin(binary = "0.1.1") {
  sandbox.store(binary);
  sandbox.pluginVersion("0.2.0");
  sandbox.published("0.2.0");
}

function config(text) {
  mkdirSync(sandbox.app, { recursive: true });
  writeFileSync(join(sandbox.app, CONFIG_FILE), text);
}

function announced(locale) {
  return {
    systemMessage: UPDATING[locale].systemMessage,
    hookSpecificOutput: {
      hookEventName: "SessionStart",
      additionalContext: UPDATING[locale].additionalContext,
    },
  };
}

function startSession(env = {}) {
  return sandbox.run({
    args: SESSION_START,
    env: { BCCT_TEST_GATE: sandbox.gate, ...env },
  });
}

describe(
  "the bcct launcher › session start during an update",
  { timeout: UPDATE_WAIT_MS * 2 },
  () => {
    it("shows the updating message in place of a binary that does not read the update record", () => {
      plugin();

      const result = startSession();

      expect(result.status).toBe(0);
      expect(JSON.parse(result.stdout)).toEqual(announced("en-us"));
      expect(sandbox.runs()).toEqual([]);
      expect(sandbox.state()).toMatchObject({ state: "running" });
    });

    it.each([
      ["the language of the setup", '{\n  "language": "pt-br"\n}\n', {}],
      ["a compact config", '{"quiet":true,"language":"pt-br"}', {}],
      ["LANG without a config", undefined, { LANG: "pt_BR.UTF-8" }],
      [
        "LC_MESSAGES before LANG",
        undefined,
        { LC_MESSAGES: "pt_BR", LANG: "en_US" },
      ],
      [
        "LANG when the saved language is unknown",
        '{"language":"fr"}',
        { LANG: "PT-BR" },
      ],
    ])("writes the message in pt-br from %s", (_name, text, env) => {
      plugin();
      if (text !== undefined) {
        config(text);
      }

      const result = startSession(env);

      expect(JSON.parse(result.stdout)).toEqual(announced("pt-br"));
    });

    it.each([
      [
        "the saved language over LANG",
        '{"language":"en-us"}',
        { LANG: "pt_BR" },
      ],
      ["LC_ALL before LANG", undefined, { LC_ALL: "en_US", LANG: "pt_BR" }],
      [
        "an empty LC_ALL skipped for LANG",
        undefined,
        { LC_ALL: "", LANG: "en_US" },
      ],
      ["a locale it does not have", undefined, { LANG: "fr_FR" }],
      ["no locale at all", undefined, {}],
    ])("writes the message in en-us from %s", (_name, text, env) => {
      plugin();
      if (text !== undefined) {
        config(text);
      }

      const result = startSession(env);

      expect(JSON.parse(result.stdout)).toEqual(announced("en-us"));
    });

    it("shows the updating message while another call holds the lock of the update", () => {
      plugin();
      sandbox.writeState({ version: "0.2.0", state: "running", time: 1 }, 0);
      mkdirSync(sandbox.lock);

      const result = startSession();
      rmSync(sandbox.lock, { recursive: true });

      expect(JSON.parse(result.stdout)).toEqual(announced("en-us"));
      expect(sandbox.runs()).toEqual([]);
      expect(sandbox.downloads()).toEqual([]);
    });

    it.each([
      [
        "a failure",
        { version: "0.2.0", state: "failed", reason: "download", time: 1 },
      ],
      [
        "a running update of another version",
        { version: "0.1.9", state: "running", time: 1 },
      ],
    ])(
      "runs the old binary while the lock is held after %s",
      (_name, record) => {
        plugin();
        sandbox.writeState(record, 0);
        mkdirSync(sandbox.lock);
        sandbox.age(sandbox.lock, LOCK_STALE_MINUTES - 1);

        const result = startSession();
        rmSync(sandbox.lock, { recursive: true });

        expect(result.stdout).toBe("");
        expect(sandbox.runs()).toEqual(["0.1.1 hook session-start"]);
      },
    );

    it("lets the old binary speak at the session start that retries a failed update", async () => {
      plugin();
      sandbox.writeState(
        { version: "0.2.0", state: "failed", reason: "downloader", time: 1 },
        1,
      );

      const result = startSession({ PATH: sandbox.toolboxWith([]) });

      expect(result.stdout).toBe("");
      expect(sandbox.runs()).toEqual(["0.1.1 hook session-start"]);
      expect(await sandbox.settle()).toMatchObject({
        version: "0.2.0",
        state: "failed",
        reason: "downloader",
      });
    });

    it("runs the old binary while another call retries a failed update", () => {
      plugin();
      sandbox.writeState(
        { version: "0.2.0", state: "running", reason: "download", time: 1 },
        0,
      );
      mkdirSync(sandbox.lock);

      const result = startSession();
      rmSync(sandbox.lock, { recursive: true });

      expect(result.stdout).toBe("");
      expect(sandbox.runs()).toEqual(["0.1.1 hook session-start"]);
    });

    it.each([["0.1.2"], ["0.1.3-alpha.1"]])(
      "runs a binary %s that reads the update record itself",
      (binary) => {
        plugin(binary);

        const result = startSession();

        expect(result.stdout).toBe("");
        expect(sandbox.runs()).toEqual([`${binary} hook session-start`]);
      },
    );

    it("runs the old binary for the other hooks during the update", () => {
      plugin();

      const result = sandbox.run({
        args: ["hook", "stop"],
        env: { BCCT_TEST_GATE: sandbox.gate },
      });

      expect(result.stdout).toBe("");
      expect(sandbox.runs()).toEqual(["0.1.1 hook stop"]);
    });

    describe("with BETTER_CC_TELEGRAM_BIN set", () => {
      function override(body = "#!/bin/sh\nprintf 'OVERRIDE %s\\n' \"$*\"\n") {
        const file = join(sandbox.folder, "override-bcct");

        writeFileSync(file, body);
        chmodSync(file, 0o755);

        return file;
      }

      it("hands the session start to an executable override instead of announcing", () => {
        plugin();

        const result = startSession({ BETTER_CC_TELEGRAM_BIN: override() });

        expect(result.status).toBe(0);
        expect(result.stdout).toBe("OVERRIDE hook session-start\n");
        expect(sandbox.runs()).toEqual([]);
      });

      it.each([
        [
          "a file that is not executable",
          () => {
            const file = join(sandbox.folder, "plain-bcct");

            writeFileSync(file, "#!/bin/sh\necho OVERRIDE\n");
            chmodSync(file, 0o644);

            return file;
          },
        ],
        ["a folder", () => sandbox.folder],
        ["an empty value", () => ""],
        ["a path that does not exist", () => join(sandbox.folder, "missing")],
      ])(
        "still announces the update with %s as the override",
        (_name, make) => {
          plugin();

          const result = startSession({ BETTER_CC_TELEGRAM_BIN: make() });

          expect(JSON.parse(result.stdout)).toEqual(announced("en-us"));
          expect(sandbox.runs()).toEqual([]);
        },
      );
    });

    describe("when another updater fails between the read and the lock", () => {
      function failAtTheLock() {
        const failed = JSON.stringify({
          version: "0.2.0",
          state: "failed",
          reason: "download",
          time: 1,
        });

        sandbox.tool(
          "mkdir",
          [
            `if [ "$1" = "${sandbox.lock}" ] && [ -d "${sandbox.lock}" ]; then`,
            `  printf '%s\\n' '${failed}' > "${sandbox.record}.next"`,
            `  /bin/mv "${sandbox.record}.next" "${sandbox.record}"`,
            `  /bin/rm -rf "${sandbox.lock}"`,
            "fi",
            'exec /bin/mkdir "$@"',
          ].join("\n"),
        );
      }

      it("lets the binary answer the retry and keeps the reason of the failure", async () => {
        plugin();
        sandbox.writeState({ version: "0.2.0", state: "running", time: 1 }, 0);
        mkdirSync(sandbox.lock);
        failAtTheLock();

        const result = startSession();

        expect(result.stdout).toBe("");
        expect(sandbox.runs()).toEqual(["0.1.1 hook session-start"]);
        expect(sandbox.state()).toMatchObject({
          version: "0.2.0",
          state: "running",
          reason: "download",
        });
        sandbox.open();
        await sandbox.settle();
      });

      it("still announces the first attempt, which has no failure to carry", () => {
        plugin();
        failAtTheLock();

        const result = startSession();

        expect(JSON.parse(result.stdout)).toEqual(announced("en-us"));
        expect(sandbox.runs()).toEqual([]);
      });
    });

    it("runs the binary at the session start with no update to make", () => {
      sandbox.store("0.1.1");
      sandbox.pluginVersion("0.1.1");
      sandbox.published("0.1.1");

      const result = startSession();

      expect(result.stdout).toBe("");
      expect(sandbox.runs()).toEqual(["0.1.1 hook session-start"]);
    });
  },
);
