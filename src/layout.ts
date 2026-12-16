export type LayoutPreset = "columns" | "grid-2x2" | "main-stack" | "single";

export const DEFAULT_MIN_PANE_WIDTH_PX = 260;
export const DEFAULT_FOUR_PANE_RATIOS: readonly number[] = [23, 24, 28, 25];

export interface GridPlacement {
  readonly paneIndex: number;
  readonly row: number;
  readonly col: number;
  readonly rowSpan: number;
  readonly colSpan: number;
}

export interface LayoutPlan {
  readonly preset: LayoutPreset;
  readonly ratios: readonly number[];
  readonly mainRatio: number;
  readonly stackRatios: readonly number[];
  readonly visibleIndices: readonly number[];
}

export function normalizeRatios(ratios: readonly number[]): number[] {
  if (ratios.length === 0) {
    return [];
  }
  const positive = ratios.map((value) => (Number.isFinite(value) && value > 0 ? value : 1));
  const total = positive.reduce((sum, value) => sum + value, 0);
  if (total <= 0) {
    const equal = 100 / positive.length;
    return positive.map(() => equal);
  }
  return positive.map((value) => (value * 100) / total);
}

export function appendPaneRatio(ratios: readonly number[]): number[] {
  if (ratios.length === 0) {
    return [100];
  }
  const normalized = normalizeRatios(ratios);
  const newShare = 100 / (normalized.length + 1);
  const scale = (100 - newShare) / 100;
  return [...normalized.map((value) => value * scale), newShare];
}

export function removePaneRatio(ratios: readonly number[], removeIndex: number): number[] {
  if (removeIndex < 0 || removeIndex >= ratios.length) {
    return normalizeRatios(ratios);
  }
  const remaining = ratios.filter((_, index) => index !== removeIndex);
  return normalizeRatios(remaining);
}

export function applySplitterDelta(
  ratios: readonly number[],
  leftIndex: number,
  deltaPx: number,
  containerSizePx: number,
  minPaneSizePx: number = DEFAULT_MIN_PANE_WIDTH_PX,
): number[] {
  const normalized = normalizeRatios(ratios);
  const rightIndex = leftIndex + 1;
  if (leftIndex < 0 || rightIndex >= normalized.length || containerSizePx <= 0) {
    return normalized;
  }
  const leftRatio = normalized[leftIndex] ?? 0;
  const rightRatio = normalized[rightIndex] ?? 0;
  const pairTotal = leftRatio + rightRatio;

  const rawMinPercent = (minPaneSizePx / containerSizePx) * 100;
  const minPercent = Math.min(rawMinPercent, pairTotal / 2);
  const deltaPercent = (deltaPx / containerSizePx) * 100;

  const clampedLeft = clamp(leftRatio + deltaPercent, minPercent, pairTotal - minPercent);
  const nextRight = pairTotal - clampedLeft;

  const next = [...normalized];
  next[leftIndex] = clampedLeft;
  next[rightIndex] = nextRight;
  return next;
}

export function clampSingleSplitRatio(
  currentPercent: number,
  deltaPx: number,
  containerSizePx: number,
  minPaneSizePx: number = DEFAULT_MIN_PANE_WIDTH_PX,
): number {
  if (containerSizePx <= 0) {
    return clamp(currentPercent, 20, 80);
  }
  const minPercent = Math.min((minPaneSizePx / containerSizePx) * 100, 45);
  const deltaPercent = (deltaPx / containerSizePx) * 100;
  return clamp(currentPercent + deltaPercent, minPercent, 100 - minPercent);
}

export function cycleFocusIndex(
  currentIndex: number,
  paneCount: number,
  direction: "prev" | "next",
): number {
  if (paneCount <= 0) {
    return -1;
  }
  const safeCurrent = currentIndex < 0 || currentIndex >= paneCount ? 0 : currentIndex;
  const step = direction === "next" ? 1 : -1;
  return (safeCurrent + step + paneCount) % paneCount;
}

export function computeLayoutPlan(
  preset: LayoutPreset,
  paneCount: number,
  focusedIndex: number,
  ratios: readonly number[],
  mainRatio: number,
  isZoomed: boolean,
): LayoutPlan {
  if (paneCount <= 0) {
    return {
      preset,
      ratios: [],
      mainRatio: 55,
      stackRatios: [],
      visibleIndices: [],
    };
  }
  const safeFocus = clamp(focusedIndex, 0, paneCount - 1);
  if (isZoomed || preset === "single" || paneCount === 1) {
    return {
      preset: isZoomed ? "single" : preset,
      ratios: [100],
      mainRatio: 100,
      stackRatios: [],
      visibleIndices: [safeFocus],
    };
  }
  const allIndices = Array.from({ length: paneCount }, (_, idx) => idx);
  const normalized = normalizeRatios(
    ratios.length === paneCount ? ratios : allIndices.map(() => 100 / paneCount),
  );
  const stackCount = Math.max(0, paneCount - 1);
  const stackRatios = normalizeRatios(Array.from({ length: stackCount }, () => 1));

  return {
    preset,
    ratios: normalized,
    mainRatio: clamp(mainRatio, 25, 80),
    stackRatios,
    visibleIndices: allIndices,
  };
}

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}
