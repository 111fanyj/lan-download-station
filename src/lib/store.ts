import { create } from "zustand";
import {
  api,
  AppSettings,
  CreateShareInput,
  DiagnosticItem,
  MessageItem,
  NetworkAddressInfo,
  PastedFileInput,
  ServerStatusDto,
  ShareStatus,
  ShareSummaryDto,
  TransferSessionDto,
} from "./tauri";

export type NavTab = "dashboard" | "shares" | "transfers" | "messages" | "settings";

interface AppStore {
  tab: NavTab;
  setTab: (tab: NavTab) => void;
  server: ServerStatusDto;
  addresses: NetworkAddressInfo[];
  shares: ShareSummaryDto[];
  transfers: TransferSessionDto[];
  messages: MessageItem[];
  totalSpeedBps: number;
  settings: AppSettings;
  diagnostics: DiagnosticItem[];
  qrShare: ShareSummaryDto | null;
  setQrShare: (share: ShareSummaryDto | null) => void;
  showDiagnostics: boolean;
  setShowDiagnostics: (open: boolean) => void;
  errorMsg: string | null;
  clearError: () => void;

  bootstrap: () => Promise<void>;
  applyTelemetry: (
    totalSpeedBps: number,
    transfers: TransferSessionDto[],
    shares: ShareSummaryDto[]
  ) => void;
  applyMessages: (messages: MessageItem[]) => void;
  createShare: (input: CreateShareInput) => Promise<ShareSummaryDto | null>;
  setShareStatus: (id: string, status: ShareStatus) => Promise<void>;
  deleteShare: (id: string) => Promise<void>;
  clearFinishedTransfers: () => Promise<void>;
  toggleServer: () => Promise<void>;
  refreshAddresses: () => Promise<void>;
  runDiagnostics: () => Promise<void>;
  updateSettings: (next: AppSettings) => Promise<void>;
  regenerateMessageCode: () => Promise<void>;
  pushMessage: (content: string) => Promise<boolean>;
  pushMessageFiles: (paths: string[], content?: string) => Promise<boolean>;
  pushMessageBlobs: (files: PastedFileInput[], content?: string) => Promise<boolean>;
  deleteMessage: (id: string) => Promise<void>;
  clearMessages: () => Promise<void>;
  openMessageFile: (msgId: string, fileId: string) => Promise<boolean>;
  revealMessageFile: (msgId: string, fileId: string) => Promise<boolean>;
  saveMessageFile: (msgId: string, fileId: string, destPath: string) => Promise<boolean>;
  getActiveIp: () => string;
  buildShareUrl: (token: string) => string;
  buildMessagesUrl: () => string;
}

const DEFAULT_SETTINGS: AppSettings = {
  preferredPort: 41000,
  readBufferKb: 1024,
  hideSystemFiles: true,
  keepAwakeOnTransfer: true,
  selectedIp: null,
  theme: "system",
  messageCode: "",
};

export const useAppStore = create<AppStore>((set, get) => ({
  tab: "dashboard",
  setTab: (tab) => set({ tab }),
  server: { running: false, port: null, lastError: null },
  addresses: [],
  shares: [],
  transfers: [],
  messages: [],
  totalSpeedBps: 0,
  settings: DEFAULT_SETTINGS,
  diagnostics: [],
  qrShare: null,
  setQrShare: (qrShare) => set({ qrShare }),
  showDiagnostics: false,
  setShowDiagnostics: (showDiagnostics) => set({ showDiagnostics }),
  errorMsg: null,
  clearError: () => set({ errorMsg: null }),

  bootstrap: async () => {
    try {
      const [server, addresses, shares, transfers, messages, settings] =
        await Promise.all([
          api.getServerStatus(),
          api.getNetworkAddresses(),
          api.listShares(),
          api.listTransfers(),
          api.listMessages(),
          api.getSettings(),
        ]);
      set({ server, addresses, shares, transfers, messages, settings });
    } catch (e) {
      set({ errorMsg: String(e) });
    }
  },

  applyTelemetry: (totalSpeedBps, transfers, shares) => {
    set({ totalSpeedBps, transfers, shares });
  },

  applyMessages: (messages) => {
    set({ messages });
  },

  createShare: async (input) => {
    try {
      const created = await api.createShare(input);
      const [shares, server] = await Promise.all([
        api.listShares(),
        api.getServerStatus(),
      ]);
      set({ shares, server, qrShare: created, errorMsg: null });
      return created;
    } catch (e) {
      set({ errorMsg: String(e) });
      return null;
    }
  },

  setShareStatus: async (id, status) => {
    try {
      await api.setShareStatus(id, status);
      const shares = await api.listShares();
      set({ shares });
    } catch (e) {
      set({ errorMsg: String(e) });
    }
  },

  deleteShare: async (id) => {
    try {
      await api.deleteShare(id);
      const shares = await api.listShares();
      set({ shares });
    } catch (e) {
      set({ errorMsg: String(e) });
    }
  },

  clearFinishedTransfers: async () => {
    await api.clearFinishedTransfers();
    const transfers = await api.listTransfers();
    set({ transfers });
  },

  toggleServer: async () => {
    try {
      const server = get().server.running
        ? await api.stopServer()
        : await api.startServer();
      set({ server });
    } catch (e) {
      set({ errorMsg: String(e) });
    }
  },

  refreshAddresses: async () => {
    const addresses = await api.getNetworkAddresses();
    set({ addresses });
  },

  runDiagnostics: async () => {
    const diagnostics = await api.runDiagnostics();
    set({ diagnostics, showDiagnostics: true });
  },

  updateSettings: async (next) => {
    try {
      const saved = await api.updateSettings(next);
      set({ settings: saved, errorMsg: null });
    } catch (e) {
      set({ errorMsg: String(e) });
    }
  },

  regenerateMessageCode: async () => {
    try {
      const saved = await api.regenerateMessageCode();
      set({ settings: saved, errorMsg: null });
    } catch (e) {
      set({ errorMsg: String(e) });
    }
  },

  pushMessage: async (content) => {
    try {
      await api.pushMessage(content);
      const [messages, server] = await Promise.all([
        api.listMessages(),
        api.getServerStatus(),
      ]);
      set({ messages, server, errorMsg: null });
      return true;
    } catch (e) {
      set({ errorMsg: String(e) });
      return false;
    }
  },

  pushMessageFiles: async (paths, content) => {
    try {
      await api.pushMessageFiles(paths, content);
      const [messages, server] = await Promise.all([
        api.listMessages(),
        api.getServerStatus(),
      ]);
      set({ messages, server, errorMsg: null });
      return true;
    } catch (e) {
      set({ errorMsg: String(e) });
      return false;
    }
  },

  pushMessageBlobs: async (files, content) => {
    try {
      await api.pushMessageBlobs(files, content);
      const [messages, server] = await Promise.all([
        api.listMessages(),
        api.getServerStatus(),
      ]);
      set({ messages, server, errorMsg: null });
      return true;
    } catch (e) {
      set({ errorMsg: String(e) });
      return false;
    }
  },

  deleteMessage: async (id) => {
    try {
      await api.deleteMessage(id);
      const messages = await api.listMessages();
      set({ messages });
    } catch (e) {
      set({ errorMsg: String(e) });
    }
  },

  clearMessages: async () => {
    try {
      await api.clearMessages();
      set({ messages: [] });
    } catch (e) {
      set({ errorMsg: String(e) });
    }
  },

  openMessageFile: async (msgId, fileId) => {
    try {
      await api.openMessageFile(msgId, fileId);
      set({ errorMsg: null });
      return true;
    } catch (e) {
      set({ errorMsg: String(e) });
      return false;
    }
  },

  revealMessageFile: async (msgId, fileId) => {
    try {
      await api.revealMessageFile(msgId, fileId);
      set({ errorMsg: null });
      return true;
    } catch (e) {
      set({ errorMsg: String(e) });
      return false;
    }
  },

  saveMessageFile: async (msgId, fileId, destPath) => {
    try {
      await api.saveMessageFile(msgId, fileId, destPath);
      set({ errorMsg: null });
      return true;
    } catch (e) {
      set({ errorMsg: String(e) });
      return false;
    }
  },

  getActiveIp: () => {
    const { settings, addresses } = get();
    if (
      settings.selectedIp &&
      addresses.some((a) => a.ip === settings.selectedIp)
    ) {
      return settings.selectedIp;
    }
    const rec = addresses.find((a) => a.isRecommended) ?? addresses.find((a) => a.isIpv4);
    return rec?.ip ?? "127.0.0.1";
  },

  buildShareUrl: (token) => {
    const ip = get().getActiveIp();
    const port = get().server.port ?? get().settings.preferredPort;
    const host = ip.includes(":") ? `[${ip}]` : ip;
    return `http://${host}:${port}/${token}`;
  },

  buildMessagesUrl: () => {
    const ip = get().getActiveIp();
    const port = get().server.port ?? get().settings.preferredPort;
    const host = ip.includes(":") ? `[${ip}]` : ip;
    return `http://${host}:${port}/messages`;
  },
}));
