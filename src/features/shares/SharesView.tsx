import { Copy, FolderOpen, Pause, Play, QrCode, Square, Trash2 } from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useAppStore } from "../../lib/store";
import { formatBytes } from "../../lib/tauri";
import styles from "../../app/App.module.css";

export function SharesView() {
  const shares = useAppStore((s) => s.shares);
  const setShareStatus = useAppStore((s) => s.setShareStatus);
  const deleteShare = useAppStore((s) => s.deleteShare);
  const setQrShare = useAppStore((s) => s.setQrShare);
  const buildShareUrl = useAppStore((s) => s.buildShareUrl);

  return (
    <div className={styles.card}>
      <div className={styles.cardHeader}>
        <h2 className={styles.cardTitle}>全部分享</h2>
        <span className={styles.muted}>共 {shares.length} 项</span>
      </div>

      {shares.length === 0 ? (
        <p className={styles.muted}>还没有创建任何分享。</p>
      ) : (
        <div className={styles.shareList}>
          {shares.map((sh) => (
            <div key={sh.id} className={styles.shareRow}>
              <div className={styles.shareMeta}>
                <div className={styles.shareName}>
                  <span>{sh.displayName}</span>
                  {sh.status === "active" && (
                    <span className={`${styles.tag} ${styles.tagOk}`}>分享中</span>
                  )}
                  {sh.status === "paused" && (
                    <span className={`${styles.tag} ${styles.tagWarn}`}>已暂停</span>
                  )}
                  {sh.status === "stopped" && (
                    <span className={`${styles.tag} ${styles.tagMuted}`}>已停止</span>
                  )}
                  {sh.hasPin && (
                    <span className={`${styles.tag} ${styles.tagMuted}`}>PIN</span>
                  )}
                  {sh.isPublicListed && (
                    <span className={`${styles.tag} ${styles.tagMuted}`}>公开</span>
                  )}
                </div>
                <div className={styles.muted}>
                  {sh.totalFiles !== null ? `${sh.totalFiles} 个文件` : "统计中..."} ·{" "}
                  {formatBytes(sh.totalBytes)} · 累计出站 {formatBytes(sh.downloadedBytes)}
                </div>
              </div>

              <div className={styles.shareActions}>
                {sh.roots[0] && (
                  <button
                    className={styles.iconBtn}
                    title="打开所在目录"
                    onClick={() =>
                      revealItemInDir(sh.roots[0].sourcePath).catch(() => undefined)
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
                    title="停止"
                    onClick={() => setShareStatus(sh.id, "stopped")}
                  >
                    <Square size={15} />
                  </button>
                )}
                <button
                  className={styles.iconBtn}
                  title="删除记录"
                  onClick={() => deleteShare(sh.id)}
                >
                  <Trash2 size={15} color="var(--danger)" />
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
