import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  AgentCliPresetDto,
  AppConfigDto,
  DockerContainerAction,
  DockerContainerDto,
  FileEntryDto,
  FilePreviewDto,
  ForegroundJobsResult,
  GitOverviewDto,
  GitSyncAction,
  IpcError,
  PortEntryDto,
  PtyExitEvent,
  PtySpawnRequest,
  PtySpawnResult,
  SessionStateDto,
  SysStatsSnapshot,
} from "./ipc-types";

export type * from "./ipc-types";

export function normalizeIpcError(error: unknown): IpcError {
  if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
    const record = error as { code: unknown; message: unknown };
    return { code: String(record.code), message: String(record.message) };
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
  await invoke<void>("pty_write", bytes, { headers: { "x-pane-id": paneId } });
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

export async function ptyGetCwd(paneId: string): Promise<string | null> {
  return invoke<string | null>("pty_get_cwd", { paneId });
}

export function onPtyExit(handler: (event: PtyExitEvent) => void): Promise<UnlistenFn> {
  return listen<PtyExitEvent>("pty:exit", (event) => handler(event.payload));
}

export function sysstatsSnapshot(): Promise<SysStatsSnapshot> {
  return invoke<SysStatsSnapshot>("sysstats_snapshot");
}

export function onSysStatsUpdate(
  handler: (snapshot: SysStatsSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<SysStatsSnapshot>("sysstats:update", (event) => handler(event.payload));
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
  return invoke<string>("docker_container_logs", { containerId, tail: tail ?? null });
}

export function filesListDir(
  workspaceRoot: string,
  dirPath: string,
  showHidden: boolean,
): Promise<FileEntryDto[]> {
  return invoke<FileEntryDto[]>("files_list_dir", { workspaceRoot, dirPath, showHidden });
}

export function filesReadPreview(workspaceRoot: string, filePath: string): Promise<FilePreviewDto> {
  return invoke<FilePreviewDto>("files_read_preview", { workspaceRoot, filePath });
}

export function agentsListAvailable(): Promise<AgentCliPresetDto[]> {
  return invoke<AgentCliPresetDto[]>("agents_list_available");
}

export function gitOverview(workspaceRoot: string): Promise<GitOverviewDto> {
  return invoke<GitOverviewDto>("git_overview", { workspaceRoot });
}

export function gitFileDiff(
  workspaceRoot: string,
  filePath: string,
  isStaged: boolean,
  isUntracked: boolean,
): Promise<string> {
  return invoke<string>("git_file_diff", { workspaceRoot, filePath, isStaged, isUntracked });
}

export function gitCommitDiff(workspaceRoot: string, commitHash: string): Promise<string> {
  return invoke<string>("git_commit_diff", { workspaceRoot, commitHash });
}

export function gitStageToggle(
  workspaceRoot: string,
  filePath: string,
  shouldStage: boolean,
): Promise<void> {
  return invoke<void>("git_stage_toggle", { workspaceRoot, filePath, shouldStage });
}

export function gitCommit(workspaceRoot: string, message: string): Promise<string> {
  return invoke<string>("git_commit", { workspaceRoot, message });
}

export function gitCheckoutBranch(workspaceRoot: string, branch: string): Promise<void> {
  return invoke<void>("git_checkout_branch", { workspaceRoot, branch });
}

export function gitSync(workspaceRoot: string, action: GitSyncAction): Promise<string> {
  return invoke<string>("git_sync", { workspaceRoot, action });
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
