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
  readonly theme?: string;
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
  readonly theme?: string | null;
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

export interface AgentCliPresetDto {
  readonly id: string;
  readonly name: string;
  readonly command: string;
  readonly icon: string;
  readonly watermark: string;
  readonly isInstalled: boolean;
  readonly resolvedPath: string | null;
}

export interface GitFileChangeDto {
  readonly path: string;
  readonly code: string;
  readonly isStaged: boolean;
  readonly isUntracked: boolean;
}

export interface GitBranchItemDto {
  readonly name: string;
  readonly isCurrent: boolean;
  readonly shortHash: string;
  readonly subject: string;
}

export interface GitCommitItemDto {
  readonly hash: string;
  readonly shortHash: string;
  readonly author: string;
  readonly relativeDate: string;
  readonly refs: string;
  readonly subject: string;
}

export interface GitOverviewDto {
  readonly isRepo: boolean;
  readonly branch: string;
  readonly upstream: string | null;
  readonly ahead: number;
  readonly behind: number;
  readonly staged: readonly GitFileChangeDto[];
  readonly unstaged: readonly GitFileChangeDto[];
  readonly branches: readonly GitBranchItemDto[];
  readonly commits: readonly GitCommitItemDto[];
}

export type GitSyncAction = "fetch" | "pull" | "push";
