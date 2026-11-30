import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import {
  OPENING_NOTES_COLLECTOR,
  OPENING_RENDERS,
} from "./__tests__/fixtures/opening-renders.mjs";
import { markdownRenderer } from "./patch-notes.mjs";

const JSON_INDENT = 2;

export const OPENING_TEST_FILES = [
  "scripts/__tests__/release-opening.test.mjs",
  "scripts/__tests__/release-pr.test.mjs",
  "scripts/__tests__/release-publish.test.mjs",
];

export function recordRenders(notes, render) {
  return Object.fromEntries(
    [...new Set(notes)].toSorted().map((text) => [text, render(text)]),
  );
}

function readCollected(collector) {
  return readFileSync(collector, "utf8")
    .split("\n")
    .filter((line) => line !== "")
    .map((line) => JSON.parse(line));
}

function checkedRun(result, collected) {
  if (result.error !== undefined) {
    throw new Error(`could not run the tests: ${result.error.message}`);
  }

  if ((result.signal ?? null) !== null) {
    throw new Error(`the tests stopped on ${result.signal} before the end`);
  }

  if (result.status !== 0 && collected.length === 0) {
    throw new Error(
      `the tests failed (exit ${result.status}) before asking for any notes`,
    );
  }

  return collected;
}

export function collectNotes(spawn) {
  const folder = mkdtempSync(join(tmpdir(), "bcct-opening-notes-"));
  const collector = join(folder, "notes.jsonl");

  try {
    writeFileSync(collector, "");

    const result = spawn("npm", ["test", "--", ...OPENING_TEST_FILES], {
      env: { ...process.env, [OPENING_NOTES_COLLECTOR]: collector },
      stdio: "ignore",
    });

    return checkedRun(result, readCollected(collector));
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

const sameNotes = (left, right) =>
  left.length === right.length && left.every((text) => right.includes(text));

export function run({ collect, render, write, out, err }) {
  try {
    let known = [];
    let renders = {};

    for (;;) {
      const notes = [...new Set(collect())];

      if (sameNotes(notes, known)) {
        break;
      }

      renders = recordRenders(notes, render);
      known = notes;
      write(OPENING_RENDERS, `${JSON.stringify(renders, null, JSON_INDENT)}\n`);
    }

    out(
      `✓ Recorded ${Object.keys(renders).length} GitHub renders of release notes in ${OPENING_RENDERS}.`,
    );
    return 0;
  } catch (error) {
    err(`✗ ${error instanceof Error ? error.message : String(error)}`);
    return 1;
  }
}

if (import.meta.main) {
  process.exitCode = run({
    collect: () => collectNotes(spawnSync),
    render: markdownRenderer(execFileSync),
    write: (file, content) => writeFileSync(file, content),
    out: (line) => console.log(line),
    err: (line) => console.error(line),
  });
}
