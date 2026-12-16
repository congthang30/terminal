import { PANE_ICONS, type PaneIconId, WATERMARK_ICONS, type WatermarkId } from "./assets/icons";
import {
  type AppConfigDto,
  configLoad,
  type SessionStateDto,
  sessionLoad,
  sessionSave,
} from "./ipc";
import { type LayoutPreset, normalizeRatios } from "./layout";
import {
  type AppStateModel,
  type PaneMetadata,
  syncPaneCounter,
  type WorkspaceProfile,
} from "./state";

const SESSION_SAVE_DEBOUNCE_MS = 350;

export async function hydrateStateFromDisk(state: AppStateModel): Promise<void> {
  try {
    const config = await configLoad();
    applyConfigToState(state, config);
  } catch (error) {
    console.warn(`[ct-terminal] config_load failed; using defaults: ${String(error)}`);
  }

  try {
    const session = await sessionLoad();
    applySessionToState(state, session);
  } catch (error) {
    console.warn(`[ct-terminal] session_load failed; using config defaults: ${String(error)}`);
  }
}

export function applyConfigToState(state: AppStateModel, config: AppConfigDto): void {
  state.profileName = config.profileName;
  state.appTitle = config.appTitle;
  state.avatarPath = config.avatarPath;
  state.workspaceRoot = config.workspaceRoot;
  state.fontSize = config.fontSize;
  if (typeof config.theme === "string" && config.theme.trim().length > 0) {
    state.themeId = config.theme.trim();
  }
  state.isDomRendererForced = config.forceDomRenderer;
  state.shortcuts = { ...config.shortcuts };
  state.workspaces =
    config.workspaces.length > 0
      ? config.workspaces.map(
          (ws): WorkspaceProfile => ({
            name: ws.name,
            rootPath: ws.rootPath,
          }),
        )
      : [{ name: config.profileName, rootPath: config.workspaceRoot }];
}

export function applySessionToState(state: AppStateModel, session: SessionStateDto): void {
  if (session.panes.length === 0) {
    return;
  }
  state.profileName = session.activeWorkspace || state.profileName;
  state.workspaceRoot = session.workspaceRoot || state.workspaceRoot;
  state.layoutPreset = parseLayoutPreset(session.layoutPreset);
  state.mainSplitRatio = session.mainSplitRatio;
  if (typeof session.fontSize === "number" && session.fontSize >= 8 && session.fontSize <= 48) {
    state.fontSize = session.fontSize;
  }
  if (typeof session.theme === "string" && session.theme.trim().length > 0) {
    state.themeId = session.theme.trim();
  }
  state.panes = session.panes.map(
    (saved): PaneMetadata => ({
      id: saved.id,
      title: normalizePaneTitle(saved.title),
      icon: parsePaneIcon(saved.icon),
      watermark: parseWatermark(saved.watermark),
      cwd: saved.cwd || state.workspaceRoot,
      startupCmd: saved.startupCmd ?? undefined,
      hasError: false,
    }),
  );
  state.paneRatios = normalizeRatios(session.panes.map((saved) => saved.ratio));
  const hasSavedFocus = state.panes.some((pane) => pane.id === session.focusedPaneId);
  state.focusedPaneId = hasSavedFocus ? session.focusedPaneId : (state.panes[0]?.id ?? "pane-1");
  syncPaneCounter(state.panes);
}

export function buildSessionPayload(state: AppStateModel): SessionStateDto {
  const normalized = normalizeRatios(state.paneRatios);
  return {
    activeWorkspace: state.profileName,
    workspaceRoot: state.workspaceRoot,
    layoutPreset: state.layoutPreset,
    mainSplitRatio: state.mainSplitRatio,
    focusedPaneId: state.focusedPaneId,
    fontSize: state.fontSize,
    theme: state.themeId,
    panes: state.panes.map((pane, index) => ({
      id: pane.id,
      title: pane.title,
      icon: pane.icon,
      watermark: pane.watermark,
      cwd: pane.cwd,
      startupCmd: pane.startupCmd ?? null,
      ratio: normalized[index] ?? 100 / Math.max(1, state.panes.length),
    })),
  };
}

export function createDebouncedSessionSaver(state: AppStateModel): {
  schedule: () => void;
  flushNow: () => Promise<void>;
} {
  let timer: number | null = null;
  const saveNow = async (): Promise<void> => {
    if (timer !== null) {
      window.clearTimeout(timer);
      timer = null;
    }
    try {
      await sessionSave(buildSessionPayload(state));
    } catch (error) {
      console.warn(`[ct-terminal] session_save failed: ${String(error)}`);
    }
  };
  return {
    schedule: () => {
      if (timer !== null) {
        window.clearTimeout(timer);
      }
      timer = window.setTimeout(() => {
        timer = null;
        void saveNow();
      }, SESSION_SAVE_DEBOUNCE_MS);
    },
    flushNow: saveNow,
  };
}

function parseLayoutPreset(raw: string): LayoutPreset {
  if (raw === "columns" || raw === "grid-2x2" || raw === "main-stack" || raw === "single") {
    return raw;
  }
  return "columns";
}

function parsePaneIcon(raw: string): PaneIconId {
  return raw in PANE_ICONS ? (raw as PaneIconId) : "none";
}

function normalizePaneTitle(raw: string): string {
  const trimmed = raw.trim();
  return /^Terminal(\s+\d+)?$/i.test(trimmed) ? "" : raw;
}

function parseWatermark(raw: string): WatermarkId {
  return raw in WATERMARK_ICONS ? (raw as WatermarkId) : "none";
}
