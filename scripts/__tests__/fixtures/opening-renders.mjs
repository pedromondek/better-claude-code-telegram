import { appendFileSync, existsSync, readFileSync } from "node:fs";

export const OPENING_RENDERS =
  "scripts/__tests__/fixtures/opening-renders.json";
export const OPENING_NOTES_COLLECTOR = "OPENING_NOTES_COLLECTOR";
export const OPENING_RECORD_COMMAND = "npm run release:opening:record";

function recordedRenders() {
  return existsSync(OPENING_RENDERS)
    ? JSON.parse(readFileSync(OPENING_RENDERS, "utf8"))
    : {};
}

export function recordedOpeningRender(text) {
  const collector = process.env[OPENING_NOTES_COLLECTOR];
  const renders = recordedRenders();

  if (collector !== undefined) {
    appendFileSync(collector, `${JSON.stringify(text)}\n`);

    return renders[text] ?? "";
  }

  if (!Object.hasOwn(renders, text)) {
    throw new Error(
      `No GitHub render recorded for these notes in ${OPENING_RENDERS}; record them again with ${OPENING_RECORD_COMMAND}.`,
    );
  }

  return renders[text];
}
