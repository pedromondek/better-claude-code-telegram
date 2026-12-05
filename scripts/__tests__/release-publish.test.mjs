import { createHash } from "node:crypto";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { FEATURES_DOCS } from "../features-doc.mjs";
import { buildAnnouncements } from "../release-announce.mjs";
import { TARGETS } from "../release-binary.mjs";
import {
  BLOCK_END,
  ENGLISH_BLOCK,
  PORTUGUESE_BLOCK,
  notesPath,
} from "../release-notes-layout.mjs";
import { CHECKSUMS_FILE } from "../release-order.mjs";
import { NOTES_END, NOTES_START } from "../release-pr.mjs";
import { RELEASE_ASSETS, recordHeadline, run } from "../release-publish.mjs";
import { VERSION_FILES, setVersion } from "../version.mjs";
import { recordedOpeningRender } from "./fixtures/opening-renders.mjs";
import { visibleLengthOf } from "./fixtures/visible-length.mjs";

const ROOT = join(import.meta.dirname, "..", "..");
const CHECKED = [
  ...TARGETS.map(({ asset }) => asset),
  "install.sh",
  "install.ps1",
];
const VERSION = "0.2.0-beta.1";
const MERGE = "a".repeat(40);
const RECORD = "b".repeat(40);
const PRERELEASE_CHATS = [
  "@bcct_tips_prereleases",
  "@bcct_tips_prelancamentos",
];
const STABLE_CHATS = ["@bcct_tips", "@bcct_tips_br", ...PRERELEASE_CHATS];
const openingNotesOf = (version) =>
  [
    `![v${version}](https://github.com/user-attachments/assets/gif-en)`,
    ...(version.includes("-") ? PRERELEASE_CHATS : STABLE_CHATS).map(
      (chat) =>
        `<!-- opening ${chat}: https://github.com/user-attachments/assets/${chat.slice(1)} -->`,
    ),
    "",
  ].join("\n");
const OPENING_NOTES = openingNotesOf(VERSION);
const NOTES = [
  OPENING_NOTES,
  ENGLISH_BLOCK,
  "",
  "### 📋 Summary",
  "",
  "- Faster buttons.",
  "",
  "### 💬 Telegram channel",
  "",
  "- ✨ **Faster buttons.** The buttons arrive sooner.",
  "",
  BLOCK_END,
  "",
  PORTUGUESE_BLOCK,
  "",
  "### 📋 Resumo",
  "",
  "- Botões mais rápidos.",
  "",
  "### 💬 Canal do Telegram",
  "",
  "- ✨ **Botões mais rápidos.** Os botões chegam antes.",
  "",
  BLOCK_END,
].join("\n");

let root;
let assets;

function sha256(text) {
  return createHash("sha256").update(text).digest("hex");
}

function project(version = VERSION) {
  for (const file of VERSION_FILES) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    cpSync(join(ROOT, file), join(root, file));
  }
  setVersion(root, version);
  mkdirSync(assets, { recursive: true });
  for (const asset of CHECKED) {
    writeFileSync(join(assets, asset), `binary ${asset}`);
    writeFileSync(
      join(assets, `${asset}.sha256`),
      `${sha256(`binary ${asset}`)}  ${asset}\n`,
    );
  }
}

function recordedChecksums(version = VERSION) {
  return [
    "# version asset sha256",
    ...CHECKED.map(
      (asset) => `${version} ${asset} ${sha256(`binary ${asset}`)}`,
    ),
    "",
  ].join("\n");
}

function pullRequest(overrides = {}) {
  const headRefName = overrides.headRefName ?? `release/v${VERSION}`;
  const version = headRefName.replace("release/v", "");
  const notes = NOTES.replace(OPENING_NOTES, openingNotesOf(version));

  return {
    number: 12,
    state: "MERGED",
    baseRefName: "main",
    headRefName,
    body: `${NOTES_START}\n${notes}\n${NOTES_END}\n\nVersion pull request.`,
    mergeCommit: { oid: MERGE },
    ...overrides,
  };
}

function fakeGithub(state = {}) {
  const calls = [];
  const github = {
    pullRequest: (number) => {
      calls.push(["pullRequest", number]);
      return state.pullRequest ?? pullRequest();
    },
    branchHead: () => state.head ?? MERGE,
    commit: (sha) =>
      state.commits?.[sha] ?? { parents: [], headline: "something else" },
    releaseByTag: (tag) => {
      calls.push(["releaseByTag", tag]);
      return state.release ?? null;
    },
    fileAt: (sha, path) => {
      calls.push(["fileAt", sha, path]);
      return state.checksumsAt ?? recordedChecksums();
    },
    commitFiles: (commit) => {
      calls.push(["commitFiles", commit]);
      return RECORD;
    },
    createDraft: (draft) => calls.push(["createDraft", draft]),
    editDraft: (draft) => calls.push(["editDraft", draft]),
    upload: (upload) => calls.push(["upload", upload]),
    publish: (published) => calls.push(["publish", published]),
    branchHeadIfAny: (branch) => {
      calls.push(["branchHeadIfAny", branch]);

      if (state.branchError !== undefined) {
        throw new Error(state.branchError);
      }

      const head = { stable: state.stableHead, unstable: state.unstableHead }[
        branch
      ];

      return head === undefined ? MERGE : head;
    },
    compare: (base, head) => {
      calls.push(["compare", base, head]);
      return state.compareStatus ?? "ahead";
    },
    createBranch: (branch, sha) => calls.push(["createBranch", branch, sha]),
    moveBranch: (branch, sha) => calls.push(["moveBranch", branch, sha]),
  };

  return { github, calls };
}

function runWith(
  args,
  { env = {}, state, released, statusOf = () => 200 } = {},
) {
  const { github, calls } = fakeGithub(state);
  const out = [];
  const err = [];
  const output = join(root, "github-output");
  const code = run(args, {
    root,
    env: { PR_NUMBER: "12", GITHUB_OUTPUT: output, ...env },
    github,
    released: () => released ?? { versions: ["0.1.0"], warnings: [] },
    render: recordedOpeningRender,
    statusOf,
    out: (line) => out.push(line),
    err: (line) => err.push(line),
  });

  return {
    code,
    out,
    err,
    calls,
    outputs: existsSync(output) ? readFileSync(output, "utf8") : "",
  };
}

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "bcct-release-publish-"));
  assets = join(root, "dist");
});

afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

describe("plan › only latest", () => {
  const ONLY_LATEST = { ONLY_LATEST: "true" };

  it("plans a published version for the latest job alone, with main already past its merge", () => {
    const result = runWith(["plan"], {
      env: ONLY_LATEST,
      state: { release: { draft: false }, head: "c".repeat(40) },
    });

    expect(result.code).toBe(0);
    expect(result.outputs).toBe(
      `number=12\nversion=${VERSION}\nmerge=${MERGE}\nprerelease=true\n`,
    );
    expect(result.out).toEqual([
      `✓ v${VERSION} from #12 is published: only latest moves`,
    ]);
  });

  it.each([
    ["no Release", null],
    ["a draft Release", { draft: true }],
  ])(
    "refuses a version with %s, which the full release publishes first",
    (_case, release) => {
      const result = runWith(["plan"], {
        env: ONLY_LATEST,
        state: { release },
      });

      expect(result.code).toBe(1);
      expect(result.err).toEqual([
        `✗ v${VERSION} is not published yet: run the release without only latest`,
      ]);
      expect(result.outputs).toBe("");
    },
  );

  it("refuses a pull request that is not a version pull request", () => {
    const result = runWith(["plan"], {
      env: ONLY_LATEST,
      state: { pullRequest: pullRequest({ headRefName: "0042-feature" }) },
    });

    expect(result.code).toBe(1);
    expect(result.err[0]).toContain("not from a release/v<version> branch");
  });

  it("runs the full plan for any value other than true", () => {
    const result = runWith(["plan"], {
      env: { ONLY_LATEST: "false" },
      state: { release: { draft: false } },
    });

    expect(result.err).toEqual([`✗ v${VERSION} is already published`]);
  });
});

describe("plan", () => {
  it("takes the version, the merge commit and the stage from the merged version pull request, with main still at the merge", () => {
    project();

    const result = runWith(["plan"]);

    expect(result.code).toBe(0);
    expect(result.outputs).toBe(
      `number=12\nversion=${VERSION}\nmerge=${MERGE}\nprerelease=true\n`,
    );
    expect(result.out).toEqual([
      `✓ v${VERSION} from #12, built at ${MERGE.slice(0, 7)}`,
    ]);
  });

  it("refuses notes whose media do not answer without a login", () => {
    project();

    const result = runWith(["plan"], { statusOf: () => 404 });

    expect(result.code).toBe(1);
    expect(result.err[0]).toMatch(
      /^✗ \d+ media of the notes do(?:es)? not answer without a login/u,
    );
  });

  it("marks only a stable version as the latest release", () => {
    project("0.2.0");

    const result = runWith(["plan"], {
      state: {
        pullRequest: pullRequest({ headRefName: "release/v0.2.0" }),
      },
      released: { versions: ["0.2.0-rc.1"], warnings: [] },
    });

    expect(result.outputs).toContain("prerelease=false\n");
  });

  it("resumes after the commit of the checksums of this version, which main points to, though the record lists the version", () => {
    project();

    const result = runWith(["plan"], {
      state: {
        head: RECORD,
        commits: {
          [RECORD]: { parents: [MERGE], headline: recordHeadline(VERSION) },
        },
      },
      released: { versions: ["0.1.0", VERSION], warnings: [] },
    });

    expect(result.code).toBe(0);
    expect(result.outputs).not.toContain("recorded=");
    expect(result.out[0]).toContain(`, resuming after ${RECORD.slice(0, 7)}`);
  });

  it("resumes on a draft Release of the version, whose tag may already exist", () => {
    project();

    const result = runWith(["plan"], {
      state: { release: { draft: true } },
      released: { versions: ["0.1.0", VERSION], warnings: [] },
    });

    expect(result.code).toBe(0);
  });

  it.each([
    [
      "a pull request that was not merged",
      { pullRequest: pullRequest({ state: "CLOSED", mergeCommit: null }) },
      "#12 was not merged",
    ],
    [
      "a pull request into another branch",
      { pullRequest: pullRequest({ baseRefName: "stable" }) },
      "#12 was merged into stable, not into main",
    ],
    [
      "a pull request that is not a version pull request",
      { pullRequest: pullRequest({ headRefName: "0042-feature" }) },
      "#12 comes from 0042-feature, not from a release/v<version> branch",
    ],
    [
      "a version that was already published",
      { release: { draft: false } },
      `v${VERSION} is already published`,
    ],
    [
      "main moved past the merge by something else",
      { head: "c".repeat(40) },
      `main moved past the merge ${MERGE.slice(0, 7)} of #12`,
    ],
  ])("refuses %s", (_case, state, message) => {
    project();

    const result = runWith(["plan"], { state });

    expect(result.code).toBe(1);
    expect(result.err[0]).toContain(message);
    expect(result.outputs).toBe("");
  });

  it("refuses notes that are still the draft, with the reason of the notes check", () => {
    project();

    const result = runWith(["plan"], {
      state: {
        pullRequest: pullRequest({
          body: `${NOTES_START}\n<!-- draft -->\nx\n${NOTES_END}`,
        }),
      },
    });

    expect(result.code).toBe(1);
    expect(result.err[0]).toContain("still the git-cliff draft");
  });

  it("refuses notes without the opening animations of the version of the branch", () => {
    project();

    const result = runWith(["plan"], {
      state: {
        pullRequest: pullRequest({
          body: `${NOTES_START}\n${NOTES.replace(OPENING_NOTES, "")}\n${NOTES_END}`,
        }),
      },
    });

    expect(result.code).toBe(1);
    expect(result.err[0]).toContain(
      "the notes have no opening animation for @bcct_tips_prereleases, @bcct_tips_prelancamentos",
    );
  });

  it("refuses a version out of order, as the version pull request does", () => {
    project();

    const result = runWith(["plan"], {
      released: { versions: ["0.3.0"], warnings: [] },
    });

    expect(result.code).toBe(1);
    expect(result.err[0]).toMatch(/^✗ /u);
  });

  it("refuses version files that are not on the version of the branch", () => {
    project("0.1.0");

    const result = runWith(["plan"]);

    expect(result.code).toBe(1);
    expect(result.err[0]).toContain("not on 0.2.0-beta.1");
  });
});

describe("the opening captions of a stable version", () => {
  const STABLE = "0.2.0";
  const PRE_PT = "@bcct_tips_prelancamentos";
  const folderFile = (name) => `docs/releases/${STABLE}/${name}.md`;
  const alphaVersion = (index) => `${STABLE}-alpha.${index + 1}`;
  const alphaCount = 10;
  const captionNotes = ({
    version = STABLE,
    summary = "Faster.",
    items = [],
  }) =>
    [
      openingNotesOf(version),
      ENGLISH_BLOCK,
      "",
      "### 📋 Summary",
      "",
      ...(summary === null ? [] : [`- ${summary}`]),
      "",
      "### 💬 Telegram channel",
      "",
      ...items.map(({ en }) => `- ✨ ${en}`),
      "",
      BLOCK_END,
      "",
      PORTUGUESE_BLOCK,
      "",
      "### 📋 Resumo",
      "",
      "- Mais rápido.",
      "",
      "### 💬 Canal do Telegram",
      "",
      ...items.map(({ pt }) => `- ✨ ${pt}`),
      "",
      BLOCK_END,
    ].join("\n");
  const alphaFiles = (count) =>
    Object.fromEntries(
      Array.from({ length: count }, (_unused, index) => [
        folderFile(`alpha.${index + 1}`),
        captionNotes({ version: alphaVersion(index) }),
      ]),
    );
  const worstRecords = (count) =>
    Object.fromEntries(
      Array.from({ length: count }, (_unused, index) => [
        alphaVersion(index),
        {
          "@bcct_tips_prereleases": "https://t.me/bcct_tips_prereleases/1",
          [PRE_PT]: "https://t.me/bcct_tips_prelancamentos/1",
        },
      ]),
    );
  const itemsOf = (lastLength) => [
    { en: "a".repeat(100), pt: `${"a".repeat(100)} (pt)` },
    { en: "b".repeat(100), pt: `${"b".repeat(100)} (pt)` },
    { en: "c".repeat(lastLength), pt: `${"c".repeat(lastLength)} (pt)` },
  ];

  function visibleOpenings(files, records) {
    const probe = mkdtempSync(join(tmpdir(), "bcct-caption-probe-"));

    try {
      for (const [path, text] of Object.entries(files)) {
        mkdirSync(dirname(join(probe, path)), { recursive: true });
        writeFileSync(join(probe, path), text);
      }

      return buildAnnouncements({
        root: probe,
        version: STABLE,
        repository: "owner/repo",
        records,
      }).map(({ posts }) => visibleLengthOf(posts[0].caption));
    } finally {
      rmSync(probe, { recursive: true, force: true });
    }
  }

  function includesNotes(length) {
    const [base] = visibleOpenings(
      {
        ...alphaFiles(alphaCount),
        [folderFile("stable")]: captionNotes({ summary: "a" }),
      },
      worstRecords(alphaCount),
    );

    return captionNotes({ summary: "a".repeat(1 + length - base) });
  }

  function withStable(notes) {
    project(STABLE);

    for (const [path, text] of Object.entries(alphaFiles(alphaCount))) {
      mkdirSync(dirname(join(root, path)), { recursive: true });
      writeFileSync(join(root, path), text);
    }

    return {
      state: {
        pullRequest: pullRequest({
          headRefName: `release/v${STABLE}`,
          body: `${NOTES_START}\n${notes}\n${NOTES_END}\n\nVersion pull request.`,
        }),
        checksumsAt: recordedChecksums(STABLE),
      },
      released: {
        versions: Array.from({ length: alphaCount }, (_unused, index) =>
          alphaVersion(index),
        ),
        warnings: [],
      },
    };
  }

  const NO_SUMMARY =
    "✗ the opening of @bcct_tips has no summary: write at least one bullet under ### 📋 Summary in the en-us part";
  const INCLUDES_OVER = `✗ the opening of @bcct_tips has 1025 characters, over the 1024 Telegram takes in a caption: the Includes list of ${alphaCount} gathered versions pushes it over: shorten the summary`;
  const stableEnv = { MERGE, COMMIT: RECORD, VERSION: STABLE };

  it("refuses to plan a stable whose summary has no bullet, naming the language", () => {
    const result = runWith(
      ["plan"],
      withStable(captionNotes({ summary: null, items: itemsOf(1) })),
    );

    expect(result.code).toBe(1);
    expect(result.err).toEqual([NO_SUMMARY]);
    expect(result.outputs).toBe("");
  });

  it("plans a stable without ✨ items whose summary has a bullet", () => {
    const result = runWith(["plan"], withStable(captionNotes({})));

    expect(result.err).toEqual([]);
    expect(result.code).toBe(0);
  });

  it("refuses to plan a stable whose Includes block passes 1024 characters", () => {
    const result = runWith(["plan"], withStable(includesNotes(1025)));

    expect(result.code).toBe(1);
    expect(result.err).toEqual([INCLUDES_OVER]);
  });

  it("plans a stable whose Includes block takes exactly 1024 characters", () => {
    const result = runWith(["plan"], withStable(includesNotes(1024)));

    expect(result.err).toEqual([]);
    expect(result.code).toBe(0);
  });

  it("refuses to record a stable whose opening passes 1024 characters, leaving the checksums untouched", () => {
    const { state } = withStable(includesNotes(1025));
    const checksums = () =>
      existsSync(join(root, CHECKSUMS_FILE))
        ? readFileSync(join(root, CHECKSUMS_FILE), "utf8")
        : null;
    const before = checksums();
    const result = runWith(["record", "dist"], { env: stableEnv, state });

    expect(result.code).toBe(1);
    expect(result.err).toEqual([INCLUDES_OVER]);
    expect(result.calls.some(([name]) => name === "commitFiles")).toBe(false);
    expect(checksums()).toBe(before);
  });

  it("refuses to publish a stable whose summary has no bullet", () => {
    const { state } = withStable(captionNotes({ summary: null }));
    const result = runWith(["release", "dist"], {
      env: { ...stableEnv, PRERELEASE: "false" },
      state,
    });

    expect(result.code).toBe(1);
    expect(result.err).toEqual([NO_SUMMARY]);
    expect(result.calls.some(([name]) => name === "createDraft")).toBe(false);
  });

  it("refuses to record a stable whose summary has no bullet", () => {
    const { state } = withStable(captionNotes({ summary: null }));
    const result = runWith(["record", "dist"], { env: stableEnv, state });

    expect(result.code).toBe(1);
    expect(result.err).toEqual([NO_SUMMARY]);
    expect(result.calls.some(([name]) => name === "commitFiles")).toBe(false);
  });
});

describe("record", () => {
  it("rebuilds the feature docs with the new notes and commits them with the checksums and the notes", () => {
    project();

    const result = runWith(["record", "dist"], {
      env: { MERGE, VERSION },
    });
    const [, commit] = result.calls.find(([name]) => name === "commitFiles");
    const committed = (path) =>
      Buffer.from(
        commit.files.find((file) => file.path === path).contents,
        "base64",
      ).toString("utf8");

    expect(commit.files.map(({ path }) => path)).toEqual([
      CHECKSUMS_FILE,
      notesPath(VERSION),
      FEATURES_DOCS["en-us"],
      FEATURES_DOCS["pt-br"],
    ]);
    expect(committed(FEATURES_DOCS["en-us"])).toContain(
      "- ✨ **Faster buttons.** The buttons arrive sooner.",
    );
    expect(committed(FEATURES_DOCS["pt-br"])).toContain(
      "- ✨ **Botões mais rápidos.** Os botões chegam antes.",
    );
    expect(readFileSync(join(root, FEATURES_DOCS["en-us"]), "utf8")).toBe(
      committed(FEATURES_DOCS["en-us"]),
    );
  });

  it("appends the checksums, writes the notes and commits both on main over the merge, through the API", () => {
    project();

    const result = runWith(["record", "dist"], {
      env: { MERGE, VERSION },
    });
    const [, commit] = result.calls.find(([name]) => name === "commitFiles");

    expect(result.code).toBe(0);
    expect(commit).toMatchObject({
      branch: "main",
      expectedHead: MERGE,
      headline: recordHeadline(VERSION),
    });
    expect(commit.files.map(({ path }) => path).slice(0, 2)).toEqual([
      CHECKSUMS_FILE,
      notesPath(VERSION),
    ]);
    expect(
      Buffer.from(commit.files[1].contents, "base64").toString("utf8"),
    ).toBe(`${NOTES}\n`);
    expect(readFileSync(join(root, CHECKSUMS_FILE), "utf8")).toBe(
      recordedChecksums(),
    );
    expect(result.outputs).toBe(`commit=${RECORD}\n`);
  });

  it("refuses to commit notes whose media do not answer without a login", () => {
    project();

    const result = runWith(["record", "dist"], {
      env: { MERGE, VERSION },
      statusOf: () => 404,
    });

    expect(result.code).toBe(1);
    expect(result.err[0]).toMatch(
      /^✗ \d+ media of the notes do(?:es)? not answer without a login/u,
    );
    expect(result.calls.some(([name]) => name === "commitFiles")).toBe(false);
  });

  it("checks main again right before the commit and refuses when it moved", () => {
    project();

    const result = runWith(["record", "dist"], {
      env: { MERGE, VERSION },
      state: { head: "c".repeat(40) },
    });

    expect(result.code).toBe(1);
    expect(result.err.join("\n")).toContain(
      "main moved past the merge aaaaaaa of #12 to ccccccc, which is not the record",
    );
    expect(result.calls.some(([name]) => name === "commitFiles")).toBe(false);
  });

  it("refuses a commit over the merge whose headline is not the record of the version", () => {
    project();

    const result = runWith(["record", "dist"], {
      env: { MERGE, VERSION },
      state: {
        head: RECORD,
        commits: { [RECORD]: { parents: [MERGE], headline: "other work" } },
      },
    });

    expect(result.code).toBe(1);
    expect(result.calls.some(([name]) => name === "commitFiles")).toBe(false);
  });

  it("skips the commit when main already holds the record of the version", () => {
    project();

    const result = runWith(["record", "dist"], {
      env: { MERGE, VERSION },
      state: {
        head: RECORD,
        commits: {
          [RECORD]: { parents: [MERGE], headline: recordHeadline(VERSION) },
        },
      },
    });

    expect(result.code).toBe(0);
    expect(result.calls.some(([name]) => name === "commitFiles")).toBe(false);
    expect(result.outputs).toBe(`commit=${RECORD}\n`);
    expect(result.out).toContain(
      `✓ v${VERSION} is already recorded in bbbbbbb`,
    );
  });
});

describe("release", () => {
  const env = { COMMIT: RECORD, VERSION, PRERELEASE: "true" };

  it("refuses to create the Release when a media of the notes does not answer without a login", () => {
    project();

    const result = runWith(["release", "dist"], {
      env,
      statusOf: () => 404,
    });

    expect(result.code).toBe(1);
    expect(result.err[0]).toMatch(
      /^✗ \d+ media of the notes do(?:es)? not answer without a login/u,
    );
    expect(result.calls.some(([name]) => name === "createDraft")).toBe(false);
  });

  it("creates the draft at the recorded commit with every asset, then publishes it", () => {
    project();

    const result = runWith(["release", "dist"], { env });
    const names = result.calls.map(([name]) => name);
    const [, draft] = result.calls.find(([name]) => name === "createDraft");

    expect(result.code).toBe(0);
    expect(names.slice(-2)).toEqual(["createDraft", "publish"]);
    expect(draft).toMatchObject({
      tag: `v${VERSION}`,
      target: RECORD,
      title: `v${VERSION}`,
      prerelease: true,
    });
    expect(readFileSync(draft.notesFile, "utf8")).toBe(`${NOTES}\n`);
    expect(draft.files.map((file) => file.split("/").at(-1))).toEqual([
      ...CHECKED.flatMap((asset) => [asset, `${asset}.sha256`]),
      "checksums.txt",
    ]);
    expect(RELEASE_ASSETS).toContain("install.ps1.sha256");
    expect(result.calls.at(-1)).toEqual([
      "publish",
      { tag: `v${VERSION}`, latest: false },
    ]);
  });

  it("publishes a stable version as the latest release", () => {
    project("0.2.0");

    const result = runWith(["release", "dist"], {
      env: { COMMIT: RECORD, VERSION: "0.2.0", PRERELEASE: "false" },
      state: {
        pullRequest: pullRequest({ headRefName: "release/v0.2.0" }),
        checksumsAt: recordedChecksums("0.2.0"),
      },
    });

    expect(result.calls.at(-1)).toEqual([
      "publish",
      { tag: "v0.2.0", latest: true },
    ]);
  });

  it("reuses a draft of the version: fixes its target and notes and uploads the assets again", () => {
    project();

    const result = runWith(["release", "dist"], {
      env,
      state: { release: { draft: true } },
    });
    const names = result.calls.map(([name]) => name);

    expect(result.code).toBe(0);
    expect(names).toContain("editDraft");
    expect(names).toContain("upload");
    expect(names).not.toContain("createDraft");
    expect(names.at(-1)).toBe("publish");
  });

  it("ships the checksums.txt of the recorded commit", () => {
    project();

    const result = runWith(["release", "dist"], { env });
    const [, draft] = result.calls.find(([name]) => name === "createDraft");
    const shipped = draft.files.find((file) => file.endsWith("checksums.txt"));

    expect(result.calls).toContainEqual(["fileAt", RECORD, CHECKSUMS_FILE]);
    expect(readFileSync(shipped, "utf8")).toBe(recordedChecksums());
  });

  it("refuses binaries that do not match the checksums of the recorded commit, which a new build gives", () => {
    project();
    writeFileSync(join(assets, "bcct-linux-x64"), "rebuilt");
    writeFileSync(
      join(assets, "bcct-linux-x64.sha256"),
      `${sha256("rebuilt")}  bcct-linux-x64\n`,
    );

    const result = runWith(["release", "dist"], { env });

    expect(result.code).toBe(1);
    expect(result.err[0]).toContain(
      "bcct-linux-x64 does not match the checksum recorded",
    );
    expect(result.calls.some(([name]) => name === "createDraft")).toBe(false);
  });

  it("refuses an install script that does not match the checksums of the recorded commit", () => {
    project();
    writeFileSync(join(assets, "install.sh"), "edited");

    const result = runWith(["release", "dist"], { env });

    expect(result.code).toBe(1);
    expect(result.err[0]).toContain(
      "install.sh does not match the checksum recorded",
    );
    expect(result.calls.some(([name]) => name === "createDraft")).toBe(false);
  });

  it("refuses a version that was published in the meantime", () => {
    project();

    const result = runWith(["release", "dist"], {
      env,
      state: { release: { draft: false } },
    });

    expect(result.code).toBe(1);
    expect(result.err[0]).toContain(`v${VERSION} is already published`);
  });
});

describe("stable", () => {
  const OLD = "c".repeat(40);
  const stableEnv = { VERSION: "0.2.0", COMMIT: RECORD };
  const moves = (calls) =>
    calls.filter(([name]) => name === "createBranch" || name === "moveBranch");

  it("moves stable forward to the verified record of a stable version, only after checking that stable is behind it", () => {
    const result = runWith(["stable"], {
      env: stableEnv,
      state: { stableHead: OLD },
    });

    expect(result.code).toBe(0);
    expect(result.calls).toContainEqual(["branchHeadIfAny", "stable"]);
    expect(result.calls).toContainEqual(["compare", OLD, RECORD]);
    expect(moves(result.calls)).toEqual([["moveBranch", "stable", RECORD]]);
    expect(result.out).toEqual([
      "✓ stable moved from ccccccc to bbbbbbb, the record of v0.2.0",
    ]);
  });

  it("creates stable at the record when the first stable version finds no stable branch", () => {
    const result = runWith(["stable"], {
      env: stableEnv,
      state: { stableHead: null },
    });

    expect(result.code).toBe(0);
    expect(moves(result.calls)).toEqual([["createBranch", "stable", RECORD]]);
    expect(result.out).toEqual([
      "✓ stable created at bbbbbbb, the record of v0.2.0",
    ]);
  });

  it("leaves stable alone when it already is at the record, so a re-run goes through", () => {
    const result = runWith(["stable"], {
      env: stableEnv,
      state: { stableHead: RECORD },
    });

    expect(result.code).toBe(0);
    expect(moves(result.calls)).toEqual([]);
    expect(result.calls.some(([name]) => name === "compare")).toBe(false);
    expect(result.out).toEqual([
      "✓ stable is already at bbbbbbb, the record of v0.2.0",
    ]);
  });

  it.each(["behind", "diverged", "identical"])(
    "refuses to move stable when the record is not ahead of it (%s), since stable only moves forward",
    (status) => {
      const result = runWith(["stable"], {
        env: stableEnv,
        state: { stableHead: OLD, compareStatus: status },
      });

      expect(result.code).toBe(1);
      expect(moves(result.calls)).toEqual([]);
      expect(result.err).toEqual([
        `✗ stable at ccccccc is not behind bbbbbbb, the record of v0.2.0 (the compare says ${status}): stable only moves forward, so find what moved it`,
      ]);
    },
  );

  it("refuses a pre-release, whose testers follow its tag and never stable", () => {
    const result = runWith(["stable"], {
      env: { VERSION, COMMIT: RECORD },
      state: { stableHead: OLD },
    });

    expect(result.code).toBe(1);
    expect(result.calls.some(([name]) => name === "branchHeadIfAny")).toBe(
      false,
    );
    expect(result.err).toEqual([
      `✗ v${VERSION} is a pre-release, which never moves stable`,
    ]);
  });

  it("names the branch that the setup registers for a stable version", () => {
    expect(
      readFileSync(join(ROOT, "rust/crates/bcct/src/install.rs"), "utf8"),
    ).toContain('const STABLE_REF: &str = "stable";');
  });

  it("never reads unstable, which moves on its own command", () => {
    const result = runWith(["stable"], {
      env: stableEnv,
      state: { stableHead: OLD, unstableHead: OLD },
    });

    expect(result.code).toBe(0);
    expect(result.calls).not.toContainEqual(["branchHeadIfAny", "unstable"]);
  });
});

describe("unstable", () => {
  const OLD = "c".repeat(40);
  const NEWER = "d".repeat(40);
  const unstableEnv = (version) => ({ VERSION: version, COMMIT: RECORD });
  const moves = (calls) =>
    calls.filter(([name]) => name === "createBranch" || name === "moveBranch");

  it.each(["0.2.0-alpha.1", "0.2.0-beta.1", "0.2.0-rc.1", "0.2.0"])(
    "moves unstable forward to the verified record of v%s, only after checking that unstable is behind it",
    (version) => {
      const result = runWith(["unstable"], {
        env: unstableEnv(version),
        state: { unstableHead: OLD, stableHead: NEWER },
      });

      expect(result.code).toBe(0);
      expect(result.calls).toContainEqual(["branchHeadIfAny", "unstable"]);
      expect(result.calls).not.toContainEqual(["branchHeadIfAny", "stable"]);
      expect(result.calls).toContainEqual(["compare", OLD, RECORD]);
      expect(moves(result.calls)).toEqual([["moveBranch", "unstable", RECORD]]);
      expect(result.out).toEqual([
        `✓ unstable moved from ccccccc to bbbbbbb, the record of v${version}`,
      ]);
    },
  );

  it("creates unstable at the record when the first version finds no unstable branch", () => {
    const result = runWith(["unstable"], {
      env: unstableEnv(VERSION),
      state: { unstableHead: null },
    });

    expect(result.code).toBe(0);
    expect(result.calls.some(([name]) => name === "compare")).toBe(false);
    expect(moves(result.calls)).toEqual([["createBranch", "unstable", RECORD]]);
    expect(result.out).toEqual([
      `✓ unstable created at bbbbbbb, the record of v${VERSION}`,
    ]);
  });

  it("leaves unstable alone when it already is at the record, so a re-run goes through", () => {
    const result = runWith(["unstable"], {
      env: unstableEnv(VERSION),
      state: { unstableHead: RECORD },
    });

    expect(result.code).toBe(0);
    expect(moves(result.calls)).toEqual([]);
    expect(result.calls.some(([name]) => name === "compare")).toBe(false);
    expect(result.out).toEqual([
      `✓ unstable is already at bbbbbbb, the record of v${VERSION}`,
    ]);
  });

  it("leaves unstable on a newer version that already passed the record, never moving it back", () => {
    const result = runWith(["unstable"], {
      env: unstableEnv(VERSION),
      state: { unstableHead: NEWER, compareStatus: "behind" },
    });

    expect(result.code).toBe(0);
    expect(result.calls).toContainEqual(["compare", NEWER, RECORD]);
    expect(moves(result.calls)).toEqual([]);
    expect(result.out).toEqual([
      `✓ unstable at ddddddd is already past bbbbbbb, the record of v${VERSION}, and never moves back`,
    ]);
    expect(result.err).toEqual([]);
  });

  it.each(["diverged", "identical"])(
    "refuses to move unstable when the record is neither ahead of it nor behind it (%s)",
    (status) => {
      const result = runWith(["unstable"], {
        env: unstableEnv(VERSION),
        state: { unstableHead: OLD, compareStatus: status },
      });

      expect(result.code).toBe(1);
      expect(moves(result.calls)).toEqual([]);
      expect(result.out).toEqual([]);
      expect(result.err).toEqual([
        `✗ unstable at ccccccc is not behind bbbbbbb, the record of v${VERSION} (the compare says ${status}): unstable only moves forward, so find what moved it`,
      ]);
    },
  );

  it("fails without moving when GitHub does not answer for unstable", () => {
    const result = runWith(["unstable"], {
      env: unstableEnv(VERSION),
      state: { branchError: "gh api of unstable failed: HTTP 502" },
    });

    expect(result.code).toBe(1);
    expect(moves(result.calls)).toEqual([]);
    expect(result.err).toEqual(["✗ gh api of unstable failed: HTTP 502"]);
  });

  it.each(["", "next"])(
    "refuses the invalid version %j before reading unstable",
    (version) => {
      const result = runWith(["unstable"], { env: unstableEnv(version) });

      expect(result.code).toBe(1);
      expect(result.calls.some(([name]) => name === "branchHeadIfAny")).toBe(
        false,
      );
      expect(result.err).toEqual([`✗ invalid version: ${version}`]);
    },
  );

  it("names the branch that the setup registers for the unstable update mode", () => {
    expect(
      readFileSync(join(ROOT, "rust/crates/bcct/src/install.rs"), "utf8"),
    ).toContain('const UNSTABLE_REF: &str = "unstable";');
  });
});

describe("run", () => {
  it.each([
    [[]],
    [["record"]],
    [["release"]],
    [["stable", "x"]],
    [["unstable", "x"]],
    [["nope"]],
  ])("a usage error exits 2 (%j)", (args) => {
    const result = runWith(args);

    expect(result.code).toBe(2);
    expect(result.err).toEqual([
      "usage: npm run release:publish -- plan | record <assets folder> | release <assets folder> | stable | unstable",
    ]);
  });

  it("keeps the notes record out of prettier and typos, since the release commits it through the API as the literal notes of the pull request, pt-br included", () => {
    expect(readFileSync(join(ROOT, ".prettierignore"), "utf8")).toMatch(
      /^docs\/releases\/$/mu,
    );
    expect(readFileSync(join(ROOT, "_typos.toml"), "utf8")).toContain(
      '"docs/releases/"',
    );
  });

  it("is the release:publish npm script", () => {
    const { scripts } = JSON.parse(
      readFileSync(join(ROOT, "package.json"), "utf8"),
    );

    expect(scripts["release:publish"]).toBe("node scripts/release-publish.mjs");
  });
});
