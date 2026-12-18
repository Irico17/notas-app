// Pure text helpers for dictation (no Obsidian imports, so they are easy to test).

const SENTENCE_END = /[.!?…¿¡]$/;
const NO_SPACE_BEFORE = /^[.,;:!?…)\]}%»”’]/;
const NO_SPACE_AFTER = /[(\[{¿¡«“‘\s]$/;

function upperFirst(s: string): string {
  return s.charAt(0).toLocaleUpperCase() + s.slice(1);
}

function lowerFirst(s: string): string {
  return s.charAt(0).toLocaleLowerCase() + s.slice(1);
}

/** First word starts with one capital followed only by lower case (not an acronym, not "I"). */
function isPlainCapitalized(s: string): boolean {
  const word = s.match(/^[\p{L}]+/u)?.[0] ?? "";
  if (word === "I") return false;
  return word === upperFirst(word.toLocaleLowerCase());
}

/**
 * Text to insert for a final dictated `raw` between `before` and `after` (the text on each side
 * of the caret): fixes spacing around it and the capitalization of its first letter.
 *
 * - Sentence start (start of text/line, or after `. ! ? ¿ ¡`): first letter upper case.
 * - Mid-sentence (after a letter, digit or comma): a plain capitalized first word is lowered.
 *   Parakeet capitalizes every segment; this trades proper nouns at segment start for fluency.
 */
export function smartInsert(raw: string, before: string, after: string): string {
  let t = raw.replace(/\s+/g, " ").trim();
  if (!t) return "";

  const prev = before.replace(/[ \t]+$/, "");
  const atSentenceStart = prev === "" || prev.endsWith("\n") || SENTENCE_END.test(prev);
  if (atSentenceStart) {
    t = upperFirst(t);
  } else if (isPlainCapitalized(t)) {
    t = lowerFirst(t);
  }

  const needLeading = before !== "" && !NO_SPACE_AFTER.test(before) && !NO_SPACE_BEFORE.test(t);
  const needTrailing = after !== "" && !/^[\s.,;:!?…)\]}%»”’]/.test(after);
  return (needLeading ? " " : "") + t + (needTrailing ? " " : "");
}
