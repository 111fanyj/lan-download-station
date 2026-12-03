import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Activity,
  FolderKanban,
  Home,
  MessageSquareText,
  Power,
  Settings,
  Stethoscope,
} from "lucide-react";
import { useAppStore } from "../lib/store";
import {
  formatSpeed,
  MessageItem,
  ShareSummaryDto,
  TransferSessionDto,
} from "../lib/tauri";
import { DashboardView } from "../features/dashboard/DashboardView";
import { SharesView } from "../features/shares/SharesView";
import { TransfersView } from "../features/transfers/TransfersView";
import { MessagesView } from "../features/messages/MessagesView";
import { SettingsView } from "../features/settings/SettingsView";
import { QrModal } from "../components/QrModal";
import { DiagnosticsModal } from "../components/DiagnosticsModal";
import styles from "./App.module.css";

interface TelemetryEvent {
  totalSpeedBps: number;
  transfers: TransferSessionDto[];
  shares: ShareSummaryDto[];
}

export function App() {
  const tab = useAppStore((s) => s.tab);
  const setTab = useAppStore((s) => s.setTab);
  const server = useAppStore((s) => s.server);
  const shares = useAppStore((s) => s.shares);
  const transfers = useAppStore((s) => s.transfers);
  const messages = useAppStore((s) => s.messages);
  const totalSpeedBps = useAppStore((s) => s.totalSpeedBps);
  const settings = useAppStore((s) => s.settings);
  const qrShare = useAppStore((s) => s.qrShare);
  const setQrShare = useAppStore((s) => s.setQrShare);
  const errorMsg = useAppStore((s) => s.errorMsg);
  const clearError = useAppStore((s) => s.clearError);
  const bootstrap = useAppStore((s) => s.bootstrap);
  const applyTelemetry = useAppStore((s) => s.applyTelemetry);
  const applyMessages = useAppStore((s) => s.applyMessages);
  const createShare = useAppStore((s) => s.createShare);
  const pushMessageFiles = useAppStore((s) => s.pushMessageFiles);
  const toggleServer = useAppStore((s) => s.toggleServer);
  const runDiagnostics = useAppStore((s) => s.runDiagnostics);
  const getActiveIp = useAppStore((s) => s.getActiveIp);

  const [isDraggingOver, setIsDraggingOver] = useState(false);

  useEffect(() => {
    bootstrap();

    const unlistenTelemetry = listen<TelemetryEvent>("telemetry-tick", (ev) => {
      applyTelemetry(
        ev.payload.totalSpeedBps,
        ev.payload.transfers,
        ev.payload.shares
      );
    });

    const unlistenMessages = listen<MessageItem[]>(
      "messages-updated",
      (ev) => {
        applyMessages(ev.payload);
      }
    );

    const unlistenDrop = getCurrentWebview().onDragDropEvent((ev) => {
      if (ev.payload.type === "enter" || ev.payload.type === "over") {
        setIsDraggingOver(true);
      } else if (ev.payload.type === "leave") {
        setIsDraggingOver(false);
      } else if (ev.payload.type === "drop") {
        setIsDraggingOver(false);
        if (ev.payload.paths.length > 0) {
          if (useAppStore.getState().tab === "messages") {
            void pushMessageFiles(ev.payload.paths);
          } else {
            void createShare({ paths: ev.payload.paths });
          }
        }
      }
    });

    return () => {
      unlistenTelemetry.then((fn) => fn());
      unlistenMessages.then((fn) => fn());
      unlistenDrop.then((fn) => fn());
    };
  }, [bootstrap, applyTelemetry, applyMessages, createShare, pushMessageFiles]);

  useEffect(() => {
    const root = document.documentElement;
    if (settings.theme === "system") {
      root.removeAttribute("data-theme");
    } else {
      root.setAttribute("data-theme", settings.theme);
    }
  }, [settings.theme]);

  const activeShareCount = shares.filter((s) => s.status === "active").length;
  const activeTransferCount = transfers.filter((t) => t.status === "active").length;

  return (
    <div className={styles.shell}>
      <aside className={styles.sidebar}>
        <div>
          <div className={styles.brand}>
            <div className={styles.brandMark}>LD</div>
            <div className={styles.brandText}>
              <div className={styles.brandName}>LAN Station</div>
              <div className={styles.brandSub}>局域网高速分发</div>
            </div>
          </div>

          <nav className={styles.navList} aria-label="主导航">
            <button
              className={`${styles.navBtn} ${tab === "dashboard" ? styles.navBtnActive : ""}`}
              onClick={() => setTab("dashboard")}
            >
              <Home size={18} />
              <span className={styles.navLabel}>控制台</span>
            </button>
            <button
              className={`${styles.navBtn} ${tab === "shares" ? styles.navBtnActive : ""}`}
              onClick={() => setTab("shares")}
            >
              <FolderKanban size={18} />
              <span className={styles.navLabel}>分享管理</span>
              {activeShareCount > 0 && (
                <span className={styles.navBadge}>{activeShareCount}</span>
              )}
            </button>
            <button
              className={`${styles.navBtn} ${tab === "transfers" ? styles.navBtnActive : ""}`}
              onClick={() => setTab("transfers")}
            >
              <Activity size={18} />
              <span className={styles.navLabel}>传输状态</span>
              {activeTransferCount > 0 && (
                <span className={styles.navBadge}>{activeTransferCount}</span>
              )}
            </button>
            <button
              className={`${styles.navBtn} ${tab === "messages" ? styles.navBtnActive : ""}`}
              onClick={() => setTab("messages")}
            >
              <MessageSquareText size={18} />
              <span className={styles.navLabel}>消息流</span>
              {messages.length > 0 && (
                <span className={styles.navBadge}>{messages.length}</span>
              )}
            </button>
            <button
              className={`${styles.navBtn} ${tab === "settings" ? styles.navBtnActive : ""}`}
              onClick={() => setTab("settings")}
            >
              <Settings size={18} />
              <span className={styles.navLabel}>设置</span>
            </button>
          </nav>
        </div>

        <div className={styles.sidebarFooter}>
          <button className={styles.btn} onClick={runDiagnostics}>
            <Stethoscope size={15} />
            <span className={styles.navLabel}>网络诊断</span>
          </button>
        </div>
      </aside>

      <div className={styles.main}>
        <header className={styles.topbar}>
          <div className={styles.statusCluster}>
            <span className={styles.pill}>
              <span className={server.running ? styles.dotOk : styles.dotOff} />
              {server.running
                ? `监听中 ${getActiveIp()}:${server.port}`
                : "服务已停止"}
            </span>
            <span className={styles.muted}>
              实时速率：{formatSpeed(totalSpeedBps)}
            </span>
          </div>

          <button className={styles.btn} onClick={toggleServer}>
            <Power size={15} />
            {server.running ? "停止服务" : "启动服务"}
          </button>
        </header>

        <main className={styles.content}>
          {errorMsg && (
            <div
              className={styles.card}
              style={{
                borderColor: "var(--danger)",
                background: "var(--danger-soft)",
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
              }}
            >
              <span style={{ fontSize: 13 }}>{errorMsg}</span>
              <button className={styles.btn} onClick={clearError}>
                关闭
              </button>
            </div>
          )}

          {tab === "dashboard" && (
            <DashboardView isDraggingOver={isDraggingOver} />
          )}
          {tab === "shares" && <SharesView />}
          {tab === "transfers" && <TransfersView />}
          {tab === "messages" && <MessagesView />}
          {tab === "settings" && <SettingsView />}
        </main>
      </div>

      <QrModal share={qrShare} onClose={() => setQrShare(null)} />
      <DiagnosticsModal />
    </div>
  );
}
