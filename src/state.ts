import type { PaneIconId, WatermarkId } from "./assets/icons";
import { DEFAULT_FOUR_PANE_RATIOS, type LayoutPreset } from "./layout";
import { DEFAULT_SHORTCUTS, type ShortcutMap } from "./shortcuts";

export interface PaneMetadata {
  readonly id: string;
  title: string;
  icon: PaneIconId;
  watermark: WatermarkId;
  cwd: string;
  startupCmd?: string;
  hasError: boolean;
}

export interface WorkspaceProfile {
  readonly name: string;
  readonly rootPath: string;
}

export interface AppStateModel {
  activeViewId: string;
  profileName: string;
  appTitle: string;
  avatarPath: string | null;
  workspaceRoot: string;
  workspaces: WorkspaceProfile[];
  layoutPreset: LayoutPreset;
  paneRatios: number[];
  mainSplitRatio: number;
  focusedPaneId: string;
  isZoomed: boolean;
  isDomRendererForced: boolean;
  fontSize: number;
  shortcuts: ShortcutMap;
  panes: PaneMetadata[];
}

export const DEFAULT_WORKSPACE_ROOT = "/run/media/congthang/Data/Terminal";

let nextPaneCounter = 5;

export function createInitialAppState(): AppStateModel {
  const panes: PaneMetadata[] = [
    {
      id: "pane-1",
      title: "Files",
      icon: "folder",
      watermark: "none",
      cwd: DEFAULT_WORKSPACE_ROOT,
      hasError: false,
    },
    {
      id: "pane-2",
      title: "Claude",
      icon: "file",
      watermark: "none",
      cwd: DEFAULT_WORKSPACE_ROOT,
      hasError: false,
    },
    {
      id: "pane-3",
      title: "Codex",
      icon: "terminal",
      watermark: "swirl",
      cwd: DEFAULT_WORKSPACE_ROOT,
      hasError: false,
    },
    {
      id: "pane-4",
      title: "GPU",
      icon: "none",
      watermark: "none",
      cwd: DEFAULT_WORKSPACE_ROOT,
      hasError: false,
    },
  ];
  return {
    activeViewId: "home",
    profileName: "Cong Thang IT",
    appTitle: "CONG THANG IT",
    avatarPath: null,
    workspaceRoot: DEFAULT_WORKSPACE_ROOT,
    workspaces: [{ name: "Cong Thang IT", rootPath: DEFAULT_WORKSPACE_ROOT }],
    layoutPreset: "columns",
    paneRatios: [...DEFAULT_FOUR_PANE_RATIOS],
    mainSplitRatio: 55,
    focusedPaneId: "pane-2",
    isZoomed: false,
    isDomRendererForced: false,
    fontSize: 13,
    shortcuts: { ...DEFAULT_SHORTCUTS },
    panes,
  };
}

export function createNewPaneMetadata(cwd: string): PaneMetadata {
  const id = `pane-${nextPaneCounter}`;
  nextPaneCounter += 1;
  return {
    id,
    title: `Shell ${nextPaneCounter - 1}`,
    icon: "terminal",
    watermark: "none",
    cwd,
    hasError: false,
  };
}

export function syncPaneCounter(panes: readonly PaneMetadata[]): void {
  let highest = 0;
  for (const pane of panes) {
    const match = /^pane-(\d+)$/.exec(pane.id);
    if (match?.[1] !== undefined) {
      const parsed = Number.parseInt(match[1], 10);
      if (parsed > highest) {
        highest = parsed;
      }
    }
  }
  nextPaneCounter = Math.max(nextPaneCounter, highest + 1);
}
