import { extname } from "node:path";

import { ANNOUNCE_CHANNELS } from "./release.constants.mjs";
import { parseVersion } from "./version.mjs";

const OPENING_COMMENT = /^<!--\s*opening\s+(@\w+):\s*(\S*)\s*-->$/u;
export const TOP_IMAGE = /^!\[[^\]]*\]\(\S+\)$/u;
const RENDERED_ALERT = /\sclass="markdown-alert[\s"]/u;
const RENDERED_TAG =
  /<(?<closing>\/?)(?<name>[a-z][a-z0-9-]*)\b(?<attributes>[^>]*)>/gu;
const TAG_ATTRIBUTE = /\s(?<name>[a-z][a-z0-9-]*)(?:="[^"]*")?/gu;
const VOID_ELEMENTS = new Set([
  "area",
  "br",
  "col",
  "embed",
  "hr",
  "input",
  "link",
  "meta",
  "source",
  "track",
  "wbr",
]);
const MARKDOWN_IMAGE_ATTRIBUTES = new Set([
  "src",
  "alt",
  "title",
  "style",
  "data-canonical-src",
]);
const MARKDOWN_IMAGE_PLACES = new Set(["p", "p>a"]);
const SECURE_URL = /^https:\/\//u;
const OPENING_EXTENSION = ".mp4";
const TOP_IMAGE_EXTENSION = ".gif";

export function urlExtension(url) {
  return extname(new URL(url).pathname).toLowerCase();
}

function hasExtension(url, wanted) {
  try {
    const extension = urlExtension(url);

    return extension === "" || extension === wanted;
  } catch {
    return false;
  }
}

export function openingChannels(version) {
  return parseVersion(version).stage === null
    ? [...ANNOUNCE_CHANNELS.stable, ...ANNOUNCE_CHANNELS.prereleases]
    : [...ANNOUNCE_CHANNELS.prereleases];
}

export function openingLines(version) {
  return openingChannels(version).map(
    ({ chat }) => `<!-- opening ${chat}: -->`,
  );
}

function openingComments(notes) {
  return notes
    .replaceAll("\r\n", "\n")
    .split("\n")
    .flatMap((line) => {
      const match = OPENING_COMMENT.exec(line.trim());

      return match === null ? [] : [{ chat: match[1], url: match[2] }];
    });
}

export function openingMedia(notes) {
  return Object.fromEntries(
    openingComments(notes)
      .filter(({ url }) => url !== "")
      .map(({ chat, url }) => [chat, url]),
  );
}

const endsTheTop = (name, attributes) =>
  name === "details" || (name === "div" && RENDERED_ALERT.test(attributes));

const unescapeHtml = (text) =>
  text
    .replaceAll("&quot;", '"')
    .replaceAll("&#39;", "'")
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&amp;", "&");

function attributeOf(tag, name) {
  const value = new RegExp(`\\s${name}="([^"]*)"`, "u").exec(tag)?.[1];

  return value === undefined ? undefined : unescapeHtml(value);
}

function isMarkdownImage(attributes, ancestors) {
  const names = [...attributes.matchAll(TAG_ATTRIBUTE)].map(
    ({ groups }) => groups.name,
  );

  return (
    MARKDOWN_IMAGE_PLACES.has(ancestors.join(">")) &&
    names.every((name) => MARKDOWN_IMAGE_ATTRIBUTES.has(name))
  );
}

function renderedImages(html) {
  const ancestors = [];
  const images = [];

  for (const match of html.matchAll(RENDERED_TAG)) {
    const [tag] = match;
    const { closing, name, attributes } = match.groups;

    if (closing === "/") {
      const open = ancestors.lastIndexOf(name);

      ancestors.length = open === -1 ? ancestors.length : open;
    } else if (endsTheTop(name, attributes)) {
      break;
    } else if (name === "img") {
      if (isMarkdownImage(attributes, ancestors)) {
        images.push({
          alt: attributeOf(tag, "alt") ?? "",
          url:
            attributeOf(tag, "data-canonical-src") ??
            attributeOf(tag, "src") ??
            "",
        });
      }
    } else if (!VOID_ELEMENTS.has(name)) {
      ancestors.push(name);
    }
  }

  return images;
}

function topImages(notes, render) {
  return renderedImages(render(notes));
}

export function openingProblem(notes, version, render) {
  const chats = openingChannels(version).map(({ chat }) => chat);
  const media = openingMedia(notes);
  const stranger = Object.keys(media).find((chat) => !chats.includes(chat));

  if (stranger !== undefined) {
    return `the notes have an opening animation for ${stranger}, which is not a channel of v${version}`;
  }

  const missing = chats.filter((chat) => !Object.hasOwn(media, chat));

  if (missing.length > 0) {
    return `the notes have no opening animation for ${missing.join(", ")}: attach the MP4 of each as <!-- opening <channel>: <url> --> with /release-notes`;
  }

  const insecure = chats.find((chat) => !SECURE_URL.test(media[chat]));

  if (insecure !== undefined) {
    return `the opening animation of ${insecure} is not an https URL: ${media[insecure]}`;
  }

  const notVideo = chats.find(
    (chat) => !hasExtension(media[chat], OPENING_EXTENSION),
  );

  if (notVideo !== undefined) {
    return `the opening animation of ${notVideo} is not an MP4: ${media[notVideo]}`;
  }

  const attachHint = `attach the English GIF as ![v${version}](<url>) above the alerts with /release-notes`;
  const images = topImages(notes, render);

  if (!images.some(({ alt }) => alt === `v${version}`)) {
    return `the notes have no animation on top: ${attachHint}`;
  }

  const still = images
    .map(({ url }) => url)
    .find(
      (url) => !SECURE_URL.test(url) || !hasExtension(url, TOP_IMAGE_EXTENSION),
    );

  if (still !== undefined) {
    return `the image on top is not an https GIF: ${still}: ${attachHint}`;
  }

  return null;
}
