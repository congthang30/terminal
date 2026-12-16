export type SyntaxTokenKind =
  "plain" | "keyword" | "type" | "string" | "number" | "comment" | "function" | "property" | "tag";

export interface SyntaxToken {
  readonly kind: SyntaxTokenKind;
  readonly text: string;
}

type LangFamily = "c-like" | "json" | "toml" | "css" | "markup" | "hash" | "markdown" | "plain";

const MAX_HIGHLIGHT_CHARS = 150_000;

const C_LIKE_KEYWORDS = new Set([
  "as",
  "async",
  "await",
  "break",
  "case",
  "catch",
  "class",
  "const",
  "continue",
  "crate",
  "default",
  "delete",
  "do",
  "else",
  "enum",
  "export",
  "extends",
  "extern",
  "false",
  "finally",
  "fn",
  "for",
  "from",
  "function",
  "if",
  "impl",
  "import",
  "in",
  "instanceof",
  "interface",
  "let",
  "loop",
  "match",
  "mod",
  "move",
  "mut",
  "new",
  "null",
  "of",
  "pub",
  "readonly",
  "ref",
  "return",
  "self",
  "Self",
  "static",
  "struct",
  "super",
  "switch",
  "this",
  "throw",
  "trait",
  "true",
  "try",
  "type",
  "typeof",
  "undefined",
  "unsafe",
  "use",
  "var",
  "void",
  "where",
  "while",
  "yield",
]);

const HASH_KEYWORDS = new Set([
  "and",
  "as",
  "async",
  "await",
  "break",
  "case",
  "class",
  "continue",
  "def",
  "do",
  "done",
  "elif",
  "else",
  "esac",
  "export",
  "false",
  "fi",
  "for",
  "from",
  "function",
  "if",
  "import",
  "in",
  "is",
  "lambda",
  "local",
  "None",
  "not",
  "or",
  "pass",
  "return",
  "then",
  "true",
  "True",
  "False",
  "try",
  "while",
  "with",
  "yield",
]);

const PRIMITIVE_TYPES = new Set([
  "bool",
  "boolean",
  "char",
  "f32",
  "f64",
  "i8",
  "i16",
  "i32",
  "i64",
  "isize",
  "never",
  "number",
  "object",
  "str",
  "string",
  "symbol",
  "u8",
  "u16",
  "u32",
  "u64",
  "unknown",
  "usize",
]);

const TOKEN_PATTERNS: Record<Exclude<LangFamily, "plain">, RegExp> = {
  "c-like":
    /(\/\/[^\n]*|\/\*[\s\S]*?\*\/)|("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`)|(\b0x[0-9a-fA-F_]+\b|\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b)|(\b[A-Za-z_][A-Za-z0-9_]*\b(?=\s*\())|(\b[A-Za-z_][A-Za-z0-9_]*\b)/g,
  json: /("(?:\\.|[^"\\])*")(?=\s*:)|("(?:\\.|[^"\\])*")|(\b-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b)|(\b(?:true|false|null)\b)/g,
  toml: /(#[^\n]*)|(\[[^\]]+\])|("(?:\\.|[^"\\])*"|'[^']*')|(\b[A-Za-z0-9_-]+\b(?=\s*=))|(\b\d+(?:\.\d+)?\b)|(\b(?:true|false)\b)/g,
  css: /(\/\*[\s\S]*?\*\/)|("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*')|(@[A-Za-z-]+)|(--[A-Za-z0-9-]+)|([A-Za-z-]+(?=\s*:))|(#[0-9a-fA-F]{3,8}\b|\b\d+(?:\.\d+)?(?:px|rem|em|%|vh|vw|ms|s)?\b)|([.#][A-Za-z_][A-Za-z0-9_-]*)/g,
  markup:
    /(<!--[\s\S]*?-->)|("(?:\\.|[^"\\])*"|'[^']*')|(<\/?[A-Za-z][A-Za-z0-9:-]*|\/>|>)|(\b[A-Za-z:-]+(?==))/g,
  hash: /(#[^\n]*)|("(?:\\.|[^"\\])*"|'[^']*')|(\$\{?[A-Za-z_][A-Za-z0-9_]*\}?)|(\b\d+(?:\.\d+)?\b)|(\b[A-Za-z_][A-Za-z0-9_]*\b)/g,
  markdown: /(^#{1,6}\s[^\n]*)|(`[^`\n]+`)|(\*\*[^*\n]+\*\*)|(\[[^\]]+\]\([^)]+\))/gm,
};

export function resolveLanguageFamily(extension: string | null): LangFamily {
  if (extension === null) {
    return "plain";
  }
  const ext = extension.toLowerCase();
  if (["ts", "tsx", "js", "jsx", "mjs", "cjs", "rs", "c", "h", "cpp", "go", "java"].includes(ext)) {
    return "c-like";
  }
  if (ext === "json" || ext === "jsonc") {
    return "json";
  }
  if (ext === "toml") {
    return "toml";
  }
  if (ext === "css" || ext === "scss") {
    return "css";
  }
  if (["html", "htm", "xml", "svg"].includes(ext)) {
    return "markup";
  }
  if (["sh", "bash", "zsh", "py", "yml", "yaml", "conf", "env", "dockerfile"].includes(ext)) {
    return "hash";
  }
  if (ext === "md" || ext === "markdown") {
    return "markdown";
  }
  return "plain";
}

export function tokenizeCode(content: string, extension: string | null): SyntaxToken[] {
  const family = resolveLanguageFamily(extension);
  if (family === "plain" || content.length > MAX_HIGHLIGHT_CHARS) {
    return [{ kind: "plain", text: content }];
  }

  const baseRegex = TOKEN_PATTERNS[family];
  const regex = new RegExp(baseRegex.source, baseRegex.flags);
  const tokens: SyntaxToken[] = [];
  let cursor = 0;

  let match = regex.exec(content);
  while (match !== null) {
    const start = match.index;
    if (start > cursor) {
      tokens.push({ kind: "plain", text: content.slice(cursor, start) });
    }
    const matchedText = match[0];
    tokens.push({ kind: classifyMatch(family, match), text: matchedText });
    cursor = start + matchedText.length;
    if (matchedText.length === 0) {
      regex.lastIndex += 1;
    }
    match = regex.exec(content);
  }

  if (cursor < content.length) {
    tokens.push({ kind: "plain", text: content.slice(cursor) });
  }
  return tokens;
}

export function renderHighlightedFragment(
  content: string,
  extension: string | null,
): DocumentFragment {
  const fragment = document.createDocumentFragment();
  const tokens = tokenizeCode(content, extension);
  for (const token of tokens) {
    if (token.kind === "plain") {
      fragment.appendChild(document.createTextNode(token.text));
      continue;
    }
    const span = document.createElement("span");
    span.className = `syn-${token.kind}`;
    span.textContent = token.text;
    fragment.appendChild(span);
  }
  return fragment;
}

function classifyMatch(
  family: Exclude<LangFamily, "plain">,
  match: RegExpExecArray,
): SyntaxTokenKind {
  if (family === "c-like") {
    if (match[1] !== undefined) return "comment";
    if (match[2] !== undefined) return "string";
    if (match[3] !== undefined) return "number";
    if (match[4] !== undefined) return C_LIKE_KEYWORDS.has(match[4]) ? "keyword" : "function";
    return classifyIdentifier(match[5] ?? "");
  }
  if (family === "json") {
    if (match[1] !== undefined) return "property";
    if (match[2] !== undefined) return "string";
    if (match[3] !== undefined) return "number";
    return "keyword";
  }
  if (family === "toml") {
    if (match[1] !== undefined) return "comment";
    if (match[2] !== undefined) return "tag";
    if (match[3] !== undefined) return "string";
    if (match[4] !== undefined) return "property";
    if (match[5] !== undefined) return "number";
    return "keyword";
  }
  if (family === "css") {
    if (match[1] !== undefined) return "comment";
    if (match[2] !== undefined) return "string";
    if (match[3] !== undefined) return "keyword";
    if (match[4] !== undefined || match[5] !== undefined) return "property";
    if (match[6] !== undefined) return "number";
    return "tag";
  }
  if (family === "markup") {
    if (match[1] !== undefined) return "comment";
    if (match[2] !== undefined) return "string";
    if (match[3] !== undefined) return "tag";
    return "property";
  }
  if (family === "hash") {
    if (match[1] !== undefined) return "comment";
    if (match[2] !== undefined) return "string";
    if (match[3] !== undefined) return "property";
    if (match[4] !== undefined) return "number";
    return HASH_KEYWORDS.has(match[5] ?? "") ? "keyword" : "plain";
  }
  if (match[1] !== undefined) return "tag";
  if (match[2] !== undefined) return "string";
  if (match[3] !== undefined) return "keyword";
  return "property";
}

function classifyIdentifier(word: string): SyntaxTokenKind {
  if (C_LIKE_KEYWORDS.has(word)) {
    return "keyword";
  }
  if (PRIMITIVE_TYPES.has(word)) {
    return "type";
  }
  const firstChar = word[0];
  if (firstChar !== undefined && firstChar >= "A" && firstChar <= "Z") {
    return "type";
  }
  return "plain";
}
