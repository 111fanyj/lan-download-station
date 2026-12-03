import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Copy,
  FilePlus2,
  FolderOpen,
  FolderPlus,
  Pause,
  Play,
  QrCode,
  Square,
  UploadCloud,
} from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useAppStore } from "../../lib/store";
import { formatBytes, formatSpeed } from "../../lib/tauri";
import styles from "../../app/App.module.css";

interface Props {
  isDraggingOver: boolean;
}

export function DashboardView({ isDraggingOver }: Props) {
  const shares = useAppStore((s) => s.shares);
  const transfers = useAppStore((s) => s.transfers);
  const totalSpeedBps = useAppStore((s) => s.totalSpeedBps);
  const createShare = useAppStore((s) => s.createShare);
  const setShareStatus = useAppStore((s) => s.setShareStatus);
  const setQrShare = useAppStore((s) => s.setQrShare);
  const buildShareUrl = useAppStore((s) => s.buildShareUrl);

  const [pin, setPin] = useState("");
  const [expirySec, setExpirySec] = useState<string>("0");
  const [publicListed, setPublicListed] = useState(false);

  const activeShares = shares.filter((s) => s.status === "active");
  const activeTransfers = transfers.filter((t) => t.status === "active");

  const handlePickFiles = async () => {
    const selected = await open({ multiple: true, directory: false });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    await createShare({
      paths,
      pin: pin.trim() || undefined,
      expiresInSeconds: Number(expirySec) > 0 ? Number(expirySec) : undefined,
      isPublicListed: publicListed,
    });
  };

  const handlePickFolder = async () => {
    const selected = await open({ multiple: false, directory: true });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    await createShare({
      paths,
      pin: pin.trim() || undefined,
      expiresInSeconds: Number(expirySec) > 0 ? Number(expirySec) : undefined,
      isPublicListed: publicListed,
    });
  };

  return (
    <>
      <div
        className={`${styles.dropzone} ${isDraggingOver ? styles.dropzoneActive : ""}`}
      >
        <UploadCloud size={32} color="var(--accent)" />
        <div>
          <div style={{ fontWeight: 700, fontSize: 16 }}>
            拖拽文件或文件夹到此处，立即生成局域网分享
          </div>
          <p className={styles.muted} style={{ marginTop: 4 }}>
            支持大文件高速直传、Range 断点续传与手机扫码流式打包下载
          </p>
        </div>

        <div className={styles.dropActions}>
          <button className={styles.btnPrimary} onClick={handlePickFiles}>
            <FilePlus2 size={16} />
            选择文件
          </button>
          <button className={styles.btn} onClick={handlePickFolder}>
            <FolderPlus size={16} />
            选择文件夹
          </button>
        </div>

        <div
          style={{
            display: "flex",
            flexWrap: "wrap",
            gap: 10,
            justifyContent: "center",
            alignItems: "center",
            marginTop: 4,
          }}
        >
          <input
            className={styles.input}
            style={{ width: 140 }}
            type="password"
            placeholder="可选 4–8 位 PIN"
            maxLength={8}
            value={pin}
            onChange={(e) => setPin(e.target.value)}
          />
          <select
            className={styles.input}
            value={expirySec}
            onChange={(e) => setExpirySec(e.target.value)}
            aria-label="有效期"
          >
            <option value="0">永久有效</option>
            <option value="3600">1 小时</option>
            <option value="86400">24 小时</option>
            <option value="604800">7 天</option>
          </select>
          <label
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 6,
              fontSize: 12,
              color: "var(--text-muted)",
              cursor: "pointer",
            }}
          >
            <input
              type="checkbox"
              checked={publicListed}
              onChange={(e) => setPublicListed(e.target.checked)}
            />
            在首页门户公开列出
          </label>
        </div>
      </div>

      <div className={styles.statsGrid}>
        <div className={styles.statBox}>
          <div className={styles.statLabel}>活跃分享</div>
          <div className={styles.statValue}>{activeShares.length}</div>
        </div>
        <div className={styles.statBox}>
          <div className={styles.statLabel}>当前并发传输</div>
          <div className={styles.statValue}>{activeTransfers.length}</div>
        </div>
        <div className={styles.statBox}>
          <div className={styles.statLabel}>实时出站速率</div>
          <div className={styles.statValue}>{formatSpeed(totalSpeedBps)}</div>
        </div>
      </div>

      <div className={styles.card}>
        <div className={styles.cardHeader}>
          <h2 className={styles.cardTitle}>最近分享</h2>
          <span className={styles.muted}>共 {shares.length} 个</span>
        </div>
        {shares.length === 0 ? (
          <p className={styles.muted}>暂无分享，拖拽或点击上方按钮即可开始。</p>
        ) : (
          <div className={styles.shareList}>
            {shares.slice(0, 5).map((sh) => (
              <div key={sh.id} className={styles.shareRow}>
                <div className={styles.shareMeta}>
                  <div className={styles.shareName}>
                    <span>{sh.displayName}</span>
                    {sh.status === "active" && (
                      <span className={`${styles.tag} ${styles.tagOk}`}>
                        分享中
                      </span>
                    )}
                    {sh.status === "paused" && (
                      <span className={`${styles.tag} ${styles.tagWarn}`}>
                        已暂停
                      </span>
                    )}
                    {sh.status === "stopped" && (
                      <span className={`${styles.tag} ${styles.tagMuted}`}>
                        已停止
                      </span>
                    )}
                    {sh.hasPin && (
                      <span className={`${styles.tag} ${styles.tagMuted}`}>
                        PIN
                      </span>
                    )}
                  </div>
                  <div className={styles.muted}>
                    {sh.totalFiles !== null ? `${sh.totalFiles} 个文件` : "统计文件数中..."} ·{" "}
                    {formatBytes(sh.totalBytes)} · 已下载 {sh.downloadCount} 次
                  </div>
                </div>

                <div className={styles.shareActions}>
                  {sh.roots[0] && (
                    <button
                      className={styles.iconBtn}
                      title="在文件管理器中显示"
                      onClick={() =>
                        revealItemInDir(sh.roots[0].sourcePath).catch(
                          () => undefined
                        )
                      }
                    >
                      <FolderOpen size={15} />
                    </button>
                  )}
                  <button
                    className={styles.iconBtn}
                    title="复制链接"
                    onClick={() =>
                      navigator.clipboard.writeText(buildShareUrl(sh.token))
                    }
                  >
                    <Copy size={15} />
                  </button>
                  <button
                    className={styles.iconBtn}
                    title="查看二维码"
                    onClick={() => setQrShare(sh)}
                  >
                    <QrCode size={15} />
                  </button>
                  {sh.status === "active" ? (
                    <button
                      className={styles.iconBtn}
                      title="暂停"
                      onClick={() => setShareStatus(sh.id, "paused")}
                    >
                      <Pause size={15} />
                    </button>
                  ) : (
                    <button
                      className={styles.iconBtn}
                      title="恢复"
                      onClick={() => setShareStatus(sh.id, "active")}
                    >
                      <Play size={15} />
                    </button>
                  )}
                  {sh.status !== "stopped" && (
                    <button
                      className={styles.iconBtn}
                      title="停止分享"
                      onClick={() => setShareStatus(sh.id, "stopped")}
                    >
                      <Square size={15} />
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </>
  );
}
