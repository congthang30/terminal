import {
  applySplitterDelta,
  clampSingleSplitRatio,
  type computeLayoutPlan,
  DEFAULT_MIN_PANE_WIDTH_PX,
} from "../layout";

export interface LayoutSlotElement {
  readonly element: HTMLElement;
}

export interface LayoutStateTarget {
  readonly panes: readonly { readonly id: string }[];
  paneRatios: number[];
  mainSplitRatio: number;
  focusedPaneId: string;
}

export function mountLayoutTree(
  container: HTMLElement,
  state: LayoutStateTarget,
  plan: ReturnType<typeof computeLayoutPlan>,
  controllers: Map<string, LayoutSlotElement>,
  onResized: () => void,
): void {
  if (plan.preset === "single") {
    const idx = plan.visibleIndices[0] ?? 0;
    const pane = state.panes[idx];
    const ctrl = pane ? controllers.get(pane.id) : undefined;
    if (ctrl !== undefined) {
      ctrl.element.style.flex = "1 1 0%";
      container.appendChild(ctrl.element);
    }
    return;
  }

  if (plan.preset === "grid-2x2") {
    const grid = document.createElement("div");
    grid.className = "home-grid-2x2";
    for (const meta of state.panes) {
      const ctrl = controllers.get(meta.id);
      if (ctrl !== undefined) {
        ctrl.element.style.flex = "";
        grid.appendChild(ctrl.element);
      }
    }
    container.appendChild(grid);
    return;
  }

  if (plan.preset === "main-stack" && state.panes.length >= 2) {
    mountMainStack(container, state, plan.mainRatio, controllers, onResized);
    return;
  }

  mountColumns(container, state, plan.ratios, controllers, onResized);
}

export function updateActiveSplitters(container: HTMLElement, state: LayoutStateTarget): void {
  const splitters = container.querySelectorAll<HTMLElement>(".pane-splitter");
  for (const splitter of splitters) {
    const isAdjacent =
      splitter.dataset.leftId === state.focusedPaneId ||
      splitter.dataset.rightId === state.focusedPaneId;
    splitter.dataset.active = String(isAdjacent);
  }
}

function mountColumns(
  container: HTMLElement,
  state: LayoutStateTarget,
  ratios: readonly number[],
  controllers: Map<string, LayoutSlotElement>,
  onResized: () => void,
): void {
  state.panes.forEach((meta, index) => {
    const ctrl = controllers.get(meta.id);
    if (ctrl === undefined) {
      return;
    }
    ctrl.element.style.flex = `${ratios[index] ?? 25} 1 0%`;
    container.appendChild(ctrl.element);
    if (index < state.panes.length - 1) {
      const nextMeta = state.panes[index + 1];
      const isActive = meta.id === state.focusedPaneId || nextMeta?.id === state.focusedPaneId;
      const splitter = createDraggableSplitter(
        "vertical",
        isActive,
        (deltaPx) => {
          state.paneRatios = applySplitterDelta(
            state.paneRatios,
            index,
            deltaPx,
            container.clientWidth,
            DEFAULT_MIN_PANE_WIDTH_PX,
          );
          applyColumnFlex(state, controllers);
        },
        onResized,
      );
      splitter.dataset.leftId = meta.id;
      splitter.dataset.rightId = nextMeta?.id ?? "";
      container.appendChild(splitter);
    }
  });
}

function applyColumnFlex(
  state: LayoutStateTarget,
  controllers: Map<string, LayoutSlotElement>,
): void {
  state.panes.forEach((item, idx) => {
    const itemCtrl = controllers.get(item.id);
    if (itemCtrl !== undefined) {
      itemCtrl.element.style.flex = `${state.paneRatios[idx] ?? 25} 1 0%`;
    }
  });
}

function mountMainStack(
  container: HTMLElement,
  state: LayoutStateTarget,
  mainRatio: number,
  controllers: Map<string, LayoutSlotElement>,
  onResized: () => void,
): void {
  const firstMeta = state.panes[0];
  const firstCtrl = firstMeta ? controllers.get(firstMeta.id) : undefined;
  if (firstCtrl === undefined) {
    return;
  }
  firstCtrl.element.style.flex = `${mainRatio} 1 0%`;

  const stack = document.createElement("div");
  stack.className = "home-stack-column";
  stack.style.flex = `${100 - mainRatio} 1 0%`;

  const splitter = createDraggableSplitter(
    "vertical",
    true,
    (deltaPx) => {
      state.mainSplitRatio = clampSingleSplitRatio(
        state.mainSplitRatio,
        deltaPx,
        container.clientWidth,
        DEFAULT_MIN_PANE_WIDTH_PX,
      );
      firstCtrl.element.style.flex = `${state.mainSplitRatio} 1 0%`;
      stack.style.flex = `${100 - state.mainSplitRatio} 1 0%`;
    },
    onResized,
  );

  for (let index = 1; index < state.panes.length; index += 1) {
    const meta = state.panes[index];
    const ctrl = meta ? controllers.get(meta.id) : undefined;
    if (ctrl !== undefined) {
      ctrl.element.style.flex = "1 1 0%";
      stack.appendChild(ctrl.element);
    }
  }
  container.append(firstCtrl.element, splitter, stack);
}

function createDraggableSplitter(
  orientation: "vertical" | "horizontal",
  isActive: boolean,
  onDelta: (deltaPx: number) => void,
  onDragEnd: () => void,
): HTMLElement {
  const splitter = document.createElement("div");
  splitter.className = "pane-splitter";
  splitter.dataset.orientation = orientation;
  splitter.dataset.active = String(isActive);

  splitter.addEventListener("mousedown", (startEvent) => {
    if (startEvent.button !== 0) {
      return;
    }
    startEvent.preventDefault();
    let lastCoord = orientation === "vertical" ? startEvent.clientX : startEvent.clientY;
    splitter.dataset.active = "true";

    const onMove = (moveEvent: MouseEvent): void => {
      const nextCoord = orientation === "vertical" ? moveEvent.clientX : moveEvent.clientY;
      const delta = nextCoord - lastCoord;
      if (delta !== 0) {
        lastCoord = nextCoord;
        onDelta(delta);
      }
    };
    const onUp = (): void => {
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
      onDragEnd();
    };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  });
  return splitter;
}
