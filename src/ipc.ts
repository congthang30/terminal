import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { ShortcutMap } from "./shortcuts";

export interface IpcError {
  readonly code: string;
  readonly message: string;
}

export interface PtySpawnRequest {
  readonly paneId: string;
  readonly cols: number;
  readonly rows: number;
  readonly cwd?: string;
  readonly shell?: string;
  readonly startupCmd?: string;
  readonly onOutput: (bytes: Uint8Array) => void;
}

export interface PtySpawnResult {
  readonly pid: number;
}

export interface PtyExitEvent {
  readonly paneId: string;
  readonly exitCode: number | null;
}

export interface ForegroundJobsResult {
  readonly busyPaneIds: readonly string[];
}

export interface SysStatsSnapshot {
  readonly shell: string;
  readonly cpuPercent: number;
  readonly ramUsedBytes: number;
  readonly ramTotalBytes: number;
}

export interface WorkspaceProfileDto {
  readonly name: string;
  readonly rootPath: string;
}

export interface PaneTemplateDto {
  readonly title: string;
  readonly icon: string;
  readonly watermark: string;
  readonly cwd: string | null;
  readonly startupCmd: string | null;
  readonly ratio: number;
}

export interface AppConfigDto {
  readonly profileName: string;
  readonly appTitle: string;
  readonly avatarPath: string | null;
  readonly workspaceRoot: string;
  readonly fontSize: number;
  readonly forceDomRenderer: boolean;
  readonly workspaces: readonly WorkspaceProfileDto[];
  readonly shortcuts: ShortcutMap;
  readonly defaultPanes: readonly PaneTemplateDto[];
}

export interface SavedPaneStateDto {
  readonly id: string;
  readonly title: string;
  readonly icon: string;
  readonly watermark: string;
  readonly cwd: string;
  readonly startupCmd: string | null;
  readonly ratio: number;
}

export interface SessionStateDto {
  readonly activeWorkspace: string;
  readonly workspaceRoot: string;
  readonly layoutPreset: string;
  readonly mainSplitRatio: number;
  readonly focusedPaneId: string;
  readonly fontSize?: number | null;
  readonly panes: readonly SavedPaneStateDto[];
}

export interface PortEntryDto {
  readonly protocol: string;
  readonly address: string;
  readonly port: number;
  readonly state: string;
  readonly pid: number | null;
  readonly processName: string | null;
  readonly commandLine: string | null;
}

export interface DockerContainerDto {
  readonly id: string;
  readonly name: string;
  readonly image: string;
  readonly state: string;
  readonly status: string;
  readonly ports: string;
  readonly project: string | null;
}

export type DockerContainerAction = "start" | "stop" | "restart";

export interface FileEntryDto {
  readonly name: string;
  readonly path: string;
  readonly isDir: boolean;
  readonly isHidden: boolean;
  readonly sizeBytes: number;
  readonly extension: string | null;
}

export interface FilePreviewDto {
  readonly path: string;
  readonly sizeBytes: number;
  readonly isBinary: boolean;
  readonly isTruncated: boolean;
  readonly content: string;
}

export function normalizeIpcError(error: unknown): IpcError {
  if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
    const record = error as { code: unknown; message: unknown };
    return {
      code: String(record.code),
      message: String(record.message),
    };
  }
  return {
    code: "IPC_ERROR",
    message: error instanceof Error ? error.message : String(error),
  };
}

export async function ptySpawn(request: PtySpawnRequest): Promise<PtySpawnResult> {
  const channel = new Channel<ArrayBuffer | Uint8Array | number[]>();
  channel.onmessage = (payload) => {
    const bytes = toUint8Array(payload);
    if (bytes.byteLength > 0) {
      request.onOutput(bytes);
    }
  };
  return invoke<PtySpawnResult>("pty_spawn", {
    paneId: request.paneId,
    cols: request.cols,
    rows: request.rows,
    cwd: request.cwd ?? null,
    shell: request.shell ?? null,
    startupCmd: request.startupCmd ?? null,
    onOutput: channel,
  });
}

export async function ptyWrite(paneId: string, bytes: Uint8Array): Promise<void> {
  if (bytes.byteLength === 0) {
    return;
  }
  await invoke<void>("pty_write", bytes, {
    headers: { "x-pane-id": paneId },
  });
}

export async function ptyResize(paneId: string, cols: number, rows: number): Promise<void> {
  await invoke<void>("pty_resize", { paneId, cols, rows });
}

export async function ptyKill(paneId: string): Promise<void> {
  await invoke<void>("pty_kill", { paneId });
}

export async function ptyHasForegroundJobs(
  paneIds?: readonly string[],
): Promise<ForegroundJobsResult> {
  return invoke<ForegroundJobsResult>("pty_has_foreground_jobs", {
    paneIds: paneIds ? [...paneIds] : null,
  });
}

export function onPtyExit(handler: (event: PtyExitEvent) => void): Promise<UnlistenFn> {
  return listen<PtyExitEvent>("pty:exit", (event) => {
    handler(event.payload);
  });
}

export function sysstatsSnapshot(): Promise<SysStatsSnapshot> {
  return invoke<SysStatsSnapshot>("sysstats_snapshot");
}

export function onSysStatsUpdate(
  handler: (snapshot: SysStatsSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<SysStatsSnapshot>("sysstats:update", (event) => {
    handler(event.payload);
  });
}

export function readClipboardText(): Promise<string> {
  return readText();
}

export function writeClipboardText(text: string): Promise<void> {
  return writeText(text);
}

export function openExternalUrl(url: string): Promise<void> {
  return openUrl(url);
}

export function configLoad(): Promise<AppConfigDto> {
  return invoke<AppConfigDto>("config_load");
}

export function configSave(config: AppConfigDto): Promise<void> {
  return invoke<void>("config_save", { configValue: config });
}

export function sessionLoad(): Promise<SessionStateDto> {
  return invoke<SessionStateDto>("session_load");
}

export function sessionSave(session: SessionStateDto): Promise<void> {
  return invoke<void>("session_save", { session });
}

export function resolveLocalFileSrc(filePath: string): string {
  return convertFileSrc(filePath);
}

export function portsList(): Promise<PortEntryDto[]> {
  return invoke<PortEntryDto[]>("ports_list");
}

export function portsKillPid(pid: number): Promise<void> {
  return invoke<void>("ports_kill_pid", { pid });
}

export function dockerList(): Promise<DockerContainerDto[]> {
  return invoke<DockerContainerDto[]>("docker_list");
}

export function dockerContainerAction(
  containerId: string,
  action: DockerContainerAction,
): Promise<void> {
  return invoke<void>("docker_container_action", { containerId, action });
}

export function dockerContainerLogs(containerId: string, tail?: number): Promise<string> {
  return invoke<string>("docker_container_logs", {
    containerId,
    tail: tail ?? null,
  });
}

export function filesListDir(
  workspaceRoot: string,
  dirPath: string,
  showHidden: boolean,
): Promise<FileEntryDto[]> {
  return invoke<FileEntryDto[]>("files_list_dir", {
    workspaceRoot,
    dirPath,
    showHidden,
  });
}

export function filesReadPreview(workspaceRoot: string, filePath: string): Promise<FilePreviewDto> {
  return invoke<FilePreviewDto>("files_read_preview", {
    workspaceRoot,
    filePath,
  });
}

function toUint8Array(payload: ArrayBuffer | Uint8Array | number[]): Uint8Array {
  if (payload instanceof Uint8Array) {
    return payload;
  }
  if (payload instanceof ArrayBuffer) {
    return new Uint8Array(payload);
  }
  return new Uint8Array(payload);
}
