import { NAV_TABS } from "./components/topbar";
import { matchGlobalShortcut, type ShortcutAction } from "./shortcuts";
import type { AppStateModel } from "./state";
import type { HomeViewHandle } from "./views/home";

const IME_KEY_CODE = 229;

export function wireGlobalShortcuts(
  state: AppStateModel,
  onSelectView: (viewId: string) => void,
  homeView: HomeViewHandle,
): void {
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
      dispatchShortcut(action, onSelectView, homeView);
    },
    true,
  );
}

function dispatchShortcut(
  action: ShortcutAction,
  onSelectView: (viewId: string) => void,
  homeView: HomeViewHandle,
): void {
  if (action === "new_pane") {
    onSelectView("home");
    homeView.addPane();
    return;
  }
  if (action === "close_pane") {
    void homeView.closeFocusedPane();
    return;
  }
  if (action === "focus_prev_pane") {
    homeView.focusRelative("prev");
    return;
  }
  if (action === "focus_next_pane") {
    homeView.focusRelative("next");
    return;
  }
  if (action === "zoom_pane") {
    homeView.toggleZoom();
    return;
  }
  if (action === "zoom_in") {
    homeView.adjustFontSize(1);
    return;
  }
  if (action === "zoom_out") {
    homeView.adjustFontSize(-1);
    return;
  }
  if (action === "zoom_reset") {
    homeView.resetFontSize();
    return;
  }
  if (action.startsWith("view_")) {
    const digit = action.slice("view_".length);
    const tab = NAV_TABS.find((item) => item.digit === digit);
    if (tab !== undefined) {
      onSelectView(tab.id);
    }
  }
}
