import {
  cpSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import czConfig from "../../cz.config.mjs";
import { validateCommitMessage } from "../../.husky/lib/validate-commit-msg.mjs";
import { buildAnnouncements } from "../release-announce.mjs";
import {
  BLOCK_END,
  ENGLISH_BLOCK,
  PORTUGUESE_BLOCK,
  notesSkeleton,
} from "../release-notes-layout.mjs";
import {
  DRAFT_MARK,
  NOTES_END,
  NOTES_START,
  draftFromCliff,
  notesFrom,
  notesProblem,
  prepareRelease,
  pullRequestBody,
  collectReleased,
  mediaStatus,
  npmVersions,
  releaseBranch,
  run,
} from "../release-pr.mjs";
import { VERSION_FILES, readVersions, setVersion } from "../version.mjs";
import { recordedOpeningRender as render } from "./fixtures/opening-renders.mjs";
import { visibleLengthOf } from "./fixtures/visible-length.mjs";

const ROOT = join(import.meta.dirname, "..", "..");
const HEAD = "a".repeat(40);
const CLIFF = [
  "",
  "## 0.1.0-alpha.2",
  "",
  "### Features",
  "",
  "- **telegram:** Send the voice transcription back",
  "",
].join("\n");

let root;

function copyProject(version) {
  for (const file of VERSION_FILES) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    cpSync(join(ROOT, file), join(root, file));
  }
  setVersion(root, version);
}

function fakeGithub({
  refs = [],
  failOn = null,
  body = "",
  comments = [],
} = {}) {
  const calls = [];
  const fail = (step) => {
    if (failOn === step) {
      throw new Error(`${step} failed`);
    }
  };

  return {
    calls,
    refExists: (ref) => refs.includes(ref),
    createBranch: (name, sha) => {
      calls.push(["createBranch", name, sha]);
      fail("createBranch");
    },
    deleteBranch: (name) => {
      calls.push(["deleteBranch", name]);
    },
    commitFiles: (commit) => {
      calls.push(["commitFiles", commit]);
      fail("commitFiles");
    },
    openPullRequest: (pullRequest) => {
      calls.push(["openPullRequest", pullRequest]);
      fail("openPullRequest");

      return "https://github.com/owner/repo/pull/7";
    },
    pullRequestBody: (number) => {
      calls.push(["pullRequestBody", number]);

      return body;
    },
    pullRequestComments: (number) => {
      calls.push(["pullRequestComments", number]);

      return comments;
    },
    commentPullRequest: (number, comment) => {
      calls.push(["commentPullRequest", number, comment]);
      fail("commentPullRequest");
    },
  };
}

function sources(versions = [], warnings = [], published = versions) {
  return () => ({ versions, warnings, published });
}

function prepare(target, github, { released = sources() } = {}) {
  const asked = [];

  const result = prepareRelease({
    target,
    root,
    head: () => HEAD,
    bumped: () => {
      asked.push("bumped");

      return "0.2.0";
    },
    notes: (tag) => {
      asked.push(`notes ${tag}`);

      return CLIFF;
    },
    released,
    github,
  });

  return { result, asked };
}

const NOTES_VERSION = "0.1.0-alpha.2";
const ATTACHMENT = (name) =>
  `https://github.com/user-attachments/assets/${name}`;
const TOP_IMAGE = `![v${NOTES_VERSION}](${ATTACHMENT("gif-en")})`;
const OPENINGS = [
  `<!-- opening @bcct_tips_prereleases: ${ATTACHMENT("pre-en")} -->`,
  `<!-- opening @bcct_tips_prelancamentos: ${ATTACHMENT("pre-pt")} -->`,
];
const withOpenings = (body, version = NOTES_VERSION) =>
  body
    .replaceAll(
      /<!-- opening (@\w+): -->/gu,
      (_line, chat) => `<!-- opening ${chat}: ${ATTACHMENT(chat.slice(1))} -->`,
    )
    .replace(
      NOTES_START,
      `${NOTES_START}\n![v${version}](${ATTACHMENT("gif-en")})`,
    );
const WRITTEN_NOTES = [
  TOP_IMAGE,
  ...OPENINGS,
  "",
  ENGLISH_BLOCK,
  "### 📋 Summary",
  "- x",
  BLOCK_END,
  PORTUGUESE_BLOCK,
  "### 📋 Resumo",
  "- x",
  BLOCK_END,
].join("\n");

function notesBody(notes) {
  return `${NOTES_START}\n${notes}\n${NOTES_END}\n\nText outside the notes.`;
}

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "bcct-release-pr-"));
});

afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

describe("releaseBranch", () => {
  it("is release/v<version>, the branch the hooks and the title check let through", () => {
    expect(releaseBranch("0.1.0-alpha.1")).toBe("release/v0.1.0-alpha.1");
  });
});

describe("draftFromCliff", () => {
  it("drops the version heading, which the Release carries as its name, and the blank lines around", () => {
    expect(draftFromCliff(CLIFF)).toBe(
      "### Features\n\n- **telegram:** Send the voice transcription back",
    );
  });

  it("is empty when git-cliff has nothing but the heading", () => {
    expect(draftFromCliff("\n## 0.1.0-alpha.2\n\n")).toBe("");
  });

  it("keeps a text without the heading as it is, trimmed", () => {
    expect(draftFromCliff("\n### Bug fixes\n- x\n")).toBe("### Bug fixes\n- x");
  });
});

describe("pullRequestBody", () => {
  const body = pullRequestBody("0.1.0-alpha.2", "### Features\n- x");

  it("opens with the skeleton of the notes between the markers, marked as a draft, with the draft in the English block", () => {
    expect(
      body.startsWith(
        `${NOTES_START}\n${notesSkeleton("### Features\n- x", "0.1.0-alpha.2")}\n${NOTES_END}\n`,
      ),
    ).toBe(true);
    expect(notesFrom(body).startsWith(DRAFT_MARK)).toBe(true);
  });

  it("explains outside the markers how the draft becomes the notes and where they go on merge", () => {
    const outside = body.slice(body.indexOf(NOTES_END) + NOTES_END.length);

    expect(outside).toContain("/release-notes");
    expect(outside).toContain(DRAFT_MARK);
    expect(outside).toContain("Release notes");
    expect(outside).toContain("v0.1.0-alpha.2");
    expect(outside).toContain("docs/releases/0.1.0/alpha.2.md");
  });

  it("keeps the draft mark when git-cliff found nothing, so the check still asks for the notes", () => {
    const empty = pullRequestBody("0.1.0-alpha.2", "");

    expect(notesFrom(empty)).toBe(notesSkeleton("", "0.1.0-alpha.2"));
    expect(notesProblem(empty, "0.1.0-alpha.2")).toContain(
      "the notes are still the git-cliff draft",
    );
  });
});

describe("notesFrom", () => {
  it("reads only the text between the markers, trimmed", () => {
    expect(notesFrom(notesBody("\n### 📋 Summary\n- x\n"))).toBe(
      "### 📋 Summary\n- x",
    );
  });

  it("reads a description edited on GitHub, which saves the lines with CRLF", () => {
    expect(
      notesFrom(`${NOTES_START}\r\n### 📋 Summary\r\n- x\r\n${NOTES_END}\r\n`),
    ).toBe("### 📋 Summary\n- x");
  });

  it.each([
    ["without the start marker", `### 📋 Summary\n${NOTES_END}`],
    ["without the end marker", `${NOTES_START}\n### 📋 Summary`],
    ["with the markers swapped", `${NOTES_END}\nx\n${NOTES_START}`],
    [
      "with a marker twice",
      `${NOTES_START}\nx\n${NOTES_END}\n${NOTES_START}\ny\n${NOTES_END}`,
    ],
    ["empty", ""],
    ["missing", null],
  ])("refuses a description %s", (_case, body) => {
    expect(() => notesFrom(body)).toThrow(
      `the description needs the notes between one ${NOTES_START} and one ${NOTES_END}`,
    );
  });
});

describe("notesProblem", () => {
  const EMPTY = "the notes are empty: write them with /release-notes";

  it("lets written notes through", () => {
    expect(
      notesProblem(notesBody(WRITTEN_NOTES), NOTES_VERSION, { render }),
    ).toBeNull();
  });

  it("stops notes without the Portuguese block, which the release needs to build the feature docs", () => {
    const englishOnly = [
      ENGLISH_BLOCK,
      "### 📋 Summary",
      "- x",
      BLOCK_END,
    ].join("\n");

    expect(notesProblem(notesBody(englishOnly), NOTES_VERSION)).toBe(
      `the notes have no ${PORTUGUESE_BLOCK} block: write them with /release-notes`,
    );
  });

  it("stops the skeleton without notes once the draft mark is deleted", () => {
    const skeleton = pullRequestBody(NOTES_VERSION, "").replace(
      `${DRAFT_MARK}\n`,
      "",
    );

    expect(notesProblem(skeleton, NOTES_VERSION)).toBe(EMPTY);
  });

  it("stops the skeleton with its openings filled and no notes written", () => {
    const skeleton = withOpenings(
      pullRequestBody(NOTES_VERSION, "").replace(`${DRAFT_MARK}\n`, ""),
    );

    expect(notesProblem(skeleton, NOTES_VERSION)).toBe(EMPTY);
  });

  it("stops the skeleton whose git-cliff draft was deleted with its blank lines left", () => {
    const skeleton = pullRequestBody(NOTES_VERSION, "### Features\n- x")
      .replace(`${DRAFT_MARK}\n`, "")
      .replace("### Features\n- x", "");

    expect(notesProblem(skeleton, NOTES_VERSION)).toBe(EMPTY);
  });

  it("stops notes whose language blocks hold only a multi-line comment", () => {
    const comment = "<!--\nTODO\n-->";
    const notes = [
      TOP_IMAGE,
      ...OPENINGS,
      "",
      ENGLISH_BLOCK,
      comment,
      BLOCK_END,
      PORTUGUESE_BLOCK,
      comment,
      BLOCK_END,
    ].join("\n");

    expect(notesProblem(notesBody(notes), NOTES_VERSION)).toBe(EMPTY);
  });

  it("keeps the text that follows a multi-line comment as written notes", () => {
    const notes = [
      TOP_IMAGE,
      ...OPENINGS,
      "",
      ENGLISH_BLOCK,
      "<!--\nTODO\n-->",
      "- x",
      BLOCK_END,
      PORTUGUESE_BLOCK,
      "- x",
      BLOCK_END,
    ].join("\n");

    expect(
      notesProblem(notesBody(notes), NOTES_VERSION, { render }),
    ).toBeNull();
  });

  it("stops the empty skeleton with a trailing space added", () => {
    const skeleton = pullRequestBody(NOTES_VERSION, "")
      .replace(`${DRAFT_MARK}\n`, "")
      .replace("</details>", "</details> ");

    expect(notesProblem(skeleton, NOTES_VERSION)).toBe(EMPTY);
  });

  it("stops notes that keep only the alerts, whatever version the install alert names", () => {
    const skeleton = pullRequestBody("0.3.0-beta.2", "")
      .replace(`${DRAFT_MARK}\n`, "")
      .replace("@beta", "@next");

    expect(notesProblem(skeleton, "0.3.0-beta.2")).toBe(EMPTY);
  });

  it("stops the empty skeleton whose block markers were split over lines", () => {
    const skeleton = pullRequestBody(NOTES_VERSION, "")
      .replace(`${DRAFT_MARK}\n`, "")
      .replace("<details><summary>", "<details>\n<summary>");

    expect(notesProblem(skeleton, NOTES_VERSION)).toBe(EMPTY);
  });

  it("stops notes that keep the alerts but lost both language blocks", () => {
    const alertsOnly = notesSkeleton("", NOTES_VERSION)
      .replace(`${DRAFT_MARK}\n`, "")
      .split("\n")
      .filter((line) => line.startsWith(">") || line === "")
      .join("\n");

    expect(notesProblem(notesBody(alertsOnly), NOTES_VERSION)).toBe(EMPTY);
  });

  it("lets notes written into the skeleton with its openings through", () => {
    const written = withOpenings(
      pullRequestBody(NOTES_VERSION, "### 📋 Summary\n- x").replace(
        `${DRAFT_MARK}\n`,
        "",
      ),
    );

    expect(notesProblem(written, NOTES_VERSION, { render })).toBeNull();
  });

  it("stops notes written into the skeleton without the opening animations", () => {
    const written = pullRequestBody(
      NOTES_VERSION,
      "### 📋 Summary\n- x",
    ).replace(`${DRAFT_MARK}\n`, "");

    expect(notesProblem(written, NOTES_VERSION)).toBe(
      "the notes have no opening animation for @bcct_tips_prereleases, @bcct_tips_prelancamentos: attach the MP4 of each as <!-- opening <channel>: <url> --> with /release-notes",
    );
  });

  it("stops the notes of a stable that have only the pre-release openings", () => {
    expect(notesProblem(notesBody(WRITTEN_NOTES), "0.1.0")).toBe(
      "the notes have no opening animation for @bcct_tips, @bcct_tips_br: attach the MP4 of each as <!-- opening <channel>: <url> --> with /release-notes",
    );
  });

  it("stops the git-cliff draft while its mark is there", () => {
    expect(
      notesProblem(
        withOpenings(pullRequestBody(NOTES_VERSION, "### Features\n- x")),
        NOTES_VERSION,
      ),
    ).toBe(
      `the notes are still the git-cliff draft: write them with /release-notes, or edit the description and delete the ${DRAFT_MARK} line`,
    );
  });

  it("stops empty notes", () => {
    expect(notesProblem(notesBody("  \n "), NOTES_VERSION)).toBe(EMPTY);
  });

  it("stops a description without the markers", () => {
    expect(notesProblem("### 📋 Summary", NOTES_VERSION)).toBe(
      `the description needs the notes between one ${NOTES_START} and one ${NOTES_END}`,
    );
  });

  it("stops written notes whose media do not answer without a login", () => {
    expect(
      notesProblem(notesBody(WRITTEN_NOTES), NOTES_VERSION, {
        render,
        statusOf: (url) => (url === ATTACHMENT("pre-pt") ? 404 : 200),
      }),
    ).toBe(
      [
        "1 media of the notes does not answer without a login, and the announcement downloads it that way:",
        `  ${ATTACHMENT("pre-pt")} (404)`,
        "  GitHub keeps an attachment private until a published comment or description shows it: run npm run release:pr -- show-media with the pull request in PR_NUMBER, then edit the description to run this check again",
      ].join("\n"),
    );
  });

  it("asks the media only once the openings are right", () => {
    const asked = [];

    expect(
      notesProblem(notesBody(WRITTEN_NOTES), "0.1.0", {
        render,
        statusOf: (url) => {
          asked.push(url);

          return 404;
        },
      }),
    ).toContain("the notes have no opening animation for @bcct_tips");
    expect(asked).toEqual([]);
  });

  it("lets written notes through when every media answers without a login", () => {
    expect(
      notesProblem(notesBody(WRITTEN_NOTES), NOTES_VERSION, {
        render,
        statusOf: () => 200,
      }),
    ).toBeNull();
  });
});

describe("mediaStatus", () => {
  it("asks curl for the status code without a login, following redirects", () => {
    const calls = [];
    const statusOf = mediaStatus((file, args) => {
      calls.push([file, args]);

      return "206";
    });

    expect(statusOf(ATTACHMENT("a"))).toBe(206);
    expect(calls).toEqual([
      [
        "curl",
        [
          "--disable",
          "--globoff",
          "--silent",
          "--location",
          "--range",
          "0-0",
          "--max-time",
          "30",
          "--output",
          "/dev/null",
          "--write-out",
          "%{http_code}",
          ATTACHMENT("a"),
        ],
      ],
    ]);
  });

  it("passes a URL with brackets and braces to curl as it is, with globbing off", () => {
    const calls = [];
    const url = "https://example.com/demo[1-2]{a,b}.gif";

    mediaStatus((_file, args) => {
      calls.push(args);

      return "206";
    })(url);

    expect(calls[0].slice(0, 2)).toEqual(["--disable", "--globoff"]);
    expect(calls[0].at(-1)).toBe(url);
  });

  it("gives 0 when curl fails", () => {
    const statusOf = mediaStatus(() => {
      throw new Error("could not resolve host");
    });

    expect(statusOf(ATTACHMENT("a"))).toBe(0);
  });
});

describe("prepareRelease", () => {
  it("moves the stage, opens the branch on the checked-out commit, commits the version files and opens the pull request with the draft", () => {
    copyProject("0.1.0-alpha.1");
    const github = fakeGithub();

    const { result, asked } = prepare("alpha", github, {
      released: sources(["0.1.0-alpha.1"]),
    });

    expect(result).toEqual({
      version: "0.1.0-alpha.2",
      branch: "release/v0.1.0-alpha.2",
      url: "https://github.com/owner/repo/pull/7",
      warnings: [],
    });
    expect(asked).toEqual(["notes v0.1.0-alpha.2"]);
    expect(readVersions(root).map(({ version }) => version)).toEqual(
      readVersions(root).map(() => "0.1.0-alpha.2"),
    );
    expect(github.calls.map(([name]) => name)).toEqual([
      "createBranch",
      "commitFiles",
      "openPullRequest",
    ]);
    expect(github.calls[0]).toEqual([
      "createBranch",
      "release/v0.1.0-alpha.2",
      HEAD,
    ]);

    const [, commit] = github.calls[1];

    expect(commit).toMatchObject({
      branch: "release/v0.1.0-alpha.2",
      expectedHead: HEAD,
      headline: "📦 build(root): release v0.1.0-alpha.2",
    });
    expect(commit.files.map(({ path }) => path)).toEqual(VERSION_FILES);
    for (const { path, contents } of commit.files) {
      expect({
        path,
        text: Buffer.from(contents, "base64").toString("utf8"),
      }).toEqual({
        path,
        text: readFileSync(join(root, path), "utf8"),
      });
    }

    expect(github.calls[2][1]).toEqual({
      base: "main",
      head: "release/v0.1.0-alpha.2",
      title: "Release v0.1.0-alpha.2",
      body: pullRequestBody("0.1.0-alpha.2", draftFromCliff(CLIFF)),
    });
  });

  it("lists the alphas a first beta gathers in the includes NOTE of the pull request", () => {
    copyProject("0.1.0-alpha.2");
    const github = fakeGithub();

    prepare("beta", github, {
      released: sources(["0.1.0-alpha.1", "0.1.0-alpha.2"]),
    });

    expect(github.calls[2][1].body).toBe(
      pullRequestBody("0.1.0-beta.1", draftFromCliff(CLIFF), [
        "0.1.0-alpha.1",
        "0.1.0-alpha.2",
      ]),
    );
    expect(github.calls[2][1].body).toContain(
      "📦 **Includes · Inclui:** [v0.1.0-alpha.1]",
    );
  });

  it("refuses a first beta that gathers an alpha without a published Release, writing nothing", () => {
    copyProject("0.1.0-alpha.2");
    const github = fakeGithub();

    expect(() =>
      prepare("beta", github, {
        released: sources(
          ["0.1.0-alpha.1", "0.1.0-alpha.2"],
          [],
          ["0.1.0-alpha.1"],
        ),
      }),
    ).toThrow(
      "v0.1.0-alpha.2 has no published Release: finish its release before preparing v0.1.0-beta.1",
    );
    expect(github.calls).toEqual([]);
    expect(readVersions(root)[0].version).toBe("0.1.0-alpha.2");
  });

  it("names every gathered version without a published Release", () => {
    copyProject("0.1.0-alpha.2");
    const github = fakeGithub();

    expect(() =>
      prepare("beta", github, {
        released: sources(["0.1.0-alpha.1", "0.1.0-alpha.2"], [], []),
      }),
    ).toThrow(
      "v0.1.0-alpha.1, v0.1.0-alpha.2 have no published Release: finish their releases before preparing v0.1.0-beta.1",
    );
    expect(github.calls).toEqual([]);
  });

  it("writes no includes NOTE for a version that gathers nothing", () => {
    copyProject("0.1.0-alpha.1");
    const github = fakeGithub();

    prepare("alpha", github, { released: sources(["0.1.0-alpha.1"]) });

    expect(github.calls[2][1].body).not.toContain("Includes");
  });

  it("writes a commit message the commit-msg hook accepts", () => {
    copyProject("0.1.0-alpha.1");
    const github = fakeGithub();

    prepare("alpha", github, { released: sources(["0.1.0-alpha.1"]) });

    const [, { headline, body }] = github.calls[1];

    expect(validateCommitMessage(`${headline}\n\n${body}\n`, czConfig)).toEqual(
      [],
    );
  });

  it("asks git-cliff for the bump from a stable version", () => {
    copyProject("0.1.0");
    const github = fakeGithub();

    const { result, asked } = prepare("alpha", github, {
      released: sources(["0.1.0"]),
    });

    expect(result.version).toBe("0.2.0-alpha.1");
    expect(asked).toEqual(["bumped", "notes v0.2.0-alpha.1"]);
  });

  it("takes an exact version instead of a stage, for the first release or a jump the stage does not give", () => {
    copyProject("0.1.0");
    const github = fakeGithub();

    const { result, asked } = prepare("0.1.0-alpha.1", github);

    expect(result.version).toBe("0.1.0-alpha.1");
    expect(asked).toEqual(["notes v0.1.0-alpha.1"]);
  });

  it("hands back the warnings of the sources that disagree", () => {
    copyProject("0.1.0-alpha.1");

    const { result } = prepare("alpha", fakeGithub(), {
      released: sources(["0.1.0-alpha.1"], ["v0.1.0-alpha.1 is in npm"]),
    });

    expect(result.warnings).toEqual(["v0.1.0-alpha.1 is in npm"]);
  });

  it.each([
    [
      "the version already came out",
      "alpha",
      ["0.1.0-alpha.2"],
      "v0.1.0-alpha.2 already exists",
    ],
    [
      "the exact version skips one",
      "0.3.0",
      ["0.1.0"],
      "v0.3.0 skips a version: the next one has the base 0.1.1, 0.2.0, 1.0.0",
    ],
    [
      "the exact version comes before one released",
      "0.1.0-alpha.1",
      ["0.1.0"],
      "v0.1.0-alpha.1 does not come after v0.1.0, the highest version released",
    ],
  ])("refuses when %s, writing nothing", (_case, target, released, message) => {
    copyProject("0.1.0-alpha.1");
    const github = fakeGithub();

    expect(() =>
      prepare(target, github, { released: sources(released) }),
    ).toThrow(message);
    expect(github.calls).toEqual([]);
    expect(readVersions(root)[0].version).toBe("0.1.0-alpha.1");
  });

  it("refuses when the branch of the version exists, writing nothing", () => {
    copyProject("0.1.0-alpha.1");
    const github = fakeGithub({ refs: ["heads/release/v0.1.0-alpha.2"] });

    expect(() =>
      prepare("alpha", github, { released: sources(["0.1.0-alpha.1"]) }),
    ).toThrow(
      "the branch release/v0.1.0-alpha.2 already exists: the version pull request opens once, so write its notes with /release-notes, or close it and delete the branch to prepare it again",
    );
    expect(github.calls).toEqual([]);
    expect(readVersions(root)[0].version).toBe("0.1.0-alpha.1");
  });

  it("refuses version files that disagree, before asking anything", () => {
    copyProject("0.1.0-alpha.1");
    const plugin = join(root, "plugins/bcct/.claude-plugin/plugin.json");
    writeFileSync(
      plugin,
      readFileSync(plugin, "utf8").replace(
        /"version": "[^"]+"/,
        '"version": "9.9.9"',
      ),
    );
    const github = fakeGithub();

    expect(() => prepare("alpha", github)).toThrow(
      "the version files disagree: npm run release:version -- check names them",
    );
    expect(github.calls).toEqual([]);
  });

  it.each(["commitFiles", "openPullRequest"])(
    "deletes the branch it opened when %s fails, so the next run can prepare again",
    (step) => {
      copyProject("0.1.0-alpha.1");
      const github = fakeGithub({ failOn: step });

      expect(() =>
        prepare("alpha", github, { released: sources(["0.1.0-alpha.1"]) }),
      ).toThrow(`${step} failed`);
      expect(github.calls.at(-1)).toEqual([
        "deleteBranch",
        "release/v0.1.0-alpha.2",
      ]);
    },
  );

  it("leaves nothing to delete when the branch itself was not created", () => {
    copyProject("0.1.0-alpha.1");
    const github = fakeGithub({ failOn: "createBranch" });

    expect(() =>
      prepare("alpha", github, { released: sources(["0.1.0-alpha.1"]) }),
    ).toThrow("createBranch failed");
    expect(github.calls.map(([name]) => name)).toEqual(["createBranch"]);
  });

  it("refuses an unknown stage", () => {
    copyProject("0.1.0-alpha.1");

    expect(() => prepare("gamma", fakeGithub())).toThrow(
      "unknown stage: gamma (use alpha, beta, rc or stable)",
    );
  });
});

describe("run", () => {
  function runWith(
    args,
    {
      env = {},
      github = fakeGithub(),
      released = sources(),
      statusOf = () => 200,
      waits = [],
    } = {},
  ) {
    const out = [];
    const err = [];
    const code = run(args, {
      root,
      env,
      head: () => HEAD,
      bumped: () => "0.2.0",
      notes: () => CLIFF,
      released,
      github,
      render,
      statusOf,
      wait: (ms) => waits.push(ms),
      out: (line) => out.push(line),
      err: (line) => err.push(line),
    });

    return { code, out, err };
  }

  function outputFiles() {
    const files = {
      GITHUB_OUTPUT: join(root, "output"),
      GITHUB_STEP_SUMMARY: join(root, "summary"),
    };

    writeFileSync(files.GITHUB_OUTPUT, "");
    writeFileSync(files.GITHUB_STEP_SUMMARY, "");

    return {
      env: files,
      output: () => readFileSync(files.GITHUB_OUTPUT, "utf8"),
      summary: () => readFileSync(files.GITHUB_STEP_SUMMARY, "utf8"),
    };
  }

  it("prepare prints the warnings, the version and the pull request", () => {
    copyProject("0.1.0-alpha.1");

    expect(
      runWith(["prepare", "alpha"], {
        released: sources(["0.1.0-alpha.1"], ["v0.1.0-alpha.1 is in npm"]),
      }),
    ).toEqual({
      code: 0,
      out: [
        "⚠ v0.1.0-alpha.1 is in npm",
        "✓ v0.1.0-alpha.2 prepared in release/v0.1.0-alpha.2: https://github.com/owner/repo/pull/7",
      ],
      err: [],
    });
  });

  it("prepare exits 1 with the reason", () => {
    copyProject("0.1.0-alpha.1");

    expect(
      runWith(["prepare", "alpha"], {
        released: sources(["0.1.0-alpha.2"]),
      }),
    ).toEqual({
      code: 1,
      out: [],
      err: ["✗ v0.1.0-alpha.2 already exists"],
    });
  });

  it.each([
    [
      "a minor that opens its base waits for approval",
      "0.1.0",
      "alpha",
      ["0.1.0"],
      { version: "0.2.0-alpha.1", bump: "minor", approval: "true" },
      "v0.1.0",
      "waits for your approval in Review deployments",
    ],
    [
      "a pre-release inside an open line goes straight on",
      "0.2.0-alpha.1",
      "beta",
      ["0.1.0", "0.2.0-alpha.1"],
      { version: "0.2.0-beta.1", bump: "minor", approval: "false" },
      "v0.2.0-alpha.1",
      "opens the pull request without approval",
    ],
    [
      "the first version waits for approval",
      "0.1.0",
      "0.1.0-alpha.1",
      [],
      { version: "0.1.0-alpha.1", bump: "minor", approval: "true" },
      "nothing released",
      "waits for your approval in Review deployments",
    ],
  ])(
    "plan writes the version, the bump and the approval for the next jobs: %s",
    (_case, current, target, released, values, from, next) => {
      copyProject(current);
      const files = outputFiles();

      expect(
        runWith(["plan", target], {
          env: files.env,
          released: sources(released),
        }),
      ).toEqual({
        code: 0,
        out: [`✓ v${values.version} (${values.bump}, from ${from}) ${next}`],
        err: [],
      });
      expect(files.output()).toBe(
        `version=${values.version}\nbump=${values.bump}\napproval=${values.approval}\n`,
      );
      expect(files.summary()).toBe(
        [
          `### Release v${values.version}`,
          "",
          "| From | To | Bump | Next |",
          "| --- | --- | --- | --- |",
          `| ${from} | v${values.version} | ${values.bump} | ${next} |`,
          "",
          "",
        ].join("\n"),
      );
    },
  );

  it("plan lists the warnings in the output and in the summary", () => {
    copyProject("0.1.0");
    const files = outputFiles();

    const { out } = runWith(["plan", "alpha"], {
      env: files.env,
      released: sources(["0.1.0"], ["v0.1.0 is in npm, but not in the tags"]),
    });

    expect(out[0]).toBe("⚠ v0.1.0 is in npm, but not in the tags");
    expect(files.summary()).toContain(
      "> ⚠ v0.1.0 is in npm, but not in the tags\n",
    );
  });

  it("plan exits 1 with the reason and writes nothing for the next jobs", () => {
    copyProject("0.1.0");
    const files = outputFiles();

    expect(
      runWith(["plan", "0.3.0"], {
        env: files.env,
        released: sources(["0.1.0"]),
      }),
    ).toEqual({
      code: 1,
      out: [],
      err: [
        "✗ v0.3.0 skips a version: the next one has the base 0.1.1, 0.2.0, 1.0.0",
      ],
    });
    expect(files.output()).toBe("");
    expect(files.summary()).toBe("");
  });

  it("plan only prints outside GitHub Actions, where the two files do not exist", () => {
    copyProject("0.1.0");

    expect(
      runWith(["plan", "alpha"], { released: sources(["0.1.0"]) }).code,
    ).toBe(0);
  });

  it("check-version passes a version branch whose files carry its version, still free and in order", () => {
    copyProject("0.1.0-alpha.2");

    expect(
      runWith(["check-version"], {
        env: { PR_BRANCH: "release/v0.1.0-alpha.2" },
        released: sources(["0.1.0-alpha.1"]),
      }),
    ).toEqual({
      code: 0,
      out: ["✓ v0.1.0-alpha.2 is free and comes in order"],
      err: [],
    });
  });

  it.each([
    [
      "the files carry another version",
      "0.1.0-alpha.1",
      "release/v0.1.0-alpha.2",
      [],
      "the version files are on 0.1.0-alpha.1, not on 0.1.0-alpha.2 of the branch release/v0.1.0-alpha.2",
    ],
    [
      "the version came out meanwhile",
      "0.1.0-alpha.2",
      "release/v0.1.0-alpha.2",
      ["0.1.0-alpha.2"],
      "v0.1.0-alpha.2 already exists",
    ],
    [
      "the branch is not a version branch",
      "0.1.0-alpha.2",
      "0042-x",
      [],
      "0042-x is not a version branch (release/v<version>)",
    ],
  ])(
    "check-version exits 1 when %s",
    (_case, current, branch, released, problem) => {
      copyProject(current);

      expect(
        runWith(["check-version"], {
          env: { PR_BRANCH: branch },
          released: sources(released),
        }),
      ).toEqual({ code: 1, out: [], err: [`✗ ${problem}`] });
    },
  );

  it("check-notes reads the description from PR_BODY and exits 0 on written notes", () => {
    expect(
      runWith(["check-notes"], {
        env: {
          PR_BODY: notesBody(WRITTEN_NOTES),
          PR_BRANCH: `release/v${NOTES_VERSION}`,
        },
      }),
    ).toEqual({ code: 0, out: ["✓ the release notes are written"], err: [] });
  });

  it("check-notes asks the openings of the version in PR_BRANCH", () => {
    expect(
      runWith(["check-notes"], {
        env: { PR_BODY: notesBody(WRITTEN_NOTES), PR_BRANCH: "release/v0.1.0" },
      }),
    ).toEqual({
      code: 1,
      out: [],
      err: [
        "✗ the notes have no opening animation for @bcct_tips, @bcct_tips_br: attach the MP4 of each as <!-- opening <channel>: <url> --> with /release-notes",
      ],
    });
  });

  describe("check-notes › the opening captions of a stable", () => {
    const STABLE = "0.2.0";
    const STABLE_CHATS = [
      "@bcct_tips",
      "@bcct_tips_br",
      "@bcct_tips_prereleases",
      "@bcct_tips_prelancamentos",
    ];
    const alphaCount = 10;
    const folderFile = (name) => `docs/releases/${STABLE}/${name}.md`;
    const alphaVersion = (index) => `${STABLE}-alpha.${index + 1}`;
    const captionNotes = ({
      version = STABLE,
      summary = "Faster.",
      items = [],
    }) =>
      [
        `![v${version}](${ATTACHMENT("gif-en")})`,
        ...(version.includes("-") ? STABLE_CHATS.slice(2) : STABLE_CHATS).map(
          (chat) => `<!-- opening ${chat}: ${ATTACHMENT(chat.slice(1))} -->`,
        ),
        "",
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
    const alphaFiles = () =>
      Object.fromEntries(
        Array.from({ length: alphaCount }, (_unused, index) => [
          folderFile(`alpha.${index + 1}`),
          captionNotes({ version: alphaVersion(index) }),
        ]),
      );
    const worstRecords = () =>
      Object.fromEntries(
        Array.from({ length: alphaCount }, (_unused, index) => [
          alphaVersion(index),
          {
            "@bcct_tips_prereleases": "https://t.me/bcct_tips_prereleases/1",
            "@bcct_tips_prelancamentos":
              "https://t.me/bcct_tips_prelancamentos/1",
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
          ...alphaFiles(),
          [folderFile("stable")]: captionNotes({ summary: "a" }),
        },
        worstRecords(),
      );

      return captionNotes({ summary: "a".repeat(1 + length - base) });
    }

    function checkWith(notes, files = {}) {
      for (const [path, text] of Object.entries(files)) {
        mkdirSync(dirname(join(root, path)), { recursive: true });
        writeFileSync(join(root, path), text);
      }

      return runWith(["check-notes"], {
        env: {
          PR_BODY: notesBody(notes),
          PR_BRANCH: `release/v${STABLE}`,
        },
      });
    }

    it("refuses a stable whose summary has no bullet, naming the language", () => {
      expect(checkWith(captionNotes({ summary: null }))).toEqual({
        code: 1,
        out: [],
        err: [
          "✗ the opening of @bcct_tips has no summary: write at least one bullet under ### 📋 Summary in the en-us part",
        ],
      });
    });

    it("lets a stable without pre-releases or ✨ items through with its summary", () => {
      expect(checkWith(captionNotes({}))).toEqual({
        code: 0,
        out: ["✓ the release notes are written"],
        err: [],
      });
    });

    it("refuses an Includes block over 1024 characters", () => {
      expect(checkWith(includesNotes(1025), alphaFiles())).toEqual({
        code: 1,
        out: [],
        err: [
          `✗ the opening of @bcct_tips has 1025 characters, over the 1024 Telegram takes in a caption: the Includes list of ${alphaCount} gathered versions pushes it over: shorten the summary`,
        ],
      });
    });

    it("lets an Includes block of exactly 1024 characters through", () => {
      expect(checkWith(includesNotes(1024), alphaFiles()).code).toBe(0);
    });

    const demoItemNotes = (length) => {
      const version = `${STABLE}-alpha.1`;
      const text = "x".repeat(length);

      return {
        version,
        notes: captionNotes({
          version,
          items: [{ en: text, pt: "y".repeat(length) }],
        }).replace(
          `- ✨ ${text}`,
          `- ✨ ${text}\n\n  ![demo](${ATTACHMENT("demo")})`,
        ),
      };
    };
    const checkPrerelease = ({ version, notes }) =>
      runWith(["check-notes"], {
        env: { PR_BODY: notesBody(notes), PR_BRANCH: `release/v${version}` },
      });

    it("refuses a ✨ item with a demo whose caption passes 1024 characters", () => {
      const result = checkPrerelease(demoItemNotes(1025));

      expect(result.code).toBe(1);
      expect(result.err).toHaveLength(1);
      expect(result.err[0]).toMatch(
        /^✗ the ✨ item ".+" of @bcct_tips_prereleases makes a caption of 1025 characters, over the 1024 Telegram takes$/u,
      );
    });

    it("lets a ✨ item caption of exactly 1024 characters through", () => {
      expect(checkPrerelease(demoItemNotes(1024)).code).toBe(0);
    });

    it("names the description, not a notes file, when the ✨ items do not pair", () => {
      const unpaired = captionNotes({ items: itemsOf(1) }).replace(
        "### 💬 Telegram channel\n",
        "### 💬 Telegram channel\n\n- ✨ An extra item.\n",
      );

      expect(checkWith(unpaired)).toEqual({
        code: 1,
        out: [],
        err: [
          `✗ the release notes of v${STABLE} in the description has 4 ✨ items in en-us and 3 in pt-br, which pair by order`,
        ],
      });
    });
  });

  it("check-notes asks every media without a login", () => {
    expect(
      runWith(["check-notes"], {
        env: {
          PR_BODY: notesBody(WRITTEN_NOTES),
          PR_BRANCH: `release/v${NOTES_VERSION}`,
        },
        statusOf: () => 404,
      }).err[0],
    ).toMatch(/^✗ 3 media of the notes do not answer without a login/u);
  });

  describe("show-media", () => {
    const PRIVATE = [ATTACHMENT("pre-en"), ATTACHMENT("pre-pt")];

    function statuses(privateUrls, { opensAfter = 1 } = {}) {
      const asked = {};

      return (url) => {
        asked[url] = (asked[url] ?? 0) + 1;

        return privateUrls.includes(url) && asked[url] <= opensAfter
          ? 404
          : 200;
      };
    }

    const ALL = [ATTACHMENT("gif-en"), ...PRIVATE];
    const mediaComment = (urls) =>
      [
        "The media of the release notes, shown here so GitHub serves them without a login to the announcement:",
        ...urls.flatMap((url) => ["", url]),
      ].join("\n");

    it("comments every media that only a hidden comment holds and waits until they answer", () => {
      const github = fakeGithub({ body: notesBody(WRITTEN_NOTES) });
      const waits = [];

      expect(
        runWith(["show-media"], {
          env: { PR_NUMBER: "97" },
          github,
          statusOf: statuses(PRIVATE),
          waits,
        }),
      ).toEqual({
        code: 0,
        out: [
          "✓ 2 media are shown in a new comment of #97, and the 3 answer without a login",
        ],
        err: [],
      });
      expect(github.calls).toEqual([
        ["pullRequestBody", "97"],
        ["pullRequestComments", "97"],
        ["commentPullRequest", "97", mediaComment(PRIVATE)],
      ]);
      expect(waits).toEqual([5000]);
    });

    it("comments a media that answers now, since it stops answering once no text shows it", () => {
      const github = fakeGithub({ body: notesBody(WRITTEN_NOTES) });

      expect(
        runWith(["show-media"], {
          env: { PR_NUMBER: "97" },
          github,
          statusOf: () => 206,
        }).code,
      ).toBe(0);
      expect(github.calls.at(-1)).toEqual([
        "commentPullRequest",
        "97",
        mediaComment(PRIVATE),
      ]);
    });

    it("comments only the media no earlier comment shows", () => {
      const github = fakeGithub({
        body: notesBody(WRITTEN_NOTES),
        comments: [`Shown before:\n\n${PRIVATE[0]}`],
      });

      runWith(["show-media"], { env: { PR_NUMBER: "97" }, github });

      expect(github.calls.at(-1)).toEqual([
        "commentPullRequest",
        "97",
        mediaComment([PRIVATE[1]]),
      ]);
    });

    it("comments a media an earlier comment holds only inside a hidden comment", () => {
      const github = fakeGithub({
        body: notesBody(WRITTEN_NOTES),
        comments: [
          `Earlier note <!-- ${PRIVATE[0]} -->\n<!--\n${PRIVATE[1]}\n-->`,
        ],
      });

      runWith(["show-media"], { env: { PR_NUMBER: "97" }, github });

      expect(github.calls.at(-1)).toEqual([
        "commentPullRequest",
        "97",
        mediaComment(PRIVATE),
      ]);
    });

    it("takes as hidden a media after a comment that never closes, and as shown one before it", () => {
      const github = fakeGithub({
        body: notesBody(WRITTEN_NOTES),
        comments: [`${PRIVATE[0]}\n<!-- unfinished\n${PRIVATE[1]}`],
      });

      runWith(["show-media"], { env: { PR_NUMBER: "97" }, github });

      expect(github.calls.at(-1)).toEqual([
        "commentPullRequest",
        "97",
        mediaComment([PRIVATE[1]]),
      ]);
    });

    it("leaves out of the comment the image the description already shows", () => {
      const github = fakeGithub({ body: notesBody(WRITTEN_NOTES) });

      runWith(["show-media"], { env: { PR_NUMBER: "97" }, github });

      expect(github.calls.at(-1)[2]).not.toContain(ALL[0]);
    });

    it("waits between checks while GitHub has not opened them yet", () => {
      const waits = [];

      expect(
        runWith(["show-media"], {
          env: { PR_NUMBER: "97" },
          github: fakeGithub({ body: notesBody(WRITTEN_NOTES) }),
          statusOf: statuses(PRIVATE, { opensAfter: 3 }),
          waits,
        }).code,
      ).toBe(0);
      expect(waits).toEqual([5000, 5000, 5000]);
    });

    it("exits 1 naming the media still private after a minute of checks", () => {
      const waits = [];

      expect(
        runWith(["show-media"], {
          env: { PR_NUMBER: "97" },
          github: fakeGithub({ body: notesBody(WRITTEN_NOTES) }),
          statusOf: (url) => (url === PRIVATE[1] ? 404 : 200),
          waits,
        }),
      ).toEqual({
        code: 1,
        out: [],
        err: [
          `✗ 1 media still does not answer without a login after the comment on #97:\n  ${PRIVATE[1]} (404)`,
        ],
      });
      expect(waits).toEqual(Array.from({ length: 11 }, () => 5000));
    });

    it("asks and comments only the https media of the description", () => {
      const asked = [];
      const github = fakeGithub({
        body: notesBody(`${WRITTEN_NOTES}\n  ![local](./demo.gif)`),
      });

      expect(
        runWith(["show-media"], {
          env: { PR_NUMBER: "97" },
          github,
          statusOf: (url) => {
            asked.push(url);

            return 200;
          },
        }).out,
      ).toEqual([
        "✓ 2 media are shown in a new comment of #97, and the 3 answer without a login",
      ]);
      expect(asked).not.toContain("./demo.gif");
      expect(github.calls.at(-1)).toEqual([
        "commentPullRequest",
        "97",
        mediaComment(PRIVATE),
      ]);
    });

    it("comments nothing when earlier comments show every media that answers", () => {
      const github = fakeGithub({
        body: notesBody(WRITTEN_NOTES),
        comments: [PRIVATE.join("\n")],
      });

      expect(
        runWith(["show-media"], { env: { PR_NUMBER: "97" }, github }),
      ).toEqual({
        code: 0,
        out: [
          "✓ the 3 media of #97 are shown in a comment and answer without a login",
        ],
        err: [],
      });
      expect(github.calls).toEqual([
        ["pullRequestBody", "97"],
        ["pullRequestComments", "97"],
      ]);
    });

    it("exits 1 when the description has no notes", () => {
      expect(
        runWith(["show-media"], {
          env: { PR_NUMBER: "97" },
          github: fakeGithub({ body: "no notes" }),
        }),
      ).toEqual({
        code: 1,
        out: [],
        err: [
          `✗ the description needs the notes between one ${NOTES_START} and one ${NOTES_END}`,
        ],
      });
    });

    it("exits 1 when the comment fails", () => {
      expect(
        runWith(["show-media"], {
          env: { PR_NUMBER: "97" },
          github: fakeGithub({
            body: notesBody(WRITTEN_NOTES),
            failOn: "commentPullRequest",
          }),
          statusOf: statuses(PRIVATE),
        }),
      ).toEqual({ code: 1, out: [], err: ["✗ commentPullRequest failed"] });
    });

    it.each([
      ["missing", undefined],
      ["not a number", "abc"],
    ])("exits 2 with the usage when PR_NUMBER is %s", (_case, number) => {
      expect(runWith(["show-media"], { env: { PR_NUMBER: number } }).code).toBe(
        2,
      );
    });
  });

  it("check-notes exits 1 with the problem", () => {
    expect(
      runWith(["check-notes"], {
        env: { PR_BODY: "", PR_BRANCH: `release/v${NOTES_VERSION}` },
      }),
    ).toEqual({
      code: 1,
      out: [],
      err: [
        `✗ the description needs the notes between one ${NOTES_START} and one ${NOTES_END}`,
      ],
    });
  });

  it.each([
    ["missing", undefined],
    ["not a version branch", "0033-feature"],
  ])("check-notes exits 1 when PR_BRANCH is %s", (_case, branch) => {
    expect(
      runWith(["check-notes"], {
        env: { PR_BODY: notesBody(WRITTEN_NOTES), PR_BRANCH: branch },
      }),
    ).toEqual({
      code: 1,
      out: [],
      err: [`✗ ${branch} is not a version branch (release/v<version>)`],
    });
  });

  it.each([
    [[]],
    [["prepare"]],
    [["plan"]],
    [["plan", "alpha", "x"]],
    [["check-version", "x"]],
    [["check-notes", "x"]],
    [["show-media", "x"]],
    [["publish"]],
  ])("a usage error exits 2 with the usage (%j)", (args) => {
    expect(runWith(args)).toEqual({
      code: 2,
      out: [],
      err: [
        "usage: npm run release:pr -- plan|prepare <alpha|beta|rc|stable|version> | check-version (branch in PR_BRANCH) | check-notes (description in PR_BODY, branch in PR_BRANCH) | show-media (pull request in PR_NUMBER)",
      ],
    });
  });

  it("is the release:pr npm script", () => {
    const { scripts } = JSON.parse(
      readFileSync(join(ROOT, "package.json"), "utf8"),
    );

    expect(scripts["release:pr"]).toBe("node scripts/release-pr.mjs");
  });
});

describe("npmVersions", () => {
  function fakeFetch(status, body) {
    const asked = [];

    return {
      asked,
      fetch: async (url, options) => {
        asked.push({ url, accept: options.headers.accept });

        return {
          status,
          ok: status >= 200 && status < 300,
          json: async () => body,
        };
      },
    };
  }

  it("reads every version of the abbreviated document, deprecated ones included", async () => {
    const npm = fakeFetch(200, {
      versions: {
        "0.1.0": {},
        "0.2.0": { deprecated: "use 0.2.1" },
        "0.2.1": {},
      },
    });

    expect(await npmVersions("pkg", npm.fetch)).toEqual([
      "0.1.0",
      "0.2.0",
      "0.2.1",
    ]);
    expect(npm.asked).toEqual([
      {
        url: "https://registry.npmjs.org/pkg",
        accept: "application/vnd.npm.install-v1+json",
      },
    ]);
  });

  it("finds no version in a package never published", async () => {
    expect(await npmVersions("pkg", fakeFetch(404, {}).fetch)).toEqual([]);
  });

  it("fails on any other answer, so a registry outage never reads as nothing released", async () => {
    await expect(npmVersions("pkg", fakeFetch(503, {}).fetch)).rejects.toThrow(
      "npm answered 503 for pkg",
    );
  });
});

describe("collectReleased", () => {
  it("joins the tags, the published Releases, npm and the records of the repository", async () => {
    copyProject("0.2.0");
    writeFileSync(
      join(root, "package.json"),
      JSON.stringify({ name: "pkg", version: "0.2.0" }),
    );
    mkdirSync(join(root, "docs/releases/0.3.0"), { recursive: true });
    writeFileSync(join(root, "docs/releases/0.3.0/alpha.1.md"), "notes");
    const asked = [];
    const pages = {
      "repos/{owner}/{repo}/git/matching-refs/tags/v": [
        [{ ref: "refs/tags/v0.1.0" }, { ref: "refs/tags/v0.2.0" }],
      ],
      "repos/{owner}/{repo}/releases?per_page=100": [
        [
          { tag_name: "v0.2.0", draft: false },
          { tag_name: "v0.3.0-beta.1", draft: true },
        ],
        [{ tag_name: "v0.1.0", draft: false }],
      ],
    };

    const released = await collectReleased({
      root,
      ghJson: (args) => {
        asked.push(args);

        return pages[args.at(-1)];
      },
      fetch: async () => ({
        status: 200,
        ok: true,
        json: async () => ({ versions: { "0.1.0": {}, "0.2.0": {} } }),
      }),
    });

    expect(released).toEqual({
      versions: ["0.1.0", "0.2.0", "0.3.0-alpha.1"],
      warnings: [],
      published: ["0.1.0", "0.2.0"],
    });
    expect(asked).toEqual([
      [
        "api",
        "--paginate",
        "--slurp",
        "repos/{owner}/{repo}/git/matching-refs/tags/v",
      ],
      [
        "api",
        "--paginate",
        "--slurp",
        "repos/{owner}/{repo}/releases?per_page=100",
      ],
    ]);
  });

  it("reads an empty repository, which gh answers with one empty page", async () => {
    copyProject("0.1.0");
    writeFileSync(join(root, "package.json"), JSON.stringify({ name: "pkg" }));

    expect(
      await collectReleased({
        root,
        ghJson: () => [[]],
        fetch: async () => ({ status: 404, ok: false, json: async () => ({}) }),
      }),
    ).toEqual({ versions: [], warnings: [], published: [] });
  });
});
