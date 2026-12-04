import { invoke } from "@tauri-apps/api/core";

export type InterfaceKind = "ethernet" | "wifi" | "vpn" | "virtual" | "other";

export interface NetworkAddressInfo {
  name: string;
  ip: string;
  isIpv4: boolean;
  kind: InterfaceKind;
  isRecommended: boolean;
}

export interface ServerStatusDto {
  running: boolean;
  port: number | null;
  lastError: string | null;
}

export interface ShareRoot {
  sourcePath: string;
  virtualName: string;
  isDir: boolean;
}

export type ShareStatus = "active" | "paused" | "stopped";

export interface ShareSummaryDto {
  id: string;
  token: string;
  displayName: string;
  roots: ShareRoot[];
  isPublicListed: boolean;
  hasPin: boolean;
  createdAt: number;
  expiresAt: number | null;
  maxDownloads: number | null;
  downloadCount: number;
  downloadedBytes: number;
  status: ShareStatus;
  totalFiles: number | null;
  totalBytes: number | null;
  activeTransfers: number;
}

export type TransferStatus = "active" | "completed" | "cancelled" | "failed";

export interface TransferSessionDto {
  id: string;
  shareId: string;
  remoteAddr: string;
  fileName: string;
  bytesTotal: number;
  bytesSent: number;
  speedBps: number;
  startedAt: number;
  status: TransferStatus;
}

export interface AppSettings {
  preferredPort: number;
  readBufferKb: number;
  hideSystemFiles: boolean;
  keepAwakeOnTransfer: boolean;
  selectedIp: string | null;
  theme: "system" | "light" | "dark";
  messageCode: string;
}

export interface DiagnosticItem {
  id: string;
  title: string;
  status: "ok" | "warn" | "error";
  detail: string;
}

export interface CreateShareInput {
  paths: string[];
  displayName?: string;
  isPublicListed?: boolean;
  pin?: string;
  expiresInSeconds?: number;
  maxDownloads?: number;
}

export interface MessageFileDto {
  id: string;
  name: string;
  size: number;
  previewable: boolean;
}

export interface MessageItem {
  id: string;
  content: string;
  createdAt: number;
  sender: string;
  attachments: MessageFileDto[];
}

export interface PastedFileInput {
  name: string;
  mime?: string;
  dataBase64: string;
}

export const api = {
  createShare: (input: CreateShareInput) =>
    invoke<ShareSummaryDto>("create_share", { input }),
  listShares: () => invoke<ShareSummaryDto[]>("list_shares"),
  setShareStatus: (id: string, status: ShareStatus) =>
    invoke<ShareSummaryDto>("set_share_status", { id, status }),
  deleteShare: (id: string) => invoke<void>("delete_share", { id }),
  listTransfers: () => invoke<TransferSessionDto[]>("list_transfers"),
  clearFinishedTransfers: () => invoke<void>("clear_finished_transfers"),
  getNetworkAddresses: () =>
    invoke<NetworkAddressInfo[]>("get_network_addresses"),
  runDiagnostics: () => invoke<DiagnosticItem[]>("run_diagnostics"),
  getSettings: () => invoke<AppSettings>("get_settings"),
  updateSettings: (settings: AppSettings) =>
    invoke<AppSettings>("update_settings", { settings }),
  regenerateMessageCode: () =>
    invoke<AppSettings>("regenerate_message_code"),
  getServerStatus: () => invoke<ServerStatusDto>("get_server_status"),
  startServer: () => invoke<ServerStatusDto>("start_server"),
  stopServer: () => invoke<ServerStatusDto>("stop_server"),
  listMessages: () => invoke<MessageItem[]>("list_messages"),
  pushMessage: (content: string) =>
    invoke<MessageItem>("push_message", { content }),
  pushMessageFiles: (paths: string[], content?: string) =>
    invoke<MessageItem>("push_message_files", { content, paths }),
  pushMessageBlobs: (files: PastedFileInput[], content?: string) =>
    invoke<MessageItem>("push_message_blobs", { content, files }),
  deleteMessage: (id: string) => invoke<void>("delete_message", { id }),
  clearMessages: () => invoke<void>("clear_messages"),
  openMessageFile: (msgId: string, fileId: string) =>
    invoke<void>("open_message_file", { msgId, fileId }),
  revealMessageFile: (msgId: string, fileId: string) =>
    invoke<void>("reveal_message_file", { msgId, fileId }),
  saveMessageFile: (msgId: string, fileId: string, destPath: string) =>
    invoke<void>("save_message_file", { msgId, fileId, destPath }),
};

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined) return "计算中...";
  if (bytes === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return idx === 0 ? `${bytes} B` : `${val.toFixed(1)} ${units[idx]}`;
}

export function formatSpeed(bps: number): string {
  return `${formatBytes(bps)}/s`;
}
