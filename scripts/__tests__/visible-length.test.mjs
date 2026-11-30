import { describe, expect, it } from "vitest";

import { visibleLengthOf } from "./fixtures/visible-length.mjs";

describe("visibleLengthOf", () => {
  it("counts plain text as it is", () => {
    expect(visibleLengthOf("plain text")).toBe(10);
  });

  it("leaves the tags out", () => {
    expect(visibleLengthOf('<b>bold</b> and <a href="x">link</a>')).toBe(13);
  });

  it("counts each Telegram entity as one character", () => {
    expect(visibleLengthOf("a &amp; b &lt; c &gt; d &quot;e&quot;")).toBe(17);
  });

  it("keeps an entity the caption never escapes", () => {
    expect(visibleLengthOf("&nbsp;")).toBe(6);
  });

  it("keeps an empty pair of brackets", () => {
    expect(visibleLengthOf("a<>b>")).toBe(5);
  });

  it("keeps a bracket that never closes", () => {
    expect(visibleLengthOf("a < b")).toBe(5);
  });

  it("drops a tag that holds another opening bracket", () => {
    expect(visibleLengthOf("a<b<c>d")).toBe(2);
  });

  it("counts an entity split by a tag once the tag is gone", () => {
    expect(visibleLengthOf("&am<i></i>p;")).toBe(1);
  });

  it("counts an emoji outside the BMP as one character", () => {
    expect(visibleLengthOf("a😀<b>😀</b>&amp;")).toBe(4);
  });

  it("counts an empty caption as zero", () => {
    expect(visibleLengthOf("")).toBe(0);
  });
});
