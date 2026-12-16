import type { PaneIconId, WatermarkId } from "./assets/icons";
import type { LayoutPreset } from "./layout";
import { DEFAULT_SHORTCUTS, type ShortcutMap } from "./shortcuts";
import { DEFAULT_THEME_ID } from "./themes";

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
  themeId: string;
  shortcuts: ShortcutMap;
  panes: PaneMetadata[];
}

export const DEFAULT_WORKSPACE_ROOT = "/run/media/congthang/Data/Terminal";

let nextPaneCounter = 2;

export function createInitialAppState(): AppStateModel {
  const panes: PaneMetadata[] = [
    {
      id: "pane-1",
      title: "",
      icon: "terminal",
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
    paneRatios: [100],
    mainSplitRatio: 55,
    focusedPaneId: "pane-1",
    isZoomed: false,
    isDomRendererForced: false,
    fontSize: 13,
    themeId: DEFAULT_THEME_ID,
    shortcuts: { ...DEFAULT_SHORTCUTS },
    panes,
  };
}

export interface NewPaneOptions {
  readonly title?: string;
  readonly icon?: PaneIconId;
  readonly watermark?: WatermarkId;
  readonly startupCmd?: string;
}

export function createNewPaneMetadata(
  cwd: string,
  options?: NewPaneOptions,
  idPrefix = "pane",
): PaneMetadata {
  const paneNumber = nextPaneCounter;
  nextPaneCounter += 1;
  return {
    id: `${idPrefix}-${paneNumber}`,
    title: options?.title ?? "",
    icon: options?.icon ?? "terminal",
    watermark: options?.watermark ?? "none",
    cwd,
    startupCmd: options?.startupCmd,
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
