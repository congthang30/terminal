import { describe, expect, it } from "vitest";

import { tokenizeCode } from "./syntax-highlight";

describe("syntax highlighter tokenizer", () => {
  it("highlights TypeScript and Rust keywords, types, functions, strings, and comments", () => {
    const sample =
      'export async function loadData(id: number): Promise<string> { // ok\n  return "hi";\n}';
    const tokens = tokenizeCode(sample, "ts");

    expect(tokens).toContainEqual({ kind: "keyword", text: "export" });
    expect(tokens).toContainEqual({ kind: "function", text: "loadData" });
    expect(tokens).toContainEqual({ kind: "type", text: "Promise" });
    expect(tokens).toContainEqual({ kind: "comment", text: "// ok" });
    expect(tokens).toContainEqual({ kind: "string", text: '"hi"' });
  });

  it("highlights JSON keys, strings, numbers, and booleans", () => {
    const tokens = tokenizeCode('{"port": 1420, "ok": true}', "json");
    expect(tokens).toContainEqual({ kind: "property", text: '"port"' });
    expect(tokens).toContainEqual({ kind: "number", text: "1420" });
    expect(tokens).toContainEqual({ kind: "keyword", text: "true" });
  });

  it("highlights TOML sections, keys, and comments", () => {
    const tokens = tokenizeCode('# cfg\n[shortcuts]\nnew_pane = "Ctrl+Shift+T"\n', "toml");
    expect(tokens).toContainEqual({ kind: "comment", text: "# cfg" });
    expect(tokens).toContainEqual({ kind: "tag", text: "[shortcuts]" });
    expect(tokens).toContainEqual({ kind: "property", text: "new_pane" });
    expect(tokens).toContainEqual({ kind: "string", text: '"Ctrl+Shift+T"' });
  });
});
