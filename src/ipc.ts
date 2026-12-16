import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { readText, writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";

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

function toUint8Array(payload: ArrayBuffer | Uint8Array | number[]): Uint8Array {
  if (payload instanceof Uint8Array) {
    return payload;
  }
  if (payload instanceof ArrayBuffer) {
    return new Uint8Array(payload);
  }
  return new Uint8Array(payload);
}
