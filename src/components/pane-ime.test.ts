import { describe, expect, it } from "vitest";

import { createFifoWriter, createImeEventHandlers, normalizeTerminalInput } from "./pane-ime";

function makeCompositionEvent(data: string): {
  event: CompositionEvent;
  wasStopped: () => boolean;
} {
  let stopped = false;
  const event = {
    data,
    stopImmediatePropagation: () => {
      stopped = true;
    },
  } as unknown as CompositionEvent;
  return { event, wasStopped: () => stopped };
}

function makeInputEvent(
  inputType: string,
  data: string,
): { event: InputEvent; wasStopped: () => boolean } {
  let stopped = false;
  const event = {
    inputType,
    data,
    stopImmediatePropagation: () => {
      stopped = true;
    },
  } as unknown as InputEvent;
  return { event, wasStopped: () => stopped };
}

describe("WebKitGTK + ibus-unikey IME guard", () => {
  it("commits composed text once and blocks duplicate WebKitGTK insertText", () => {
    const committed: string[] = [];
    const preedits: string[] = [];
    const fakeTextarea = { value: "stale" } as HTMLTextAreaElement;
    let clock = 100;

    const handlers = createImeEventHandlers({
      onCommitText: (text) => committed.push(text),
      onPreeditChange: (text) => preedits.push(text),
      getTextarea: () => fakeTextarea,
      now: () => clock,
    });

    handlers.handleCompositionStart(makeCompositionEvent("").event);
    expect(fakeTextarea.value).toBe("");
    handlers.handleCompositionUpdate(makeCompositionEvent("Terminal").event);
    handlers.handleCompositionEnd(makeCompositionEvent("Terminal").event);

    clock += 5;
    const dupInput = makeInputEvent("insertText", "Terminal");
    handlers.handleInput(dupInput.event);

    expect(committed).toEqual(["Terminal"]);
    expect(dupInput.wasStopped()).toBe(true);
    expect(preedits).toEqual(["", "Terminal", ""]);
  });

  it("ignores orphaned WebKitGTK compositionend without compositionstart", () => {
    const committed: string[] = [];
    const handlers = createImeEventHandlers({
      onCommitText: (text) => committed.push(text),
      onPreeditChange: () => {
        // intentionally unused in orphan test
      },
      getTextarea: () => undefined,
    });

    const ghost = makeCompositionEvent("Terminal");
    handlers.handleCompositionEnd(ghost.event);

    expect(ghost.wasStopped()).toBe(true);
    expect(committed).toEqual([]);
  });

  it("normalizes non-breaking spaces to ASCII spaces for shell commands", () => {
    expect(normalizeTerminalInput("cd\u00A0Terminal")).toBe("cd Terminal");
    expect(normalizeTerminalInput("Tiếng\u00A0Việt")).toBe("Tiếng Việt");
  });

  it("serializes async PTY writes in strict FIFO order", async () => {
    const order: string[] = [];
    const decoder = new TextDecoder();
    const enqueue = createFifoWriter(
      async (bytes) => {
        const text = decoder.decode(bytes);
        const delayMs = text === "cd" ? 20 : 2;
        await new Promise((resolve) => setTimeout(resolve, delayMs));
        order.push(text);
      },
      () => {
        // no error expected
      },
    );

    const enc = new TextEncoder();
    enqueue(enc.encode("cd"));
    enqueue(enc.encode(" "));
    enqueue(enc.encode("Terminal"));

    await new Promise((resolve) => setTimeout(resolve, 60));
    expect(order).toEqual(["cd", " ", "Terminal"]);
  });
});
