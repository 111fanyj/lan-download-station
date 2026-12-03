import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { useAppStore } from "../../lib/store";
import styles from "../../app/App.module.css";

export function SettingsView() {
  const settings = useAppStore((s) => s.settings);
  const updateSettings = useAppStore((s) => s.updateSettings);
  const regenerateMessageCode = useAppStore((s) => s.regenerateMessageCode);
  const addresses = useAppStore((s) => s.addresses);
  const refreshAddresses = useAppStore((s) => s.refreshAddresses);
  const [codeDraft, setCodeDraft] = useState(settings.messageCode);

  useEffect(() => {
    setCodeDraft(settings.messageCode);
  }, [settings.messageCode]);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
      <div className={styles.card}>
        <div className={styles.cardHeader}>
          <h2 className={styles.cardTitle}>服务与传输参数</h2>
        </div>

        <div className={styles.formGrid}>
          <label className={styles.field}>
            <span className={styles.fieldLabel}>首选监听端口（冲突自动递增）</span>
            <input
              className={styles.input}
              type="number"
              min={1024}
              max={65535}
              value={settings.preferredPort}
              onChange={(e) =>
                updateSettings({
                  ...settings,
                  preferredPort: Number(e.target.value) || 41000,
                })
              }
            />
          </label>

          <label className={styles.field}>
            <span className={styles.fieldLabel}>单流读取缓冲 (KB)</span>
            <select
              className={styles.input}
              value={settings.readBufferKb}
              onChange={(e) =>
                updateSettings({
                  ...settings,
                  readBufferKb: Number(e.target.value),
                })
              }
            >
              <option value={512}>512 KB（低内存占用）</option>
              <option value={1024}>1 MB（推荐平衡）</option>
              <option value={2048}>2 MB（高速大文件）</option>
            </select>
          </label>

          <label className={styles.field}>
            <span className={styles.fieldLabel}>界面主题</span>
            <select
              className={styles.input}
              value={settings.theme}
              onChange={(e) =>
                updateSettings({
                  ...settings,
                  theme: e.target.value as "system" | "light" | "dark",
                })
              }
            >
              <option value="system">跟随系统</option>
              <option value="light">浅色模式</option>
              <option value="dark">深色模式</option>
            </select>
          </label>

          <div className={styles.field}>
            <span className={styles.fieldLabel}>消息流统一访问码（4 位小写字母/数字）</span>
            <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
              <input
                className={styles.input}
                style={{
                  width: 92,
                  textAlign: "center",
                  letterSpacing: 2,
                  fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
                  fontWeight: 600,
                }}
                maxLength={4}
                value={codeDraft}
                onChange={(e) =>
                  setCodeDraft(
                    e.target.value.toLowerCase().replace(/[^a-z0-9]/g, "").slice(0, 4)
                  )
                }
              />
              {codeDraft !== settings.messageCode && (
                <button
                  className={styles.btnPrimary}
                  disabled={codeDraft.length !== 4}
                  onClick={() =>
                    void updateSettings({ ...settings, messageCode: codeDraft })
                  }
                >
                  保存
                </button>
              )}
              <button
                className={styles.btn}
                onClick={() => void regenerateMessageCode()}
              >
                <RefreshCw size={14} />
                自动生成
              </button>
            </div>
          </div>
        </div>

        <div
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 10,
            marginTop: 16,
          }}
        >
          <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13 }}>
            <input
              type="checkbox"
              checked={settings.hideSystemFiles}
              onChange={(e) =>
                updateSettings({ ...settings, hideSystemFiles: e.target.checked })
              }
            />
            隐藏系统元数据文件（.DS_Store、Thumbs.db 等）
          </label>
          <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 13 }}>
            <input
              type="checkbox"
              checked={settings.keepAwakeOnTransfer}
              onChange={(e) =>
                updateSettings({
                  ...settings,
                  keepAwakeOnTransfer: e.target.checked,
                })
              }
            />
            传输期间保持唤醒（防止大文件传输中途休眠断链）
          </label>
        </div>
      </div>

      <div className={styles.card}>
        <div className={styles.cardHeader}>
          <div>
            <h2 className={styles.cardTitle}>局域网网卡与导出地址</h2>
            <p className={styles.muted}>选择生成二维码和复制链接时优先使用的网卡 IP</p>
          </div>
          <button className={styles.btn} onClick={refreshAddresses}>
            <RefreshCw size={14} />
            刷新网卡
          </button>
        </div>

        <div className={styles.shareList}>
          {addresses.map((addr) => {
            const active =
              settings.selectedIp === addr.ip ||
              (!settings.selectedIp && addr.isRecommended);
            return (
              <div key={`${addr.name}-${addr.ip}`} className={styles.shareRow}>
                <div className={styles.shareMeta}>
                  <div className={styles.shareName}>
                    <span>{addr.ip}</span>
                    <span className={`${styles.tag} ${styles.tagMuted}`}>
                      {addr.name} · {addr.kind}
                    </span>
                    {addr.isRecommended && (
                      <span className={`${styles.tag} ${styles.tagOk}`}>推荐</span>
                    )}
                  </div>
                </div>
                <button
                  className={active ? styles.btnPrimary : styles.btn}
                  onClick={() =>
                    updateSettings({ ...settings, selectedIp: addr.ip })
                  }
                >
                  {active ? "当前使用" : "设为首选"}
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
