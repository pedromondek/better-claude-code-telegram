import { appendFileSync, existsSync, mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { describe, expect, it, vi } from "vitest";

import {
  OPENING_TEST_FILES,
  collectNotes,
  recordRenders,
  run,
} from "../record-opening-renders.mjs";
import {
  OPENING_NOTES_COLLECTOR,
  OPENING_RECORD_COMMAND,
  OPENING_RENDERS,
  recordedOpeningRender,
} from "./fixtures/opening-renders.mjs";

const html = (text) => `<p>${text}</p>`;

function fakeSpawn(notes, outcome = {}) {
  const result = { status: 0, signal: null, ...outcome };
  const calls = [];
  const spawn = (command, args, options) => {
    const collector = options.env[OPENING_NOTES_COLLECTOR];

    calls.push({ command, args, collector, env: options.env });

    for (const text of notes) {
      appendFileSync(collector, `${JSON.stringify(text)}\n`);
    }

    return result;
  };

  return { spawn, calls };
}

describe("record-opening-renders › recordRenders", () => {
  it("renders each distinct text once, in sorted order", () => {
    const calls = [];
    const renders = recordRenders(["b", "a", "b"], (text) => {
      calls.push(text);

      return html(text);
    });

    expect(renders).toEqual({ a: "<p>a</p>", b: "<p>b</p>" });
    expect(Object.keys(renders)).toEqual(["a", "b"]);
    expect(calls).toEqual(["a", "b"]);
  });
});

describe("record-opening-renders › collectNotes", () => {
  it("runs the tests that render notes with the collector set and reads what they asked", () => {
    const { spawn, calls } = fakeSpawn(["notes 1", "notes 2", "notes 1"]);

    expect(collectNotes(spawn)).toEqual(["notes 1", "notes 2", "notes 1"]);
    expect(calls).toHaveLength(1);
    expect(calls[0].command).toBe("npm");
    expect(calls[0].args).toEqual(["test", "--", ...OPENING_TEST_FILES]);
    expect(calls[0].collector).toMatch(/notes\.jsonl$/u);
  });

  it("reads nothing when a passing run renders no notes", () => {
    const { spawn } = fakeSpawn([]);

    expect(collectNotes(spawn)).toEqual([]);
  });

  it("keeps what a failing run asked for, since a missing render fails a test", () => {
    const { spawn } = fakeSpawn(["notes"], { status: 1 });

    expect(collectNotes(spawn)).toEqual(["notes"]);
  });

  it("throws when a failing run asked for no notes", () => {
    const { spawn } = fakeSpawn([], { status: 1 });

    expect(() => collectNotes(spawn)).toThrow(
      "the tests failed (exit 1) before asking for any notes",
    );
  });

  it("throws when the tests cannot start", () => {
    const { spawn } = fakeSpawn(["notes"], {
      status: null,
      error: new Error("spawn npm ENOENT"),
    });

    expect(() => collectNotes(spawn)).toThrow(
      "could not run the tests: spawn npm ENOENT",
    );
  });

  it("throws when a signal stops the tests", () => {
    const { spawn } = fakeSpawn(["notes"], { status: null, signal: "SIGTERM" });

    expect(() => collectNotes(spawn)).toThrow(
      "the tests stopped on SIGTERM before the end",
    );
  });

  it("removes the collector folder after reading it", () => {
    const { spawn, calls } = fakeSpawn(["notes"]);

    collectNotes(spawn);

    expect(existsSync(dirname(calls[0].collector))).toBe(false);
  });

  it("removes the collector folder when the tests cannot start", () => {
    const { spawn, calls } = fakeSpawn([], {
      status: null,
      error: new Error("spawn npm ENOENT"),
    });

    expect(() => collectNotes(spawn)).toThrow(
      "could not run the tests: spawn npm ENOENT",
    );
    expect(existsSync(dirname(calls[0].collector))).toBe(false);
  });

  it("hands the tests the environment of the run", () => {
    vi.stubEnv("BCCT_RECORD_PROBE", "kept");
    const { spawn, calls } = fakeSpawn([]);

    collectNotes(spawn);

    expect(calls[0].env.BCCT_RECORD_PROBE).toBe("kept");
  });
});

describe("record-opening-renders › recordedOpeningRender", () => {
  const RECORDED = JSON.parse(readFileSync(OPENING_RENDERS, "utf8"));
  const [KNOWN] = Object.keys(RECORDED);
  const MISSING = `No GitHub render recorded for these notes in ${OPENING_RENDERS}; record them again with ${OPENING_RECORD_COMMAND}.`;

  it("returns the recorded render of the notes", () => {
    expect(recordedOpeningRender(KNOWN)).toBe(RECORDED[KNOWN]);
  });

  it("throws naming the record command for notes with no render", () => {
    expect(() => recordedOpeningRender("never recorded")).toThrow(MISSING);
  });

  it("throws the record hint and collects without the renders file", () => {
    const cwd = process.cwd();
    const empty = mkdtempSync(join(tmpdir(), "bcct-no-renders-"));
    const collector = join(empty, "notes.jsonl");

    process.chdir(empty);

    try {
      expect(() => recordedOpeningRender("notes")).toThrow(MISSING);
      vi.stubEnv(OPENING_NOTES_COLLECTOR, collector);
      expect(recordedOpeningRender("notes")).toBe("");
      expect(readFileSync(collector, "utf8")).toBe(
        `${JSON.stringify("notes")}\n`,
      );
    } finally {
      process.chdir(cwd);
    }
  });

  it("notes each text asked for in collect mode and returns what it knows", () => {
    const collector = join(
      mkdtempSync(join(tmpdir(), "bcct-collector-")),
      "notes.jsonl",
    );

    vi.stubEnv(OPENING_NOTES_COLLECTOR, collector);

    expect(recordedOpeningRender("never recorded")).toBe("");
    expect(recordedOpeningRender(KNOWN)).toBe(RECORDED[KNOWN]);
    expect(readFileSync(collector, "utf8")).toBe(
      `${JSON.stringify("never recorded")}\n${JSON.stringify(KNOWN)}\n`,
    );
  });
});

describe("record-opening-renders › run", () => {
  function runWith({ rounds, renderError = null, collectError = null }) {
    const writes = [];
    const out = [];
    const err = [];
    const collected = [];
    let round = 0;
    const code = run({
      collect: () => {
        if (collectError !== null) throw collectError;

        const notes = rounds[Math.min(round, rounds.length - 1)];

        round += 1;
        collected.push(notes);

        return notes;
      },
      render: (text) => {
        if (renderError !== null) throw renderError;

        return html(text);
      },
      write: (file, content) => writes.push({ file, content }),
      out: (line) => out.push(line),
      err: (line) => err.push(line),
    });

    return {
      code,
      writes,
      out: out.join("\n"),
      err: err.join("\n"),
      collected,
    };
  }

  it("collects again after each write until no new notes show up", () => {
    const { code, writes, out, collected } = runWith({
      rounds: [["a"], ["a", "b"], ["b", "a"]],
    });

    expect(code).toBe(0);
    expect(collected).toHaveLength(3);
    expect(writes.at(-1)).toEqual({
      file: OPENING_RENDERS,
      content: `${JSON.stringify({ a: "<p>a</p>", b: "<p>b</p>" }, null, 2)}\n`,
    });
    expect(out).toBe(
      `✓ Recorded 2 GitHub renders of release notes in ${OPENING_RENDERS}.`,
    );
  });

  it("drops notes the tests stop asking for in a later collection", () => {
    const { writes } = runWith({ rounds: [["a", "b"], ["a"], ["a"]] });

    expect(JSON.parse(writes.at(-1).content)).toEqual({ a: "<p>a</p>" });
  });

  it("keeps only the notes the tests ask for", () => {
    const { writes } = runWith({ rounds: [["only"]] });

    expect(JSON.parse(writes.at(-1).content)).toEqual({ only: "<p>only</p>" });
  });

  it("fails with the gh error without writing when notes cannot be rendered", () => {
    const { code, writes, err } = runWith({
      rounds: [["a"]],
      renderError: new Error("HTTP 403: API rate limit exceeded"),
    });

    expect(code).toBe(1);
    expect(err).toBe("✗ HTTP 403: API rate limit exceeded");
    expect(writes).toEqual([]);
  });

  it("fails without writing when the tests cannot be collected", () => {
    const { code, writes, err } = runWith({
      rounds: [[]],
      collectError: new Error("could not run the tests: spawn npm ENOENT"),
    });

    expect(code).toBe(1);
    expect(err).toBe("✗ could not run the tests: spawn npm ENOENT");
    expect(writes).toEqual([]);
  });

  it("names the fixture the specs read and the script that records it", () => {
    const scripts = JSON.parse(readFileSync("package.json", "utf8")).scripts;

    expect(OPENING_RENDERS).toBe(
      "scripts/__tests__/fixtures/opening-renders.json",
    );
    expect(OPENING_RECORD_COMMAND).toBe("npm run release:opening:record");
    expect(scripts["release:opening:record"]).toBe(
      "node scripts/record-opening-renders.mjs",
    );
  });
});
