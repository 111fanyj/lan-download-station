import { AlertTriangle, CheckCircle2, X, XCircle } from "lucide-react";
import { useAppStore } from "../lib/store";
import styles from "../app/App.module.css";

export function DiagnosticsModal() {
  const open = useAppStore((s) => s.showDiagnostics);
  const setOpen = useAppStore((s) => s.setShowDiagnostics);
  const items = useAppStore((s) => s.diagnostics);

  if (!open) return null;

  return (
    <div className={styles.modalBackdrop} onClick={() => setOpen(false)}>
      <div
        className={styles.modalCard}
        style={{ maxWidth: 540 }}
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="网络诊断"
      >
        <div className={styles.modalHeader}>
          <div>
            <h3 className={styles.modalTitle}>局域网连通性诊断</h3>
            <p className={styles.muted}>检查本机监听状态、可用网卡与防火墙提示</p>
          </div>
          <button
            className={styles.iconBtn}
            onClick={() => setOpen(false)}
            aria-label="关闭"
          >
            <X size={18} />
          </button>
        </div>

        <div className={styles.diagList}>
          {items.map((item) => (
            <div key={item.id} className={styles.diagItem}>
              <div className={styles.diagIcon}>
                {item.status === "ok" && (
                  <CheckCircle2 size={18} color="var(--ok)" />
                )}
                {item.status === "warn" && (
                  <AlertTriangle size={18} color="var(--warn)" />
                )}
                {item.status === "error" && (
                  <XCircle size={18} color="var(--danger)" />
                )}
              </div>
              <div>
                <div className={styles.diagTitle}>{item.title}</div>
                <div className={styles.muted}>{item.detail}</div>
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
