import { useEffect, useRef, useState } from "react";
import QRCode from "qrcode";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Check,
  Copy,
  Download,
  ExternalLink,
  FilePlus2,
  FolderOpen,
  KeyRound,
  Paperclip,
  QrCode,
  RefreshCw,
  Send,
  Trash2,
  X,
} from "lucide-react";
import { useAppStore } from "../../lib/store";
import { formatBytes, type PastedFileInput } from "../../lib/tauri";
import styles from "../../app/App.module.css";

interface PendingFile {
  id: string;
  file: File;
  previewUrl: string | null;
}

function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = typeof reader.result === "string" ? reader.result : "";
      const commaIdx = result.indexOf(",");
      resolve(commaIdx >= 0 ? result.slice(commaIdx + 1) : result);
    };
    reader.onerror = () => reject(reader.error ?? new Error("读取文件失败"));
    reader.readAsDataURL(file);
  });
}

function extractClipboardFiles(data: DataTransfer | null): File[] {
  if (!data) return [];
  if (data.files && data.files.length > 0) {
    return Array.from(data.files);
  }
  const files: File[] = [];
  if (data.items) {
    for (const item of Array.from(data.items)) {
      if (item.kind === "file") {
        const f = item.getAsFile();
        if (f) files.push(f);
      }
    }
  }
  return files;
}

function formatTime(ms: number): string {
  const d = new Date(ms);
  const pad = (n: number) => (n < 10 ? `0${n}` : `${n}`);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(
    d.getHours()
  )}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

export function MessagesView() {
  const messages = useAppStore((s) => s.messages);
  const settings = useAppStore((s) => s.settings);
  const updateSettings = useAppStore((s) => s.updateSettings);
  const regenerateMessageCode = useAppStore((s) => s.regenerateMessageCode);
  const pushMessage = useAppStore((s) => s.pushMessage);
  const pushMessageFiles = useAppStore((s) => s.pushMessageFiles);
  const pushMessageBlobs = useAppStore((s) => s.pushMessageBlobs);
  const deleteMessage = useAppStore((s) => s.deleteMessage);
  const clearMessages = useAppStore((s) => s.clearMessages);
  const openMessageFile = useAppStore((s) => s.openMessageFile);
  const revealMessageFile = useAppStore((s) => s.revealMessageFile);
  const saveMessageFile = useAppStore((s) => s.saveMessageFile);
  const buildMessagesUrl = useAppStore((s) => s.buildMessagesUrl);

  const [draft, setDraft] = useState("");
  const [pendingFiles, setPendingFiles] = useState<PendingFile[]>([]);
  const [isDragging, setIsDragging] = useState(false);
  const pendingRef = useRef<PendingFile[]>([]);
  pendingRef.current = pendingFiles;
  const [codeDraft, setCodeDraft] = useState(settings.messageCode);
  const [sending, setSending] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [savedFileId, setSavedFileId] = useState<string | null>(null);
  const [savingFileId, setSavingFileId] = useState<string | null>(null);
  const [copiedUrl, setCopiedUrl] = useState(false);
  const [copiedCode, setCopiedCode] = useState(false);
  const [showQr, setShowQr] = useState(false);
  const [qrDataUrl, setQrDataUrl] = useState("");

  useEffect(() => {
    return () => {
      for (const pf of pendingRef.current) {
        if (pf.previewUrl) URL.revokeObjectURL(pf.previewUrl);
      }
    };
  }, []);

  useEffect(() => {
    setCodeDraft(settings.messageCode);
  }, [settings.messageCode]);

  const messagesUrl = buildMessagesUrl();

  useEffect(() => {
    if (!showQr) return;
    let active = true;
    QRCode.toDataURL(messagesUrl, {
      width: 220,
      margin: 2,
      color: { dark: "#0f172a", light: "#ffffff" },
    }).then((res) => {
      if (active) setQrDataUrl(res);
    });
    return () => {
      active = false;
    };
  }, [showQr, messagesUrl]);

  const appendPendingFiles = (files: File[]) => {
    if (files.length === 0) return;
    const next: PendingFile[] = files.map((file, idx) => ({
      id: `${Date.now()}-${idx}-${Math.random().toString(36).slice(2, 8)}`,
      file,
      previewUrl: file.type.startsWith("image/") ? URL.createObjectURL(file) : null,
    }));
    setPendingFiles((prev) => [...prev, ...next]);
  };

  const removePendingFile = (id: string) => {
    setPendingFiles((prev) => {
      const target = prev.find((p) => p.id === id);
      if (target?.previewUrl) URL.revokeObjectURL(target.previewUrl);
      return prev.filter((p) => p.id !== id);
    });
  };

  const handleSend = async () => {
    if (sending) return;
    if (pendingFiles.length === 0 && !draft.trim()) return;
    setSending(true);
    let ok = false;
    if (pendingFiles.length > 0) {
      const payload: PastedFileInput[] = await Promise.all(
        pendingFiles.map(async (pf, idx) => ({
          name: pf.file.name || `pasted-${idx + 1}`,
          mime: pf.file.type || undefined,
          dataBase64: await fileToBase64(pf.file),
        }))
      );
      ok = await pushMessageBlobs(payload, draft.trim() || undefined);
      if (ok) {
        for (const pf of pendingFiles) {
          if (pf.previewUrl) URL.revokeObjectURL(pf.previewUrl);
        }
        setPendingFiles([]);
        setDraft("");
      }
    } else {
      ok = await pushMessage(draft);
      if (ok) {
        setDraft("");
      }
    }
    setSending(false);
  };

  const handlePickFiles = async () => {
    if (sending) return;
    const selected = await open({ multiple: true, directory: false });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    if (paths.length === 0) return;
    setSending(true);
    const caption = draft.trim() || undefined;
    const ok = await pushMessageFiles(paths, caption);
    setSending(false);
    if (ok && caption) {
      setDraft("");
    }
  };

  const handleCopyUrl = async () => {
    await navigator.clipboard.writeText(messagesUrl);
    setCopiedUrl(true);
    setTimeout(() => setCopiedUrl(false), 1800);
  };

  const handleCopyItem = async (id: string, content: string) => {
    await navigator.clipboard.writeText(content);
    setCopiedId(id);
    setTimeout(() => setCopiedId((prev) => (prev === id ? null : prev)), 1500);
  };

  const handleSaveAttachment = async (msgId: string, fileId: string, fileName: string) => {
    if (savingFileId === fileId) return;
    const destPath = await save({
      defaultPath: fileName,
      title: "保存文件",
    });
    if (!destPath) return;
    setSavingFileId(fileId);
    const ok = await saveMessageFile(msgId, fileId, destPath);
    setSavingFileId((prev) => (prev === fileId ? null : prev));
    if (ok) {
      setSavedFileId(fileId);
      setTimeout(() => setSavedFileId((prev) => (prev === fileId ? null : prev)), 1800);
    }
  };

  return (
    <>
      <div className={styles.card}>
        <div className={styles.cardHeader}>
          <div>
            <h2 className={styles.cardTitle}>局域网消息流</h2>
            <p className={styles.muted} style={{ marginTop: 4 }}>
              在此粘贴或输入文本发送，局域网设备打开{" "}
              <code>{messagesUrl}</code> 即可实时同步并一键复制
            </p>
          </div>
          <div className={styles.rowActions}>
            <button className={styles.btn} onClick={handleCopyUrl}>
              {copiedUrl ? <Check size={14} /> : <Copy size={14} />}
              {copiedUrl ? "已复制地址" : "复制地址"}
            </button>
            <button className={styles.btn} onClick={() => setShowQr(true)}>
              <QrCode size={14} />
              二维码
            </button>
            <button
              className={styles.btn}
              onClick={() => openUrl(messagesUrl).catch(() => undefined)}
            >
              <ExternalLink size={14} />
              打开网页
            </button>
          </div>
        </div>

        <div
          style={{
            display: "flex",
            flexWrap: "wrap",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
            padding: "10px 12px",
            marginBottom: 12,
            borderRadius: 10,
            border: "1px solid var(--border)",
            background: "var(--surface-sub, var(--bg))",
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <KeyRound size={15} color="var(--accent)" />
            <span style={{ fontSize: 13, fontWeight: 600 }}>统一访问码</span>
            <span className={styles.muted}>
              在任意文件页勾选「消息流 (2:1)」或打开消息流时输入此 4 位字符
            </span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
            <input
              className={styles.input}
              style={{
                width: 84,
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
              aria-label="消息流访问码"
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
              onClick={async () => {
                await navigator.clipboard.writeText(settings.messageCode);
                setCopiedCode(true);
                setTimeout(() => setCopiedCode(false), 1500);
              }}
            >
              {copiedCode ? <Check size={14} /> : <Copy size={14} />}
              {copiedCode ? "已复制" : "复制"}
            </button>
            <button
              className={styles.btn}
              onClick={() => void regenerateMessageCode()}
              title="随机生成新的 4 位访问码"
            >
              <RefreshCw size={14} />
              随机生成
            </button>
          </div>
        </div>

        <div
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 10,
            borderRadius: 10,
            outline: isDragging ? "2px dashed var(--accent)" : "none",
            outlineOffset: 4,
          }}
          onDragOver={(e) => {
            if (e.dataTransfer.types.includes("Files")) {
              e.preventDefault();
              setIsDragging(true);
            }
          }}
          onDragLeave={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
              setIsDragging(false);
            }
          }}
          onDrop={(e) => {
            setIsDragging(false);
            const files = extractClipboardFiles(e.dataTransfer);
            if (files.length > 0) {
              e.preventDefault();
              appendPendingFiles(files);
            }
          }}
        >
          <textarea
            className={styles.input}
            rows={4}
            placeholder="在此粘贴文本、图片或文件，或直接拖入文件（Ctrl/Cmd + Enter 快速发送）..."
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onPaste={(e) => {
              const files = extractClipboardFiles(e.clipboardData);
              if (files.length > 0) {
                e.preventDefault();
                appendPendingFiles(files);
              }
            }}
            onKeyDown={(e) => {
              if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
                e.preventDefault();
                void handleSend();
              }
            }}
            style={{
              width: "100%",
              resize: "vertical",
              fontFamily:
                "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
              lineHeight: 1.5,
            }}
          />
          {pendingFiles.length > 0 && (
            <div
              style={{
                display: "flex",
                flexWrap: "wrap",
                gap: 8,
                padding: 8,
                borderRadius: 8,
                border: "1px solid var(--border)",
                background: "var(--surface-sub, var(--bg))",
              }}
            >
              {pendingFiles.map((pf) => (
                <div
                  key={pf.id}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 8,
                    padding: "6px 8px",
                    borderRadius: 8,
                    border: "1px solid var(--border)",
                    background: "var(--surface, var(--card))",
                    maxWidth: 260,
                  }}
                >
                  {pf.previewUrl ? (
                    <img
                      src={pf.previewUrl}
                      alt={pf.file.name || "粘贴的图片"}
                      style={{
                        width: 40,
                        height: 40,
                        objectFit: "cover",
                        borderRadius: 6,
                        flexShrink: 0,
                      }}
                    />
                  ) : (
                    <Paperclip size={16} color="var(--accent)" style={{ flexShrink: 0 }} />
                  )}
                  <div style={{ minWidth: 0, flex: 1 }}>
                    <div
                      style={{
                        fontSize: 12,
                        fontWeight: 500,
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {pf.file.name || "粘贴的文件"}
                    </div>
                    <div className={styles.muted} style={{ fontSize: 11 }}>
                      {formatBytes(pf.file.size)}
                    </div>
                  </div>
                  <button
                    type="button"
                    className={styles.iconBtn}
                    onClick={() => removePendingFile(pf.id)}
                    aria-label="移除附件"
                    style={{ padding: 4 }}
                  >
                    <X size={14} />
                  </button>
                </div>
              ))}
            </div>
          )}
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              gap: 10,
            }}
          >
            <span className={styles.muted}>
              共 {messages.length} 条消息 · 网页端通过 SSE 实时同步
            </span>
            <div className={styles.rowActions}>
              {messages.length > 0 && (
                <button className={styles.btn} onClick={() => clearMessages()}>
                  <Trash2 size={14} />
                  清空全部
                </button>
              )}
              <button
                className={styles.btn}
                disabled={sending}
                onClick={() => void handlePickFiles()}
              >
                <FilePlus2 size={14} />
                下发文件
              </button>
              <button
                className={styles.btnPrimary}
                disabled={(!draft.trim() && pendingFiles.length === 0) || sending}
                onClick={() => void handleSend()}
              >
                <Send size={14} />
                {sending
                  ? "发送中..."
                  : pendingFiles.length > 0
                  ? `发送 (${pendingFiles.length} 个附件)`
                  : "发送消息"}
              </button>
            </div>
          </div>
        </div>
      </div>

      <div className={styles.card}>
        <div className={styles.cardHeader}>
          <h2 className={styles.cardTitle}>已同步消息</h2>
        </div>

        {messages.length === 0 ? (
          <div className={styles.emptyState}>
            暂无消息，请在上方输入框粘贴文本并发送。
          </div>
        ) : (
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            {messages.map((item, idx) => (
              <div
                key={item.id}
                style={{
                  border: "1px solid var(--border)",
                  borderRadius: 10,
                  padding: 12,
                  background: "var(--surface-sub, var(--bg))",
                  display: "flex",
                  flexDirection: "column",
                  gap: 8,
                }}
              >
                <div
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    gap: 8,
                  }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                    <span
                      className={`${styles.tag} ${
                        item.sender && item.sender !== "desktop"
                          ? styles.tagOk
                          : styles.tagMuted
                      }`}
                    >
                      {item.sender && item.sender !== "desktop"
                        ? item.sender.replace(/^web/, "网页端")
                        : "桌面端"}
                    </span>
                    <span className={styles.muted}>
                      {idx === 0 ? "最新 · " : ""}
                      {formatTime(item.createdAt)}
                    </span>
                  </div>
                  <div className={styles.rowActions}>
                    {item.content && (
                      <button
                        className={styles.btn}
                        onClick={() => void handleCopyItem(item.id, item.content)}
                      >
                        {copiedId === item.id ? (
                          <Check size={14} />
                        ) : (
                          <Copy size={14} />
                        )}
                        {copiedId === item.id ? "已复制" : "一键复制"}
                      </button>
                    )}
                    <button
                      className={styles.btn}
                      onClick={() => void deleteMessage(item.id)}
                      aria-label="删除消息"
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                </div>
                {item.content && (
                  <pre
                    style={{
                      margin: 0,
                      padding: 10,
                      borderRadius: 8,
                      border: "1px solid var(--border)",
                      background: "var(--surface, var(--card))",
                      fontFamily:
                        "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
                      fontSize: 13,
                      lineHeight: 1.5,
                      whiteSpace: "pre-wrap",
                      wordBreak: "break-word",
                    }}
                  >
                    {item.content}
                  </pre>
                )}
                {item.attachments && item.attachments.length > 0 && (
                  <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                    {item.attachments.map((f) => (
                      <div
                        key={f.id}
                        style={{
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 8,
                          padding: "8px 10px",
                          borderRadius: 8,
                          border: "1px solid var(--border)",
                          background: "var(--surface, var(--card))",
                        }}
                      >
                        <button
                          type="button"
                          onClick={() => void openMessageFile(item.id, f.id)}
                          title="点击打开文件"
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 8,
                            minWidth: 0,
                            flex: 1,
                            background: "transparent",
                            border: "none",
                            padding: 0,
                            color: "inherit",
                            cursor: "pointer",
                            textAlign: "left",
                          }}
                        >
                          <Paperclip size={14} color="var(--accent)" style={{ flexShrink: 0 }} />
                          <span
                            style={{
                              fontSize: 13,
                              fontWeight: 500,
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                            }}
                          >
                            {f.name}
                          </span>
                        </button>
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 6,
                            flexShrink: 0,
                          }}
                        >
                          <span className={styles.muted} style={{ marginRight: 4 }}>
                            {formatBytes(f.size)}
                          </span>
                          <button
                            type="button"
                            className={styles.btn}
                            onClick={() => void openMessageFile(item.id, f.id)}
                            title="用系统默认应用打开"
                          >
                            <ExternalLink size={13} />
                            打开
                          </button>
                          <button
                            type="button"
                            className={styles.btn}
                            disabled={savingFileId === f.id}
                            onClick={() => void handleSaveAttachment(item.id, f.id, f.name)}
                            title="另存到本地目录"
                          >
                            {savedFileId === f.id ? (
                              <Check size={13} />
                            ) : (
                              <Download size={13} />
                            )}
                            {savingFileId === f.id
                              ? "保存中..."
                              : savedFileId === f.id
                              ? "已保存"
                              : "另存为"}
                          </button>
                          <button
                            type="button"
                            className={styles.btn}
                            onClick={() => void revealMessageFile(item.id, f.id)}
                            title="在文件夹中显示"
                            aria-label="在文件夹中显示"
                          >
                            <FolderOpen size={13} />
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </div>

      {showQr && (
        <div className={styles.modalBackdrop} onClick={() => setShowQr(false)}>
          <div
            className={styles.modalCard}
            onClick={(e) => e.stopPropagation()}
            role="dialog"
            aria-modal="true"
            aria-label="消息流二维码"
          >
            <div className={styles.modalHeader}>
              <div>
                <h3 className={styles.modalTitle}>消息流同步页</h3>
                <p className={styles.muted}>手机扫码即可实时查看并一键复制</p>
              </div>
              <button
                className={styles.iconBtn}
                onClick={() => setShowQr(false)}
                aria-label="关闭"
              >
                <X size={18} />
              </button>
            </div>
            <div className={styles.qrBox}>
              {qrDataUrl ? (
                <img
                  src={qrDataUrl}
                  alt="消息流二维码"
                  width={220}
                  height={220}
                />
              ) : (
                <div className={styles.muted}>生成中...</div>
              )}
            </div>
            <div className={styles.urlBox}>
              <code className={styles.urlCode}>{messagesUrl}</code>
            </div>
            <div className={styles.modalActions}>
              <button className={styles.btnPrimary} onClick={handleCopyUrl}>
                {copiedUrl ? <Check size={16} /> : <Copy size={16} />}
                {copiedUrl ? "已复制地址" : "复制地址"}
              </button>
              <button
                className={styles.btn}
                onClick={() => openUrl(messagesUrl).catch(() => undefined)}
              >
                <ExternalLink size={16} />
                浏览器打开
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
