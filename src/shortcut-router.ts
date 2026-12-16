import { NAV_TABS } from "./components/topbar";
import { matchGlobalShortcut, type ShortcutAction } from "./shortcuts";
import type { AppStateModel } from "./state";
import type { HomeViewHandle } from "./views/home";

const IME_KEY_CODE = 229;

export interface ShortcutRouterTargets {
  readonly onSelectView: (viewId: string) => void;
  readonly onOpenAgentPicker: () => void;
  readonly onFontSizeChanged: () => void;
  readonly homeView: HomeViewHandle;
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
      dispatchShortcut(action, targets);
    },
    true,
  );
}

function dispatchShortcut(action: ShortcutAction, targets: ShortcutRouterTargets): void {
  if (action === "new_pane") {
    targets.onSelectView("home");
    targets.onOpenAgentPicker();
    return;
  }
  if (action === "close_pane") {
    void targets.homeView.closeFocusedPane();
    return;
  }
  if (action === "focus_prev_pane") {
    targets.homeView.focusRelative("prev");
    return;
  }
  if (action === "focus_next_pane") {
    targets.homeView.focusRelative("next");
    return;
  }
  if (action === "zoom_pane") {
    targets.homeView.toggleZoom();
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
