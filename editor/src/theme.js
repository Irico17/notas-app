// All colors / fonts come from CSS variables (--ed-*) defined by the host theme
// (themes.css). Nothing here is a hardcoded color.
import { EditorView } from "@codemirror/view";
import { HighlightStyle } from "@codemirror/language";
import { tags as t } from "@lezer/highlight";

export const highlight = HighlightStyle.define([
  { tag: t.heading1, class: "tok-h1" },
  { tag: t.heading2, class: "tok-h2" },
  { tag: t.heading3, class: "tok-h3" },
  { tag: [t.heading4, t.heading5, t.heading6], class: "tok-h4" },
  { tag: t.strong, fontWeight: "700" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strikethrough, textDecoration: "line-through", color: "var(--ed-muted)" },
  { tag: t.link, color: "var(--ed-accent)" },
  { tag: t.url, color: "var(--ed-faint)" },
  { tag: t.monospace, class: "tok-inline-code" },
  { tag: [t.processingInstruction, t.meta], color: "var(--ed-faint)" },
  { tag: t.quote, color: "var(--ed-muted)" },
  { tag: t.contentSeparator, color: "var(--ed-faint)" },
  { tag: t.keyword, color: "var(--ed-code-keyword, var(--ed-accent))" },
  { tag: [t.string, t.special(t.string)], color: "var(--ed-code-string, var(--ed-text))" },
  { tag: [t.number, t.bool, t.null, t.atom], color: "var(--ed-code-number, var(--ed-text))" },
  { tag: t.comment, color: "var(--ed-code-comment, var(--ed-faint))", fontStyle: "italic" },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], color: "var(--ed-code-function, var(--ed-text))" },
  { tag: [t.typeName, t.className], color: "var(--ed-code-type, var(--ed-text))" },
  { tag: [t.operator, t.punctuation], color: "var(--ed-code-operator, var(--ed-muted))" },
  { tag: [t.variableName, t.propertyName], color: "var(--ed-code-variable, var(--ed-text))" },
  { tag: t.attributeName, color: "var(--ed-code-attr, var(--ed-text))" },
  { tag: t.tagName, color: "var(--ed-code-tag, var(--ed-accent))" },
]);

const callout = (kind) => ({
  [`.cm-callout-${kind}`]: {
    background: `color-mix(in srgb, var(--ed-callout-${kind}, var(--ed-accent)) 10%, transparent)`,
    boxShadow: `inset 3px 0 0 var(--ed-callout-${kind}, var(--ed-accent))`,
  },
  [`.cm-callout-${kind} .cm-callout-label`]: { color: `var(--ed-callout-${kind}, var(--ed-accent))` },
});

export const theme = EditorView.theme({
  "&": { height: "100%", color: "var(--ed-text)", backgroundColor: "transparent", fontSize: "var(--ed-size, 16px)" },
  ".cm-scroller": { fontFamily: "var(--ed-font, inherit)", overflow: "auto" },
  ".cm-content": {
    "--ed-lh": "calc(var(--ed-size, 16px) * var(--ed-line-height, 1.65))",
    padding: "4px 0 40px", caretColor: "var(--ed-accent)", width: "100%",
    maxWidth: "var(--ed-line-width, 100%)", margin: "var(--ed-content-margin, 0 auto)", boxSizing: "border-box",
    // optional ruled paper: themes set --ed-rule to a color
    backgroundImage: "linear-gradient(var(--ed-rule, transparent) 1px, transparent 1px)",
    backgroundSize: "100% var(--ed-lh)",
    backgroundPosition: "0 calc(4px + var(--ed-lh) - 1px)",
  },
  ".cm-line": { padding: "0 2px", lineHeight: "var(--ed-lh)" },
  "&.cm-focused": { outline: "none" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--ed-accent)", borderLeftWidth: "2px" },
  ".cm-selectionBackground": { backgroundColor: "var(--ed-selection) !important" },
  "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground": { backgroundColor: "var(--ed-selection) !important" },
  ".cm-content ::selection": { backgroundColor: "var(--ed-selection)" },
  ".cm-placeholder": { color: "var(--ed-faint)" },

  ".cm-tooltip": { backgroundColor: "var(--ed-panel, var(--ed-code-bg))", color: "var(--ed-text)", border: "1px solid var(--ed-border)",
                   borderRadius: "var(--ed-radius, 8px)", overflow: "hidden", boxShadow: "var(--shadow-pop, none)" },
  ".cm-tooltip-autocomplete > ul": { fontFamily: "var(--ed-font, inherit)" },
  ".cm-tooltip-autocomplete > ul > li": { padding: "4px 10px !important", color: "var(--ed-text)" },
  ".cm-tooltip-autocomplete > ul > li[aria-selected]": { backgroundColor: "var(--ed-accent-soft)", color: "var(--ed-text)" },
  ".cm-completionDetail": { color: "var(--ed-faint)", fontStyle: "normal", marginLeft: "10px" },
  ".cm-selectionMatch": { backgroundColor: "var(--ed-selection-match, var(--ed-selection))" },
  "&.cm-focused .cm-matchingBracket": { backgroundColor: "var(--ed-selection-match, var(--ed-selection))", outline: "none" },
  "&.cm-focused .cm-nonmatchingBracket": { backgroundColor: "transparent", color: "var(--ed-danger, var(--ed-accent))" },
  ".cm-searchMatch": { backgroundColor: "var(--ed-search-match, var(--ed-accent-soft))" },
  ".cm-searchMatch-selected": { backgroundColor: "var(--ed-selection)" },
  ".cm-panels": { backgroundColor: "var(--ed-panel, var(--ed-code-bg))", color: "var(--ed-text)" },
  ".cm-panels.cm-panels-top": { borderBottom: "1px solid var(--ed-border)" },
  ".cm-panels.cm-panels-bottom": { borderTop: "1px solid var(--ed-border)" },
  ".cm-panel input, .cm-panel button": { color: "inherit" },

  // headings: line-heights are multiples of --ed-lh so ruled paper stays aligned
  ".cm-h": { fontFamily: "var(--ed-title-font, var(--ed-font, inherit))", fontWeight: "var(--ed-title-weight, 700)", color: "var(--ed-heading, var(--ed-text))" },
  ".cm-h1": { fontSize: "var(--ed-h1, 1.75em)", lineHeight: "calc(var(--ed-lh) * 2)" },
  ".cm-h2": { fontSize: "var(--ed-h2, 1.4em)", lineHeight: "calc(var(--ed-lh) * 1.5)" },
  ".cm-h3": { fontSize: "var(--ed-h3, 1.2em)", lineHeight: "calc(var(--ed-lh) * 1.25)" },
  ".cm-h4, .cm-h5, .cm-h6": { fontSize: "var(--ed-h4, 1.05em)" },
  ".cm-frontmatter .tok-h1, .cm-frontmatter .tok-h2, .cm-frontmatter .tok-h3, .cm-frontmatter .tok-h4": {
    fontSize: "inherit", fontWeight: "inherit", color: "inherit", fontFamily: "inherit" },

  ".tok-inline-code": { lineHeight: "1", fontFamily: "var(--ed-mono, monospace)", fontSize: ".88em", background: "var(--ed-code-bg)",
                        color: "var(--ed-inline-code, var(--ed-text))", borderRadius: "4px", padding: ".1em .3em" },
  ".cm-codeblock": { fontFamily: "var(--ed-mono, monospace)", fontSize: ".88em", background: "var(--ed-code-bg)",
                     paddingLeft: "14px !important", paddingRight: "14px !important" },
  ".cm-codeblock .tok-inline-code": { background: "transparent", padding: "0", color: "inherit" },
  ".cm-codeblock-begin": { borderTopLeftRadius: "var(--ed-radius, 8px)", borderTopRightRadius: "var(--ed-radius, 8px)", color: "var(--ed-faint)" },
  ".cm-codeblock-end": { borderBottomLeftRadius: "var(--ed-radius, 8px)", borderBottomRightRadius: "var(--ed-radius, 8px)", color: "var(--ed-faint)" },

  ".cm-link-text, .cm-wikilink": { color: "var(--ed-accent-text, var(--ed-accent))", textDecoration: "underline",
                                   textDecorationColor: "color-mix(in srgb, var(--ed-accent-text, var(--ed-accent)) 45%, transparent)", textUnderlineOffset: "3px", cursor: "pointer" },
  ".cm-wikilink-raw": { color: "var(--ed-accent-text, var(--ed-accent))" },
  ".cm-tag": { lineHeight: "1", color: "var(--ed-accent-text, var(--ed-accent))", background: "var(--ed-accent-soft)", borderRadius: "10px", padding: "0 .45em", fontSize: ".9em" },
  ".cm-bullet": { color: "var(--ed-muted)", display: "inline-block", width: "1ch", textAlign: "center" },
  ".cm-task-checkbox": {
    appearance: "none", WebkitAppearance: "none", width: "1.05em", height: "1.05em", margin: "0 .45em 0 0",
    border: "1.6px solid var(--ed-muted)", borderRadius: "5px", verticalAlign: "-0.15em", cursor: "pointer",
    position: "relative", background: "transparent",
  },
  ".cm-task-checkbox:checked": { background: "var(--ed-accent)", borderColor: "var(--ed-accent)" },
  ".cm-task-checkbox:checked::after": {
    content: '""', position: "absolute", left: "28%", top: "8%", width: "30%", height: "55%",
    borderRight: "2px solid var(--ed-on-accent, var(--ed-text))", borderBottom: "2px solid var(--ed-on-accent, var(--ed-text))",
    transform: "rotate(45deg)",
  },
  ".cm-task-done": { color: "var(--ed-faint)", textDecoration: "line-through" },
  ".cm-table-raw": { fontFamily: "var(--ed-mono)", fontSize: "0.9em" },
  ".cm-table-wrap": { overflowX: "auto", margin: "6px 0", cursor: "text" },
  ".cm-table": { borderCollapse: "collapse", fontSize: "0.95em", minWidth: "40%" },
  ".cm-table th, .cm-table td": { border: "1px solid var(--ed-border)", padding: "5px 10px", textAlign: "left", verticalAlign: "top" },
  ".cm-table th": { fontWeight: "600", background: "var(--ed-code-bg)" },
  ".cm-table tbody tr:hover td": { background: "var(--ed-accent-soft)" },
  ".cm-table code": { fontFamily: "var(--ed-mono)", fontSize: "0.9em", background: "var(--ed-code-bg)", padding: "1px 4px", borderRadius: "4px" },
  ".cm-hr": { display: "inline-block", width: "100%", borderTop: "1px solid var(--ed-border)", verticalAlign: "middle" },
  ".cm-quote": { boxShadow: "inset 3px 0 0 var(--ed-accent)", paddingLeft: "14px !important", color: "var(--ed-muted)" },
  ".cm-frontmatter": { fontFamily: "var(--ed-mono, monospace)", fontSize: ".85em", color: "var(--ed-muted)", background: "var(--ed-code-bg)", paddingLeft: "12px !important" },
  ".cm-frontmatter-begin": { borderTopLeftRadius: "var(--ed-radius, 8px)", borderTopRightRadius: "var(--ed-radius, 8px)", color: "var(--ed-faint)" },
  ".cm-frontmatter-end": { borderBottomLeftRadius: "var(--ed-radius, 8px)", borderBottomRightRadius: "var(--ed-radius, 8px)", color: "var(--ed-faint)" },
  ".cm-callout": { paddingLeft: "14px !important", paddingRight: "10px !important" },
  ".cm-callout-title": { fontWeight: "600" },
  ".cm-callout-label": { fontWeight: "700", marginRight: ".3em" },
  ...callout("note"), ...callout("tip"), ...callout("success"), ...callout("warning"),
  ...callout("danger"), ...callout("example"), ...callout("quote"),

  ".cm-embed": { display: "inline-block", maxWidth: "100%", margin: "4px 0", verticalAlign: "top" },
  ".cm-embed img": { display: "block", maxWidth: "100%", maxHeight: "360px", borderRadius: "var(--ed-radius, 8px)" },
  ".cm-embed-missing": { color: "var(--ed-faint)", fontSize: ".85em", border: "1px dashed var(--ed-border)", borderRadius: "var(--ed-radius, 8px)", padding: "6px 10px" },
  ".cm-audio": { display: "inline-flex", flexDirection: "column", gap: "4px", padding: "8px 10px", border: "1px solid var(--ed-border)",
                 borderRadius: "var(--ed-radius, 8px)", background: "var(--ed-code-bg)", margin: "4px 0", verticalAlign: "top" },
  ".cm-audio-name": { fontSize: ".78em", color: "var(--ed-muted)", display: "inline-flex", alignItems: "center", gap: "6px" },
  ".cm-audio audio": { height: "34px", width: "320px", maxWidth: "100%" },

  // dictation ghost: partial text, not part of the document
  ".cm-ghost": { color: "var(--ed-ghost)", whiteSpace: "pre-wrap", pointerEvents: "none", userSelect: "none" },
});
