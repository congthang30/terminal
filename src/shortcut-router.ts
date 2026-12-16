import { NAV_TABS } from "./components/topbar";
import { matchGlobalShortcut, type ShortcutAction } from "./shortcuts";
import type { AppStateModel } from "./state";
import type { HomeViewHandle } from "./views/home";
import type { TerminalViewHandle } from "./views/terminal";

const IME_KEY_CODE = 229;

export interface ShortcutRouterTargets {
  readonly onSelectView: (viewId: string) => void;
  readonly onOpenAgentPicker: () => void;
  readonly onFontSizeChanged: () => void;
  readonly homeView: HomeViewHandle;
  readonly terminalView: TerminalViewHandle;
}

export function wireGlobalShortcuts(state: AppStateModel, targets: ShortcutRouterTargets): void {
  window.addEventListener(
    "keydown",
    (event) => {
      if (event.isComposing || event.keyCode === IME_KEY_CODE) {
        return;
      }
      const action = matchGlobalShortcut(event, state.shortcuts);
      if (action === null) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      dispatchShortcut(action, state, targets);
    },
    true,
  );
}

function dispatchShortcut(
  action: ShortcutAction,
  state: AppStateModel,
  targets: ShortcutRouterTargets,
): void {
  const isTerminalTab = state.activeViewId === "terminal";
  if (action === "new_pane") {
    if (isTerminalTab) {
      targets.terminalView.addPane();
      return;
    }
    targets.onSelectView("home");
    targets.onOpenAgentPicker();
    return;
  }
  if (action === "close_pane") {
    void (isTerminalTab
      ? targets.terminalView.closeFocusedPane()
      : targets.homeView.closeFocusedPane());
    return;
  }
  if (action === "focus_prev_pane") {
    (isTerminalTab ? targets.terminalView : targets.homeView).focusRelative("prev");
    return;
  }
  if (action === "focus_next_pane") {
    (isTerminalTab ? targets.terminalView : targets.homeView).focusRelative("next");
    return;
  }
  if (action === "zoom_pane") {
    (isTerminalTab ? targets.terminalView : targets.homeView).toggleZoom();
    return;
  }
  if (action === "zoom_in") {
    targets.homeView.adjustFontSize(1);
    targets.onFontSizeChanged();
    return;
  }
  if (action === "zoom_out") {
    targets.homeView.adjustFontSize(-1);
    targets.onFontSizeChanged();
    return;
  }
  if (action === "zoom_reset") {
    targets.homeView.resetFontSize();
    targets.onFontSizeChanged();
    return;
  }
  if (action.startsWith("view_")) {
    const digit = action.slice("view_".length);
    const tab = NAV_TABS.find((item) => item.digit === digit);
    if (tab !== undefined) {
      targets.onSelectView(tab.id);
    }
  }
}
