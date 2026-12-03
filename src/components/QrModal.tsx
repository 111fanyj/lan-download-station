import { useEffect, useState } from "react";
import QRCode from "qrcode";
import { Check, Copy, ExternalLink, X } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ShareSummaryDto } from "../lib/tauri";
import { useAppStore } from "../lib/store";
import styles from "../app/App.module.css";

interface Props {
  share: ShareSummaryDto | null;
  onClose: () => void;
}

export function QrModal({ share, onClose }: Props) {
  const buildShareUrl = useAppStore((s) => s.buildShareUrl);
  const [dataUrl, setDataUrl] = useState<string>("");
  const [copied, setCopied] = useState(false);

  const url = share ? buildShareUrl(share.token) : "";

  useEffect(() => {
    if (!url) return;
    let active = true;
    QRCode.toDataURL(url, {
      width: 240,
      margin: 2,
      color: { dark: "#0f172a", light: "#ffffff" },
    }).then((res) => {
      if (active) setDataUrl(res);
    });
    return () => {
      active = false;
    };
  }, [url]);

  if (!share) return null;

  const handleCopy = async () => {
    await navigator.clipboard.writeText(url);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div className={styles.modalBackdrop} onClick={onClose}>
      <div
        className={styles.modalCard}
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="分享二维码"
      >
        <div className={styles.modalHeader}>
          <div>
            <h3 className={styles.modalTitle}>{share.displayName}</h3>
            <p className={styles.muted}>手机扫码或浏览器打开以下局域网地址</p>
          </div>
          <button
            className={styles.iconBtn}
            onClick={onClose}
            aria-label="关闭"
          >
            <X size={18} />
          </button>
        </div>

        <div className={styles.qrBox}>
          {dataUrl ? (
            <img src={dataUrl} alt="分享二维码" width={220} height={220} />
          ) : (
            <div className={styles.muted}>生成中...</div>
          )}
        </div>

        <div className={styles.urlBox}>
          <code className={styles.urlCode}>{url}</code>
        </div>

        <div className={styles.modalActions}>
          <button className={styles.btnPrimary} onClick={handleCopy}>
            {copied ? <Check size={16} /> : <Copy size={16} />}
            {copied ? "已复制链接" : "复制链接"}
          </button>
          <button
            className={styles.btn}
            onClick={() => openUrl(url).catch(() => undefined)}
          >
            <ExternalLink size={16} />
            浏览器打开
          </button>
        </div>
      </div>
    </div>
  );
}
