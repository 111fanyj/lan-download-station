import { Trash2 } from "lucide-react";
import { useAppStore } from "../../lib/store";
import { formatBytes, formatSpeed } from "../../lib/tauri";
import styles from "../../app/App.module.css";

export function TransfersView() {
  const transfers = useAppStore((s) => s.transfers);
  const clearFinishedTransfers = useAppStore((s) => s.clearFinishedTransfers);

  return (
    <div className={styles.card}>
      <div className={styles.cardHeader}>
        <div>
          <h2 className={styles.cardTitle}>实时传输记录</h2>
          <p className={styles.muted}>展示最近 100 条局域网下载会话与瞬时速率</p>
        </div>
        <button className={styles.btn} onClick={clearFinishedTransfers}>
          <Trash2 size={14} />
          清理已完成
        </button>
      </div>

      {transfers.length === 0 ? (
        <p className={styles.muted}>当前没有传输记录。</p>
      ) : (
        <div className={styles.shareList}>
          {transfers.map((t) => {
            const pct =
              t.bytesTotal > 0
                ? Math.min(100, Math.round((t.bytesSent / t.bytesTotal) * 100))
                : 0;
            return (
              <div key={t.id} className={styles.shareRow}>
                <div className={styles.shareMeta}>
                  <div className={styles.shareName}>
                    <span>{t.fileName}</span>
                    {t.status === "active" && (
                      <span className={`${styles.tag} ${styles.tagOk}`}>
                        {formatSpeed(t.speedBps)}
                      </span>
                    )}
                    {t.status === "completed" && (
                      <span className={`${styles.tag} ${styles.tagMuted}`}>
                        已完成
                      </span>
                    )}
                    {t.status === "cancelled" && (
                      <span className={`${styles.tag} ${styles.tagWarn}`}>
                        已中断
                      </span>
                    )}
                    {t.status === "failed" && (
                      <span className={`${styles.tag} ${styles.tagWarn}`}>
                        失败
                      </span>
                    )}
                  </div>
                  <div className={styles.muted}>
                    对端 {t.remoteAddr} · {formatBytes(t.bytesSent)}
                    {t.bytesTotal > 0 ? ` / ${formatBytes(t.bytesTotal)} (${pct}%)` : ""}
                  </div>
                  {t.bytesTotal > 0 && (
                    <div className={styles.progressTrack}>
                      <div
                        className={styles.progressBar}
                        style={{ width: `${pct}%` }}
                      />
                    </div>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
