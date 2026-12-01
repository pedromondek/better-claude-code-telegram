const TELEGRAM_ENTITIES = ["&amp;", "&lt;", "&gt;", "&quot;"];

function withoutTags(html) {
  let text = "";
  let index = 0;

  while (index < html.length) {
    const tagEnd = html[index] === "<" ? html.indexOf(">", index + 1) : -1;

    if (tagEnd > index + 1) {
      index = tagEnd + 1;
    } else {
      text += html[index];
      index += 1;
    }
  }

  return text;
}

export function visibleLengthOf(html) {
  const text = withoutTags(html);
  let length = 0;
  let index = 0;

  while (index < text.length) {
    const entity = TELEGRAM_ENTITIES.find((candidate) =>
      text.startsWith(candidate, index),
    );

    length += 1;
    index +=
      entity === undefined
        ? String.fromCodePoint(text.codePointAt(index)).length
        : entity.length;
  }

  return length;
}
