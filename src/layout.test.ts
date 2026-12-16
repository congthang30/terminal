import { describe, expect, it } from "vitest";

import {
  appendPaneRatio,
  applySplitterDelta,
  clampSingleSplitRatio,
  computeLayoutPlan,
  cycleFocusIndex,
  DEFAULT_FOUR_PANE_RATIOS,
  DEFAULT_MIN_PANE_WIDTH_PX,
  normalizeRatios,
  removePaneRatio,
} from "./layout";

describe("layout pure geometry", () => {
  it("normalizes ratios to sum to 100", () => {
    const result = normalizeRatios([2, 3, 5]);
    expect(result).toEqual([20, 30, 50]);
  });

  it("preserves screenshot default 23/24/28/25 ratios", () => {
    const result = normalizeRatios(DEFAULT_FOUR_PANE_RATIOS);
    expect(result).toEqual([23, 24, 28, 25]);
  });

  it("rebalances cleanly on append and remove", () => {
    const afterAdd = appendPaneRatio([50, 50]);
    expect(afterAdd).toHaveLength(3);
    const totalAdd = afterAdd.reduce((acc, value) => acc + value, 0);
    expect(totalAdd).toBeCloseTo(100, 6);

    const afterRemove = removePaneRatio([23, 24, 28, 25], 1);
    expect(afterRemove).toHaveLength(3);
    const totalRemove = afterRemove.reduce((acc, value) => acc + value, 0);
    expect(totalRemove).toBeCloseTo(100, 6);
  });

  it("clamps splitter drags to enforce minimum 260px pane width", () => {
    const containerPx = 1600;
    const resized = applySplitterDelta(
      [25, 25, 25, 25],
      0,
      -500,
      containerPx,
      DEFAULT_MIN_PANE_WIDTH_PX,
    );
    const leftWidthPx = ((resized[0] ?? 0) / 100) * containerPx;
    const rightWidthPx = ((resized[1] ?? 0) / 100) * containerPx;
    expect(leftWidthPx).toBeCloseTo(DEFAULT_MIN_PANE_WIDTH_PX, 4);
    expect(rightWidthPx).toBeCloseTo(800 - DEFAULT_MIN_PANE_WIDTH_PX, 4);
    expect(resized[2]).toBeCloseTo(25, 6);
    expect(resized[3]).toBeCloseTo(25, 6);
  });

  it("clamps main-stack ratio within safe bounds", () => {
    const widened = clampSingleSplitRatio(55, 900, 1200, DEFAULT_MIN_PANE_WIDTH_PX);
    expect(widened).toBeCloseTo(100 - (260 / 1200) * 100, 4);

    const narrowed = clampSingleSplitRatio(55, -900, 1200, DEFAULT_MIN_PANE_WIDTH_PX);
    expect(narrowed).toBeCloseTo((260 / 1200) * 100, 4);
  });

  it("cycles pane focus in both directions with wrap-around", () => {
    expect(cycleFocusIndex(0, 4, "prev")).toBe(3);
    expect(cycleFocusIndex(3, 4, "next")).toBe(0);
    expect(cycleFocusIndex(1, 4, "next")).toBe(2);
    expect(cycleFocusIndex(0, 0, "next")).toBe(-1);
  });

  it("computes single/zoomed plan showing only focused pane", () => {
    const zoomed = computeLayoutPlan("columns", 4, 2, [23, 24, 28, 25], 55, true);
    expect(zoomed.preset).toBe("single");
    expect(zoomed.visibleIndices).toEqual([2]);

    const mainStack = computeLayoutPlan("main-stack", 4, 1, [23, 24, 28, 25], 60, false);
    expect(mainStack.preset).toBe("main-stack");
    expect(mainStack.mainRatio).toBe(60);
    expect(mainStack.stackRatios).toHaveLength(3);
  });

  it("forces single full-width layout when only one pane exists in any preset", () => {
    const gridSingle = computeLayoutPlan("grid-2x2", 1, 0, [100], 55, false);
    expect(gridSingle.preset).toBe("single");
    expect(gridSingle.ratios).toEqual([100]);
    expect(gridSingle.visibleIndices).toEqual([0]);

    const stackSingle = computeLayoutPlan("main-stack", 1, 0, [100], 55, false);
    expect(stackSingle.preset).toBe("single");
  });
});
