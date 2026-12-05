import { describe, expect, it } from "vitest";

import {
  IMAGE_LINE,
  openingChannels,
  openingLines,
  openingMedia,
  mediaUrls,
  openingProblem,
  privateMediaProblem,
  urlExtension,
} from "../release-opening.mjs";
import { recordedOpeningRender as render } from "./fixtures/opening-renders.mjs";

const PRERELEASE = "0.2.0-beta.1";
const STABLE = "0.2.0";
const PRE_EN = "@bcct_tips_prereleases";
const PRE_PT = "@bcct_tips_prelancamentos";
const STABLE_EN = "@bcct_tips";
const STABLE_PT = "@bcct_tips_br";
const MP4 = (name) => `https://github.com/user-attachments/assets/${name}`;
const IMAGE = `![v${PRERELEASE}](${MP4("gif-en")})`;
const comment = (chat, url = "") =>
  `<!-- opening ${chat}: ${url} -->`.replace(":  -->", ": -->");
const notesWith = (...top) =>
  [
    ...top,
    "",
    "> [!TIP]",
    "> follow",
    "",
    "<details><summary>🇺🇸 English</summary>",
    "",
    "### 📋 Summary",
    "- it works",
    "",
    "</details>",
    "",
    "<details><summary>🇧🇷 Português</summary>",
    "",
    "</details>",
  ].join("\n");
const PRERELEASE_NOTES = notesWith(
  IMAGE,
  "",
  comment(PRE_EN, MP4("pre-en")),
  comment(PRE_PT, MP4("pre-pt")),
);

describe("release-opening › channels", () => {
  it("lists the pre-release channels for a pre-release", () => {
    expect(openingChannels(PRERELEASE).map(({ chat }) => chat)).toEqual([
      PRE_EN,
      PRE_PT,
    ]);
  });

  it("lists the stable channels and then the pre-release ones for a stable", () => {
    expect(openingChannels(STABLE).map(({ chat }) => chat)).toEqual([
      STABLE_EN,
      STABLE_PT,
      PRE_EN,
      PRE_PT,
    ]);
  });

  it("writes one empty opening comment per channel of the version", () => {
    expect(openingLines(PRERELEASE)).toEqual([
      `<!-- opening ${PRE_EN}: -->`,
      `<!-- opening ${PRE_PT}: -->`,
    ]);
    expect(openingLines(STABLE)).toHaveLength(4);
  });
});

describe("release-opening › url extension", () => {
  it("reads the extension of the path in lower case, without the query", () => {
    expect(urlExtension("https://example.com/a/opening.MP4?raw=1")).toBe(
      ".mp4",
    );
  });

  it("reads no extension from a GitHub attachment", () => {
    expect(urlExtension(MP4("pre-en"))).toBe("");
  });

  it("throws TypeError for a url that does not parse", () => {
    expect(() => urlExtension("https://[opening")).toThrow(TypeError);
  });
});

describe("release-opening › media", () => {
  it("reads the url of each opening comment by its channel", () => {
    expect(openingMedia(PRERELEASE_NOTES)).toEqual({
      [PRE_EN]: MP4("pre-en"),
      [PRE_PT]: MP4("pre-pt"),
    });
  });

  it("skips an opening comment without a url", () => {
    expect(openingMedia(notesWith(IMAGE, comment(PRE_EN)))).toEqual({});
  });

  it("reads a comment with extra spaces and Windows line ends", () => {
    const notes = `${IMAGE}\r\n  <!--   opening ${PRE_EN}:   ${MP4("a")}   -->  \r\n`;

    expect(openingMedia(notes)).toEqual({ [PRE_EN]: MP4("a") });
  });

  it("ignores a telegram comment of a ✨ item and a line that only mentions an opening", () => {
    const notes = notesWith(
      `  <!-- telegram: ${MP4("demo")} -->`,
      `The <!-- opening ${PRE_EN}: ${MP4("b")} --> is inline`,
    );

    expect(openingMedia(notes)).toEqual({});
  });
});

describe("release-opening › rendered top", () => {
  const renderOf = (html) => {
    const calls = [];

    return {
      calls,
      render: (text) => {
        calls.push(text);

        return html;
      },
    };
  };
  const OPENINGS = [
    comment(PRE_EN, MP4("pre-en")),
    comment(PRE_PT, MP4("pre-pt")),
  ];
  const image = (attributes) => `<img ${attributes} style="max-width: 100%;">`;
  const linked = (inner) =>
    `<a target="_blank" rel="noopener noreferrer" href="x">${inner}</a>`;
  const img = (attributes) => `<p>${linked(image(attributes))}</p>`;
  const GIF = `src="${MP4("gif-en")}" alt="v${PRERELEASE}"`;
  const NO_ANIMATION = `the notes have no animation on top: attach the English GIF as ![v${PRERELEASE}](<url>) above the alerts with /release-notes`;
  const problemWith = (html, notes = notesWith(IMAGE, ...OPENINGS)) =>
    openingProblem(notes, PRERELEASE, renderOf(html).render);

  it.each([
    [
      "a collapsed details",
      `<details><summary>a</summary>${img(GIF)}</details>`,
    ],
    [
      "an open details",
      `<details open="open"><summary>a</summary>${img(GIF)}</details>`,
    ],
    [
      "the summary of a details",
      `<details><summary>${linked(image(GIF))}</summary></details>`,
    ],
    ["a picture", `<picture><source srcset="x.png">${image(GIF)}</picture>`],
    ["a div", `<div>${img(GIF)}</div>`],
    ["a list item", `<ul><li>${linked(image(GIF))}</li></ul>`],
    ["a paragraph inside a blockquote", `<blockquote>${img(GIF)}</blockquote>`],
    ["two links", `<p><a href="x">${linked(image(GIF))}</a></p>`],
    ["a width", img(`${GIF} width="0"`)],
    ["a height", img(`${GIF} height="1"`)],
    ["an alignment", img(`${GIF} align="right"`)],
    [
      "a collapsed details closed after an inner details",
      `<details><summary>a</summary><details><summary>b</summary></details>${img(GIF)}</details>`,
    ],
    [
      "a collapsed details between two divs",
      `<div><details><summary>a</summary><div></div>${img(GIF)}</details></div>`,
    ],
  ])("does not count the animation inside %s", (_case, html) => {
    expect(problemWith(html)).toBe(NO_ANIMATION);
  });

  it.each([
    ["a top-level paragraph", img(GIF)],
    ["a paragraph without a link", `<p>${image(GIF)}</p>`],
    ["text beside the image", `<p>${linked(image(GIF))} and text</p>`],
    ["a title", img(`${GIF} title="t"`)],
    ["a title with spaces", img(`${GIF} title="the opening"`)],
    ["a paragraph after a thematic break", `<p>a</p>\n<hr>\n${img(GIF)}`],
    [
      "a paragraph after a div titled markdown-alert",
      `<div title="markdown-alert">a</div>${img(GIF)}`,
    ],
    [
      "a paragraph after a plain quote",
      `<blockquote><p>a</p></blockquote>${img(GIF)}`,
    ],
    [
      "a paragraph after a summary outside any details",
      `<summary>a</summary>${img(GIF)}`,
    ],
    [
      "a paragraph after an emoji and a line break",
      `<p><g-emoji alias="x">x</g-emoji><br></p>${img(GIF)}`,
    ],
  ])("counts the animation in %s", (_case, html) => {
    expect(problemWith(html)).toBeNull();
  });

  it("refuses an image without alt next to the animation's slot", () => {
    expect(problemWith(img(`src="${MP4("gif-en")}"`))).toBe(NO_ANIMATION);
  });

  it("refuses an image on top whose url is http, even without extension", () => {
    expect(
      problemWith(
        `${img(GIF)}${img(`src="https://camo.githubusercontent.com/x" alt="" data-canonical-src="http://example.com/clip"`)}`,
      ),
    ).toBe(
      `the image on top is not an https GIF: http://example.com/clip: attach the English GIF as ![v${PRERELEASE}](<url>) above the alerts with /release-notes`,
    );
  });

  it("decodes each entity of the url once, with &amp; last", () => {
    expect(
      problemWith(
        `${img(GIF)}${img(`src="https://camo.githubusercontent.com/x" alt="" data-canonical-src="https://example.com/a&amp;lt;b&#39;c&lt;d&gt;e&quot;.png"`)}`,
      ),
    ).toMatch(
      /^the image on top is not an https GIF: https:\/\/example\.com\/a&lt;b'c<d>e"\.png: /u,
    );
  });

  it.each([
    ["four spaces", "    > x"],
    ["a tab", "\t> x"],
    ["a no-break space", " > x"],
    ["four spaces before details", "    <details>"],
  ])(
    "accepts the animation GitHub shows above a line indented by %s",
    (_case, line) => {
      expect(
        openingProblem(notesWith(IMAGE, line, ...OPENINGS), PRERELEASE, render),
      ).toBeNull();
    },
  );

  const ALERT =
    '<div class="markdown-alert markdown-alert-tip"><p class="markdown-alert-title">Tip</p><p>follow</p></div>';

  it.each([
    ["the first alert", `${ALERT}${img(GIF)}`],
    [
      "the first top-level details",
      `<details><summary>a</summary></details>${img(GIF)}`,
    ],
    [
      "a language block",
      `<details><summary>🇺🇸 English</summary><p>x</p></details>${img(GIF)}`,
    ],
    ["an alert inside a span", `<span>${ALERT}</span>${img(GIF)}`],
    [
      "a details nested in a div",
      `<div><details><summary>a</summary><p>b</p></details></div>${img(GIF)}`,
    ],
  ])("ignores the animation GitHub renders after %s", (_case, html) => {
    expect(problemWith(html)).toBe(NO_ANIMATION);
  });

  it("ignores a still image GitHub renders after the first alert", () => {
    expect(
      problemWith(
        `${img(GIF)}${ALERT}${img(`src="https://camo.githubusercontent.com/x" alt="" data-canonical-src="https://example.com/still.png"`)}`,
      ),
    ).toBeNull();
  });

  it("asks GitHub to render the whole notes", () => {
    const { calls, render: fake } = renderOf(img(GIF));
    const notes = notesWith(IMAGE, ...OPENINGS);

    openingProblem(notes, PRERELEASE, fake);

    expect(calls).toEqual([notes]);
  });

  it("accepts the image GitHub shows with the alt of the version", () => {
    const { render: fake } = renderOf(
      img(`src="${MP4("gif-en")}" alt="v${PRERELEASE}"`),
    );

    expect(
      openingProblem(notesWith(IMAGE, ...OPENINGS), PRERELEASE, fake),
    ).toBeNull();
  });

  it("reads the canonical url of an image GitHub proxies, not its src", () => {
    const { render: fake } = renderOf(
      img(
        `src="https://camo.githubusercontent.com/abc/def" alt="v${PRERELEASE}" data-canonical-src="https://example.com/opening.png?a=1&amp;b=2"`,
      ),
    );

    expect(
      openingProblem(notesWith(IMAGE, ...OPENINGS), PRERELEASE, fake),
    ).toBe(
      `the image on top is not an https GIF: https://example.com/opening.png?a=1&b=2: attach the English GIF as ![v${PRERELEASE}](<url>) above the alerts with /release-notes`,
    );
  });

  it("refuses a top where GitHub shows no image with the alt of the version", () => {
    const { render: fake } = renderOf(
      img(`src="https://example.com/decoy.gif" alt=""`),
    );

    expect(
      openingProblem(notesWith(IMAGE, ...OPENINGS), PRERELEASE, fake),
    ).toBe(
      `the notes have no animation on top: attach the English GIF as ![v${PRERELEASE}](<url>) above the alerts with /release-notes`,
    );
  });

  it("refuses a still image GitHub shows on top next to the animation", () => {
    const { render: fake } = renderOf(
      `${img(`src="${MP4("gif-en")}" alt="v${PRERELEASE}"`)}${img(`src="https://camo.githubusercontent.com/x" alt="still" data-canonical-src="https://example.com/still.png"`)}`,
    );

    expect(
      openingProblem(notesWith(IMAGE, ...OPENINGS), PRERELEASE, fake),
    ).toBe(
      `the image on top is not an https GIF: https://example.com/still.png: attach the English GIF as ![v${PRERELEASE}](<url>) above the alerts with /release-notes`,
    );
  });
});

describe("release-opening › problem", () => {
  it("accepts the notes of a pre-release with its image and both openings", () => {
    expect(openingProblem(PRERELEASE_NOTES, PRERELEASE, render)).toBeNull();
  });

  it("names every channel of a stable without its opening", () => {
    const notes = notesWith(
      `![v${STABLE}](${MP4("gif")})`,
      comment(STABLE_EN, MP4("s-en")),
      comment(STABLE_PT),
      comment(PRE_EN, MP4("p-en")),
    );

    expect(openingProblem(notes, STABLE, render)).toBe(
      `the notes have no opening animation for ${STABLE_PT}, ${PRE_PT}: attach the MP4 of each as <!-- opening <channel>: <url> --> with /release-notes`,
    );
  });

  it("refuses an opening of a channel the version does not post to", () => {
    const notes = notesWith(
      IMAGE,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
      comment(STABLE_EN, MP4("s-en")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBe(
      `the notes have an opening animation for ${STABLE_EN}, which is not a channel of v${PRERELEASE}`,
    );
  });

  it("refuses an opening url that is not https", () => {
    const notes = notesWith(
      IMAGE,
      comment(PRE_EN, "http://example.com/a.mp4"),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBe(
      `the opening animation of ${PRE_EN} is not an https URL: http://example.com/a.mp4`,
    );
  });

  it("refuses an opening url whose file is not an MP4", () => {
    const notes = notesWith(
      IMAGE,
      comment(PRE_EN, "https://example.com/opening.png"),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBe(
      `the opening animation of ${PRE_EN} is not an MP4: https://example.com/opening.png`,
    );
  });

  it("refuses an opening url of a GIF, which Telegram shrinks", () => {
    const notes = notesWith(
      IMAGE,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, "https://example.com/opening.gif"),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBe(
      `the opening animation of ${PRE_PT} is not an MP4: https://example.com/opening.gif`,
    );
  });

  it("refuses an opening url that is not a valid URL", () => {
    const notes = notesWith(
      IMAGE,
      comment(PRE_EN, "https://[opening"),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBe(
      `the opening animation of ${PRE_EN} is not an MP4: https://[opening`,
    );
  });

  it("accepts an opening url ending in .MP4 with a query", () => {
    const notes = notesWith(
      IMAGE,
      comment(PRE_EN, "https://example.com/opening.MP4?raw=1"),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBeNull();
  });

  it("refuses an image on top that is not a GIF", () => {
    const notes = notesWith(
      `![v${PRERELEASE}](https://example.com/opening.png)`,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBe(
      `the image on top is not an https GIF: https://example.com/opening.png: attach the English GIF as ![v${PRERELEASE}](<url>) above the alerts with /release-notes`,
    );
  });

  it("accepts an image on top ending in .GIF", () => {
    const notes = notesWith(
      `![v${PRERELEASE}](https://example.com/opening.GIF)`,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBeNull();
  });

  it.each([
    ["an image after a comment on the same line", [`<!-- x --> ${IMAGE}`]],
    ["a comment that spans lines", ["<!--", IMAGE, "-->"]],
    [
      "a line that closes a comment and opens another",
      [`<!-- a --> <!-- b`, IMAGE, "-->"],
    ],
    ["text that opens a comment", ["text <!--", IMAGE, "-->"]],
    ["a fence of code", ["```", IMAGE, "```"]],
    ["an indented image", [`    ${IMAGE}`]],
    ["an HTML line", ["<p>", IMAGE]],
    ["an empty comment closed by <!-->", ['<!--> <img alt="-->', IMAGE]],
    ["an empty comment closed by <!--->", ['<!---> <img alt="-->', IMAGE]],
    ["a comment closed early by --!>", ["<!-- a --!><details> -->", IMAGE]],
    [
      "a comment closed before the end of its line",
      ['<!-- a --> <img alt=" -->', IMAGE],
    ],
    [
      "a no-break space alone on its line",
      [" ", "    <!-- ` --->", IMAGE, "    <!-- ` --->"],
    ],
    [
      "a space inside the comment opener",
      ['< !-- <img alt=" --->', IMAGE, '    <!-- " > -->'],
    ],
    [
      "a decoy image and a comment indented by four spaces",
      [
        "![](https://example.com)",
        '    <!-- <img alt=" --->',
        IMAGE,
        '    <!-- " > -->',
      ],
    ],
    [
      "a decoy image and a comment indented by a tab",
      [
        "![](https://example.com)",
        '\t<!-- <img alt=" --->',
        IMAGE,
        '\t<!-- " > -->',
      ],
    ],
  ])("refuses notes whose animation GitHub hides behind %s", (_case, top) => {
    const notes = notesWith(
      ...top,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBe(
      `the notes have no animation on top: attach the English GIF as ![v${PRERELEASE}](<url>) above the alerts with /release-notes`,
    );
  });

  it.each([
    ["text after the image", [`${IMAGE} and text`]],
    [
      "an alert line inside a comment above it",
      ["<!--", "> reminder", "-->", IMAGE],
    ],
    ["a comment after a no-break space", [' <!-- <img alt=" --->', IMAGE]],
  ])("accepts the animation GitHub shows with %s", (_case, top) => {
    const notes = notesWith(
      ...top,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBeNull();
  });

  it("accepts an empty comment and a whole-line comment indented by three spaces", () => {
    const notes = notesWith(
      "<!---->",
      "   <!-- a -- b > c -->",
      IMAGE,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBeNull();
  });

  it("accepts the animation line with trailing spaces and tabs", () => {
    const notes = notesWith(
      `${IMAGE} \t `,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBeNull();
  });

  it("ends the top at an alert indented by spaces", () => {
    const notes = notesWith(
      IMAGE,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    ).replace("> [!TIP]\n> follow", "  > [!TIP]\n  > follow");

    expect(openingProblem(notes, PRERELEASE, render)).toBeNull();
  });

  it("refuses a second image on top that is not a GIF", () => {
    const notes = notesWith(
      IMAGE,
      `![v${PRERELEASE}](https://example.com/opening.png)`,
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBe(
      `the image on top is not an https GIF: https://example.com/opening.png: attach the English GIF as ![v${PRERELEASE}](<url>) above the alerts with /release-notes`,
    );
  });

  it("accepts the draft mark and the opening comments around the animation", () => {
    const notes = notesWith(
      "<!-- draft -->",
      comment(PRE_EN, MP4("pre-en")),
      IMAGE,
      "",
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBeNull();
  });

  it("refuses notes without the animation on top", () => {
    const notes = notesWith(
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBe(
      `the notes have no animation on top: attach the English GIF as ![v${PRERELEASE}](<url>) above the alerts with /release-notes`,
    );
  });

  it("does not take an image inside the language blocks as the one on top", () => {
    const notes = notesWith(
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    ).replace("- it works", `- it works\n\n${IMAGE}`);

    expect(openingProblem(notes, PRERELEASE, render)).toMatch(
      /no animation on top/u,
    );
  });

  it("refuses the animation placed below an alert", () => {
    const notes = notesWith(
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
    ).replace("> follow", `> follow\n\n${IMAGE}`);

    expect(openingProblem(notes, PRERELEASE, render)).toMatch(
      /no animation on top/u,
    );
  });

  it("accepts the animation on the line right before the first alert", () => {
    const notes = notesWith(
      comment(PRE_EN, MP4("pre-en")),
      comment(PRE_PT, MP4("pre-pt")),
      IMAGE,
    );

    expect(openingProblem(notes, PRERELEASE, render)).toBeNull();
  });
});

describe("release-opening › public media", () => {
  const ITEM_NOTES = notesWith(
    IMAGE,
    comment(PRE_EN, MP4("pre-en")),
    comment(PRE_PT, MP4("pre-pt")),
    "- ✨ **Buttons.** One button per option.",
    "",
    `  ![Buttons](${MP4("item-gif")})`,
    `  <!-- telegram: ${MP4("item-en")} -->`,
    "- ✨ **Botões.** Um botão por opção.",
    "",
    `  ![Botões](${MP4("item-gif")})`,
    `  <!-- telegram: ${MP4("item-pt")} -->`,
  );
  const ALL = [
    MP4("gif-en"),
    MP4("pre-en"),
    MP4("pre-pt"),
    MP4("item-gif"),
    MP4("item-en"),
    MP4("item-pt"),
  ];

  it("lists every media of the notes once, in order", () => {
    expect(mediaUrls(ITEM_NOTES)).toEqual(ALL);
  });

  it("leaves out the empty openings and the plain links", () => {
    const notes = notesWith(
      comment(PRE_EN),
      "[Release](https://github.com/pedromondek/better-claude-code-telegram/releases)",
    );

    expect(mediaUrls(notes)).toEqual([]);
  });

  it("lists a media that is not an https URL too", () => {
    const notes = notesWith(
      "  ![local](./demo.gif)",
      "  <!-- telegram: http://example.com/a.mp4 -->",
    );

    expect(mediaUrls(notes)).toEqual([
      "./demo.gif",
      "http://example.com/a.mp4",
    ]);
  });

  it.each([
    ["a title", `![v${PRERELEASE}](${MP4("gif-en")} "Opening")`],
    ["a single-quoted title", `![v${PRERELEASE}](${MP4("gif-en")} 'Opening')`],
    ["angle brackets", `![v${PRERELEASE}](<${MP4("gif-en")}>)`],
    [
      "angle brackets and a title",
      `![v${PRERELEASE}](<${MP4("gif-en")}> "Opening")`,
    ],
  ])("takes the URL of an image written with %s", (_case, image) => {
    expect(mediaUrls(notesWith(image))).toEqual([MP4("gif-en")]);
  });

  it("asks the GIF on top written with a title and names it when private", () => {
    const notes = notesWith(`![v${PRERELEASE}](${MP4("gif-en")} "Opening")`);

    expect(privateMediaProblem(notes, () => 403)).toContain(
      `  ${MP4("gif-en")} (403)`,
    );
  });

  it("takes an image in angle brackets as an https URL", () => {
    expect(
      privateMediaProblem(
        notesWith(`![v${PRERELEASE}](<${MP4("gif-en")}>)`),
        () => 206,
      ),
    ).toBeNull();
  });

  it.each([
    ["balanced parentheses", "https://example.com/demo(v2).gif", ""],
    ["nested parentheses", "https://example.com/a((b)).gif", ""],
    [
      "balanced parentheses and a title",
      "https://example.com/demo(v2).gif",
      ' "Demo"',
    ],
  ])("takes the whole URL of an image with %s", (_case, url, title) => {
    expect(mediaUrls(notesWith(`  ![demo](${url}${title})`))).toEqual([url]);
  });

  it("takes no image whose parentheses do not balance", () => {
    expect(
      mediaUrls(notesWith("  ![demo](https://example.com/a(b.gif)")),
    ).toEqual([]);
  });

  it("asks every image the announcement reads line by line, even after a title left open", () => {
    const notes = notesWith(
      `  ![a](${MP4("open")} (Title`,
      `  ![b](${MP4("next-line")} (t))`,
    );

    expect(mediaUrls(notes)).toContain(MP4("next-line"));
    expect(
      privateMediaProblem(notes, (url) =>
        url === MP4("next-line") ? 404 : 206,
      ),
    ).toContain(`  ${MP4("next-line")} (404)`);
  });

  it("names as not https an image on the line after a title left open", () => {
    const notes = notesWith(
      `  ![a](${MP4("open")} "open`,
      `  ![b](http://example.com/b.gif '")')`,
    );

    expect(privateMediaProblem(notes, () => 206)).toContain(
      "http://example.com/b.gif",
    );
  });

  it.each([
    ["escaped parentheses", String.raw`\(\)`],
    ["escaped parentheses the other way", String.raw`\)\(`],
    ["open parentheses", "("],
    ["backslashes", "\\"],
  ])(
    "reads a long image line of %s that never closes in linear time",
    (_case, unit) => {
      const line = `  ![a](https://example.com/${unit.repeat(5000)}x`;
      const start = performance.now();

      expect(IMAGE_LINE.test(line)).toBe(false);
      expect(mediaUrls(line)).toEqual([]);
      expect(performance.now() - start).toBeLessThan(100);
    },
  );

  it("takes the escaped parentheses of a bare destination as part of the URL", () => {
    expect(
      mediaUrls(notesWith(String.raw`  ![a](https://example.com/a\(b.gif)`)),
    ).toEqual([String.raw`https://example.com/a\(b.gif`]);
  });

  it("still takes an image whose title spans two lines", () => {
    expect(
      mediaUrls(notesWith(`  ![x](${MP4("multi")} "line one`, '  line two")')),
    ).toEqual([MP4("multi")]);
  });

  it("names every media that is not an https URL before asking any", () => {
    const asked = [];
    const notes = notesWith(
      IMAGE,
      "  ![local](./demo.gif)",
      "  <!-- telegram: http://example.com/a.mp4 -->",
    );

    expect(
      privateMediaProblem(notes, (url) => {
        asked.push(url);

        return 200;
      }),
    ).toBe(
      [
        "2 media of the notes are not an https URL, which the announcement cannot download without a login:",
        "  ./demo.gif",
        "  http://example.com/a.mp4",
        "  attach each one with /release-notes, so it gets an https URL",
      ].join("\n"),
    );
    expect(asked).toEqual([]);
  });

  it("names a single media that is not an https URL in the singular", () => {
    expect(
      privateMediaProblem(notesWith("  ![local](./demo.gif)"), () => 200),
    ).toMatch(/^1 media of the notes is not an https URL/u);
  });

  it("lets notes through when every media answers without a login", () => {
    const asked = [];

    expect(
      privateMediaProblem(ITEM_NOTES, (url) => {
        asked.push(url);

        return 200;
      }),
    ).toBeNull();
    expect(asked).toEqual(ALL);
  });

  it("takes a partial answer as public", () => {
    expect(privateMediaProblem(ITEM_NOTES, () => 206)).toBeNull();
  });

  it("names every media that answers otherwise, with the fix", () => {
    const statuses = { [MP4("pre-pt")]: 404, [MP4("item-en")]: 0 };

    expect(privateMediaProblem(ITEM_NOTES, (url) => statuses[url] ?? 200)).toBe(
      [
        "2 media of the notes do not answer without a login, and the announcement downloads them that way:",
        `  ${MP4("pre-pt")} (404)`,
        `  ${MP4("item-en")} (no answer)`,
        "  GitHub keeps an attachment private until a published comment or description shows it: run npm run release:pr -- show-media with the pull request in PR_NUMBER, then edit the description to run this check again",
      ].join("\n"),
    );
  });

  it.each([
    [199, "199"],
    [300, "300"],
  ])("takes %i as not public", (status, shown) => {
    expect(privateMediaProblem(IMAGE, () => status)).toContain(
      `1 media of the notes does not answer without a login, and the announcement downloads it that way:\n  ${MP4("gif-en")} (${shown})`,
    );
  });
});
