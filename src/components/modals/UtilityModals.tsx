import React, { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { BackupEntry, DocumentModel, ScriptSpellIssue, UiLanguage } from "../../types";
import { t } from "../../i18n";

export const BackupsModal: React.FC<{
  recentFiles: string[];
  backups: BackupEntry[];
  language: UiLanguage;
  onOpenPath: (path: string) => void;
  onClose: () => void;
}> = ({ recentFiles, backups, language, onOpenPath, onClose }) => {
  const formatTime = (epoch: number) => {
    if (!epoch) return "";
    return new Date(epoch * 1000).toLocaleString();
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" style={{ width: 780 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>{t(language, "recentBackupsTitle")}</h2>
          <button className="btn" onClick={onClose}>
            {t(language, "close")}
          </button>
        </div>
        <div className="modal-body">
          <div className="inspector-section-title">
            {t(language, "recentFiles")} ({recentFiles.length})
          </div>
          {recentFiles.length === 0 ? (
            <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
              No recent files yet. Open or save a .fdx file to see it here.
            </div>
          ) : (
            <table className="data-table">
              <tbody>
                {recentFiles.map((p) => (
                  <tr key={p}>
                    <td style={{ fontFamily: "var(--script-font)" }}>{p}</td>
                    <td style={{ width: 90, textAlign: "right" }}>
                      <button
                        className="btn active"
                        onClick={() => {
                          onOpenPath(p);
                          onClose();
                        }}
                      >
                        Open
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}

          <div className="inspector-section-title" style={{ marginTop: 12 }}>
            Autosave Backups ({backups.length} snapshots in %LOCALAPPDATA%\Screenplay\backups)
          </div>
          {backups.length === 0 ? (
            <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
              Autosave runs automatically every 30 seconds while you write.
            </div>
          ) : (
            <table className="data-table">
              <thead>
                <tr>
                  <th>Snapshot</th>
                  <th>Saved</th>
                  <th>Size</th>
                  <th></th>
                </tr>
              </thead>
              <tbody>
                {backups.map((b) => (
                  <tr key={b.path}>
                    <td style={{ fontFamily: "var(--script-font)" }}>{b.name}</td>
                    <td>{formatTime(b.modified_epoch)}</td>
                    <td>{(b.size_bytes / 1024).toFixed(1)} KB</td>
                    <td style={{ textAlign: "right" }}>
                      <button
                        className="btn active"
                        onClick={() => {
                          onOpenPath(b.path);
                          onClose();
                        }}
                      >
                        Restore
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
};




export interface PaletteCommand {
  id: string;
  label: string;
  shortcut?: string;
  run: () => void;
}

export const CommandPaletteModal: React.FC<{
  commands: PaletteCommand[];
  language: UiLanguage;
  onClose: () => void;
}> = ({ commands, language, onClose }) => {
  const [q, setQ] = useState("");
  const filtered = useMemo(() => {
    const ql = q.trim().toLowerCase();
    if (!ql) return commands;
    return commands.filter(
      (c) =>
        c.label.toLowerCase().includes(ql) ||
        (c.shortcut && c.shortcut.toLowerCase().includes(ql))
    );
  }, [commands, q]);

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" style={{ width: 540 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <input
            className="search-input"
            style={{ width: "100%", fontSize: 13 }}
            placeholder={t(language, "commandPlaceholder")}
            value={q}
            onChange={(e) => setQ(e.target.value)}
            autoFocus
            onKeyDown={(e) => {
              if (e.key === "Escape") onClose();
              if (e.key === "Enter" && filtered[0]) {
                filtered[0].run();
                onClose();
              }
            }}
          />
        </div>
        <div className="modal-body" style={{ maxHeight: 420, gap: 4 }}>
          {filtered.map((cmd) => (
            <button
              key={cmd.id}
              className="btn"
              style={{
                justifyContent: "space-between",
                width: "100%",
                padding: "8px 12px",
                textAlign: "left",
              }}
              onClick={() => {
                cmd.run();
                onClose();
              }}
            >
              <span>{cmd.label}</span>
              {cmd.shortcut && (
                <span style={{ color: "var(--text-muted)", fontSize: 11 }}>{cmd.shortcut}</span>
              )}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
};



export const SpellcheckModal: React.FC<{
  doc: DocumentModel;
  language: UiLanguage;
  spellcheckAvailable?: boolean;
  spellcheckEnabled: boolean;
  spellcheckLanguage: string;
  customDictionary: string[];
  onToggleEnabled: (enabled: boolean) => void;
  onChangeSpellLanguage: (lang: string) => void;
  onAddDictionaryWord: (word: string) => void;
  onRemoveDictionaryWord: (word: string) => void;
  onReplaceIssue: (
    blockIndex: number,
    start: number,
    length: number,
    replacement: string,
    dualSide?: "left" | "right",
    dualParaIndex?: number
  ) => void;
  onFlushPendingDelta?: () => Promise<void>;
  onJumpToBlock: (blockIndex: number) => void;
  onClose: () => void;
}> = ({
  doc: _doc,
  language,
  spellcheckAvailable = true,
  spellcheckEnabled,
  spellcheckLanguage,
  customDictionary,
  onToggleEnabled,
  onChangeSpellLanguage,
  onAddDictionaryWord,
  onRemoveDictionaryWord,
  onReplaceIssue,
  onFlushPendingDelta,
  onJumpToBlock,
  onClose,
}) => {
  const [tab, setTab] = useState<"scan" | "dict">("scan");
  const [catalog, setCatalog] = useState<
    { tag: string; label: string; installed: boolean; source: string }[]
  >([
    { tag: "en-US", label: "English (US)", installed: true, source: "system" },
    { tag: "it-IT", label: "Italiano", installed: true, source: "system" },
  ]);
  const [installingLang, setInstallingLang] = useState<string | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);
  const [scanError, setScanError] = useState<string | null>(null);
  const [issues, setIssues] = useState<ScriptSpellIssue[]>([]);
  const [scanning, setScanning] = useState(false);
  const [hasScanned, setHasScanned] = useState(false);
  const [newWord, setNewWord] = useState("");
  const scanSeqRef = useRef(0);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  useEffect(() => {
    if (!spellcheckAvailable) return;
    let cancelled = false;
    invoke<{ tag: string; label: string; installed: boolean; source: string }[]>(
      "spellcheck_catalog_cmd"
    )
      .then((list) => {
        if (!cancelled && mountedRef.current && list.length > 0) setCatalog(list);
      })
      .catch(() => {
        invoke<string[]>("spellcheck_languages_cmd")
          .then((list) => {
            if (!cancelled && mountedRef.current && list.length > 0) {
              setCatalog(
                list.map((tag) => ({ tag, label: tag, installed: true, source: "system" }))
              );
            }
          })
          .catch(() => {});
      });
    return () => {
      cancelled = true;
    };
  }, [spellcheckAvailable]);

  const installedLangs = catalog.filter((item) => item.installed);
  const downloadableLangs = catalog.filter((item) => !item.installed);
  const normalizedSelectedTag = useMemo(() => {
    const norm = (s: string) => s.trim().replace(/_/g, "-").toLowerCase();
    const target = norm(spellcheckLanguage);
    const exact = catalog.find((c) => norm(c.tag) === target);
    if (exact) return exact.tag;
    const prefix = target.split("-")[0];
    const loose = catalog.find((c) => norm(c.tag).split("-")[0] === prefix);
    return loose ? loose.tag : spellcheckLanguage;
  }, [catalog, spellcheckLanguage]);
  const hasSelectedInCatalog = catalog.some((c) => c.tag === normalizedSelectedTag);

  const handleSelectLanguage = async (nextTag: string) => {
    setInstallError(null);
    const norm = (s: string) => s.trim().replace(/_/g, "-").toLowerCase();
    const entry = catalog.find((c) => norm(c.tag) === norm(nextTag));
    if (!entry || entry.installed) {
      onChangeSpellLanguage(entry?.tag ?? nextTag);
      return;
    }
    setInstallingLang(`${entry.label} (${entry.tag})`);
    try {
      const installed = await invoke<{
        tag: string;
        label: string;
        installed: boolean;
        source: string;
      }>("install_spellcheck_dictionary_cmd", {
        language: entry.tag,
      });
      if (!mountedRef.current) return;
      setCatalog((prev) =>
        prev.map((item) =>
          norm(item.tag) === norm(installed.tag) ? installed : item
        )
      );
      setInstallingLang(null);
      onChangeSpellLanguage(installed.tag);
    } catch (err) {
      if (!mountedRef.current) return;
      const msg = typeof err === "string" ? err : String(err);
      setInstallError(
        language === "it"
          ? `Impossibile scaricare il dizionario ${entry.label} (${entry.tag}): ${msg}`
          : `Could not download ${entry.label} (${entry.tag}) dictionary: ${msg}`
      );
    } finally {
      if (mountedRef.current) {
        setInstallingLang(null);
      }
    }
  };

  const runScan = async (langOverride?: string) => {
    if (!spellcheckAvailable) {
      setIssues([]);
      setHasScanned(false);
      return;
    }
    const seq = ++scanSeqRef.current;
    setScanning(true);
    setScanError(null);
    try {
      if (onFlushPendingDelta) {
        await onFlushPendingDelta();
      }
      const res = await invoke<ScriptSpellIssue[]>("spellcheck_document_cmd", {
        doc: null,
        language: langOverride ?? normalizedSelectedTag,
      });
      if (!mountedRef.current || seq !== scanSeqRef.current) return;
      setIssues(res);
      setHasScanned(true);
    } catch (err) {
      if (!mountedRef.current || seq !== scanSeqRef.current) return;
      setIssues([]);
      setScanError(typeof err === "string" ? err : String(err));
    } finally {
      if (mountedRef.current && seq === scanSeqRef.current) {
        setScanning(false);
      }
    }
  };

  useEffect(() => {
    if (spellcheckAvailable && !installingLang) {
      runScan();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [spellcheckAvailable, spellcheckLanguage, customDictionary]);

  const handleSafeClose = () => {
    if (installingLang) return;
    onClose();
  };

  return (
    <div className="modal-backdrop" onClick={handleSafeClose}>
      <div className="modal" style={{ width: 720 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>
            {language === "it"
              ? "Controllo Ortografico & Dizionario Personalizzato"
              : "Spellcheck & Custom Dictionary"}
          </h2>
          <button className="btn" disabled={installingLang !== null} onClick={handleSafeClose}>
            {t(language, "close")}
          </button>
        </div>
        <div className="modal-body">
          {!spellcheckAvailable && (
            <div
              style={{
                padding: "10px 12px",
                borderRadius: 6,
                background: "var(--accent-dim)",
                border: "1px solid var(--border)",
                fontSize: 12.5,
                color: "var(--text-main)",
              }}
            >
              {language === "it"
                ? "Nessun motore ortografico di sistema rilevato. Su Linux installa `hunspell` (es. `sudo apt install hunspell hunspell-it hunspell-en-us`) e riavvia l'app."
                : "No system spellcheck engine detected. On Linux, install `hunspell` (e.g. `sudo apt install hunspell hunspell-en-us`) and restart the app."}
            </div>
          )}
          <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
            <label className="checkbox-row">
              <input
                type="checkbox"
                disabled={!spellcheckAvailable}
                checked={spellcheckAvailable && spellcheckEnabled}
                onChange={(e) => onToggleEnabled(e.target.checked)}
              />
              <span>
                {language === "it"
                  ? "Controllo ortografico dal vivo mentre scrivi"
                  : "Live spellcheck while typing"}
              </span>
            </label>
            <div style={{ display: "flex", alignItems: "center", gap: 6, marginLeft: "auto" }}>
              <span style={{ fontSize: 12, color: "var(--text-muted)" }}>
                {language === "it" ? "Lingua dizionario:" : "Dictionary language:"}
              </span>
              <select
                className="select-control"
                style={{ minWidth: 220 }}
                disabled={!spellcheckAvailable || installingLang !== null}
                value={normalizedSelectedTag}
                onChange={(e) => {
                  void handleSelectLanguage(e.target.value);
                }}
              >
                {!hasSelectedInCatalog && normalizedSelectedTag && (
                  <option value={normalizedSelectedTag}>{normalizedSelectedTag}</option>
                )}
                <optgroup
                  label={
                    language === "it" ? "Pronte (installate)" : "Ready (installed)"
                  }
                >
                  {installedLangs.map((item) => (
                    <option key={item.tag} value={item.tag}>
                      {item.label === item.tag ? item.tag : `${item.label} (${item.tag})`}
                    </option>
                  ))}
                </optgroup>
                {downloadableLangs.length > 0 && (
                  <optgroup
                    label={
                      language === "it"
                        ? "Altre lingue (download automatico)"
                        : "More languages (auto-download)"
                    }
                  >
                    {downloadableLangs.map((item) => (
                      <option key={item.tag} value={item.tag}>
                        {item.label} ({item.tag})
                      </option>
                    ))}
                  </optgroup>
                )}
              </select>
            </div>
          </div>

          {installingLang && (
            <div
              style={{
                padding: "8px 12px",
                borderRadius: 6,
                background: "var(--accent-dim)",
                border: "1px solid var(--accent)",
                fontSize: 12.5,
                color: "var(--text-main)",
              }}
            >
              {language === "it"
                ? `Download e installazione dizionario ${installingLang} in corso... (salvato offline dopo il primo utilizzo)`
                : `Downloading & installing ${installingLang} dictionary... (saved offline after first use)`}
            </div>
          )}

          {installError && (
            <div
              style={{
                padding: "8px 12px",
                borderRadius: 6,
                background: "rgba(239, 68, 68, 0.1)",
                border: "1px solid var(--danger)",
                fontSize: 12,
                color: "var(--text-main)",
                wordBreak: "break-word",
              }}
            >
              {installError}
            </div>
          )}

          {scanError && (
            <div
              style={{
                padding: "8px 12px",
                borderRadius: 6,
                background: "var(--danger-bg)",
                border: "1px solid var(--danger)",
                fontSize: 12,
                color: "var(--danger-text)",
                wordBreak: "break-word",
              }}
            >
              {scanError}
            </div>
          )}

          <div className="tab-row">
            <button
              className={`btn ${tab === "scan" ? "active" : ""}`}
              onClick={() => setTab("scan")}
            >
              {language === "it" ? "Errori nel copione" : "Script Errors"} ({issues.length})
            </button>
            <button
              className={`btn ${tab === "dict" ? "active" : ""}`}
              onClick={() => setTab("dict")}
            >
              {language === "it" ? "Dizionario personalizzato" : "Custom Dictionary"} (
              {customDictionary.length})
            </button>
            {tab === "scan" && (
              <button
                className="btn primary"
                style={{ marginLeft: "auto" }}
                disabled={scanning || !spellcheckAvailable}
                onClick={() => runScan()}
              >
                {scanning
                  ? language === "it"
                    ? "Scansione..."
                    : "Scanning..."
                  : language === "it"
                  ? "Riscansiona copione"
                  : "Rescan Script"}
              </button>
            )}
          </div>

          {tab === "scan" ? (
            issues.length === 0 ? (
              <div style={{ padding: 24, textAlign: "center", color: "var(--text-muted)" }}>
                {scanning
                  ? language === "it"
                    ? "Analisi ortografica in corso..."
                    : "Scanning screenplay..."
                  : hasScanned
                  ? language === "it"
                    ? "Nessun errore ortografico rilevato! (Nomi dei personaggi e location sono esclusi automaticamente.)"
                    : "No spelling errors found! (Character names & locations are whitelisted automatically.)"
                  : ""}
              </div>
            ) : (
              <div style={{ maxHeight: 380, overflowY: "auto", display: "flex", flexDirection: "column", gap: 8 }}>
                {issues.map((iss, i) => (
                  <div
                    key={`${iss.block_index}-${iss.start}-${i}`}
                    style={{
                      border: "1px solid var(--border)",
                      borderRadius: 6,
                      padding: 10,
                      background: "var(--bg-app)",
                      display: "flex",
                      flexDirection: "column",
                      gap: 6,
                    }}
                  >
                    <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                      <div>
                        <strong style={{ color: "#f87171", fontFamily: "var(--script-font)" }}>
                          {iss.word}
                        </strong>
                        <span style={{ fontSize: 11, color: "var(--text-muted)", marginLeft: 10 }}>
                          {iss.context}
                        </span>
                      </div>
                      <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
                        <button
                          className="btn"
                          style={{ fontSize: 11, padding: "2px 8px" }}
                          onClick={() => {
                            onJumpToBlock(iss.block_index);
                            onClose();
                          }}
                        >
                          {language === "it" ? "Vai" : "Jump"}
                        </button>
                        <button
                          className="btn"
                          style={{ fontSize: 11, padding: "2px 8px" }}
                          onClick={() => onAddDictionaryWord(iss.word)}
                        >
                          + {language === "it" ? "Dizionario" : "Dictionary"}
                        </button>
                      </div>
                    </div>
                    {iss.suggestions.length > 0 && (
                      <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                        <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          {language === "it" ? "Suggerimenti:" : "Suggestions:"}
                        </span>
                        {iss.suggestions.map((sug) => (
                          <button
                            key={sug}
                            className="btn"
                            style={{ fontSize: 11, padding: "2px 8px", color: "var(--accent)" }}
                            onClick={() => {
                              onReplaceIssue(
                                iss.block_index,
                                iss.start,
                                iss.length,
                                sug,
                                iss.dual_side,
                                iss.dual_para_index
                              );
                              const delta = sug.length - iss.length;
                              setIssues((prev) =>
                                prev
                                  .filter((_, idx) => idx !== i)
                                  .map((other) =>
                                    other.block_index === iss.block_index &&
                                    other.dual_side === iss.dual_side &&
                                    other.dual_para_index === iss.dual_para_index &&
                                    other.start > iss.start
                                      ? { ...other, start: other.start + delta }
                                      : other
                                  )
                              );
                            }}
                          >
                            {sug}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                ))}
              </div>
            )
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div style={{ display: "flex", gap: 8 }}>
                <input
                  className="search-input"
                  value={newWord}
                  onChange={(e) => setNewWord(e.target.value)}
                  placeholder={
                    language === "it"
                      ? "Aggiungi parola o nome (es. CYBERPUNK, VALERIO)..."
                      : "Add custom word or name..."
                  }
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && newWord.trim()) {
                      onAddDictionaryWord(newWord.trim());
                      setNewWord("");
                    }
                  }}
                />
                <button
                  className="btn primary"
                  disabled={!newWord.trim()}
                  onClick={() => {
                    onAddDictionaryWord(newWord.trim());
                    setNewWord("");
                  }}
                >
                  {language === "it" ? "Aggiungi" : "Add"}
                </button>
              </div>
              {customDictionary.length === 0 ? (
                <div style={{ color: "var(--text-muted)", fontSize: 12, padding: 14 }}>
                  {language === "it"
                    ? "Il dizionario personalizzato è vuoto. Puoi aggiungere parole da qui o con tasto destro su qualsiasi parola sottolineata."
                    : "Custom dictionary is empty. Add words here or right-click any underlined word."}
                </div>
              ) : (
                <div style={{ display: "flex", flexWrap: "wrap", gap: 6, maxHeight: 300, overflowY: "auto" }}>
                  {customDictionary.map((w) => (
                    <span
                      key={w}
                      style={{
                        display: "inline-flex",
                        alignItems: "center",
                        gap: 6,
                        padding: "4px 9px",
                        borderRadius: 99,
                        border: "1px solid var(--border)",
                        background: "var(--bg-app)",
                        fontSize: 12,
                      }}
                    >
                      {w}
                      <button
                        className="btn"
                        style={{ padding: "0 4px", fontSize: 11, border: "none" }}
                        onClick={() => onRemoveDictionaryWord(w)}
                        title={language === "it" ? "Rimuovi" : "Remove"}
                      >
                        &times;
                      </button>
                    </span>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};



export const UnsavedChangesModal: React.FC<{
  language: UiLanguage;
  actionLabel: string;
  onSaveAndContinue: () => void;
  onDiscardAndContinue: () => void;
  onCancel: () => void;
}> = ({ language, actionLabel, onSaveAndContinue, onDiscardAndContinue, onCancel }) => {
  return (
    <div className="modal-backdrop" onClick={onCancel}>
      <div className="modal" style={{ width: 460 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>
            {language === "it" ? "Modifiche non salvate" : "Unsaved Changes"}
          </h2>
          <button className="btn" onClick={onCancel}>
            {t(language, "cancel")}
          </button>
        </div>
        <div className="modal-body">
          <p style={{ margin: 0, lineHeight: 1.5, color: "var(--text-main)" }}>
            {language === "it"
              ? `Hai modifiche non salvate nella sceneggiatura corrente. Vuoi salvare prima di ${actionLabel}?`
              : `You have unsaved changes in the current screenplay. Save before ${actionLabel}?`}
          </p>
        </div>
        <div className="modal-footer" style={{ justifyContent: "space-between" }}>
          <button
            className="btn danger-active"
            onClick={onDiscardAndContinue}
          >
            {language === "it" ? "Scarta modifiche" : "Discard Changes"}
          </button>
          <div style={{ display: "flex", gap: 8 }}>
            <button className="btn" onClick={onCancel}>
              {t(language, "cancel")}
            </button>
            <button className="btn primary" onClick={onSaveAndContinue}>
              {language === "it" ? "Salva e continua" : "Save & Continue"}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};

export interface AppUpdateInfo {
  available: boolean;
  currentVersion: string;
  version?: string | null;
  date?: string | null;
  body?: string | null;
}

export interface UpdateProgressEvent {
  phase: "downloading" | "installing";
  downloaded: number;
  total?: number | null;
}

export const UpdateModal: React.FC<{
  language: UiLanguage;
  checking: boolean;
  updateInfo: AppUpdateInfo | null;
  error: string | null;
  hasUnsavedChanges: boolean;
  installing: boolean;
  progress: UpdateProgressEvent | null;
  onCheckAgain: () => void;
  onInstall: () => void;
  onClose: () => void;
}> = ({
  language,
  checking,
  updateInfo,
  error,
  hasUnsavedChanges,
  installing,
  progress,
  onCheckAgain,
  onInstall,
  onClose,
}) => {
  const isIt = language === "it";
  const formatMb = (bytes: number) => `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  const pct =
    progress && progress.total && progress.total > 0
      ? Math.min(100, Math.round((progress.downloaded / progress.total) * 100))
      : null;
  const formattedDate = updateInfo?.date ? updateInfo.date.slice(0, 10) : null;

  return (
    <div
      className="modal-backdrop"
      onClick={() => {
        if (!installing) onClose();
      }}
    >
      <div className="modal" style={{ width: 520 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <h2>{isIt ? "Aggiornamenti di Screenplay" : "Screenplay Updates"}</h2>
          {!installing && (
            <button className="btn" onClick={onClose}>
              {t(language, "close")}
            </button>
          )}
        </div>

        <div className="modal-body" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          {checking && (
            <div style={{ color: "var(--text-muted)", fontSize: 13 }}>
              {isIt
                ? "Controllo aggiornamenti su GitHub Releases..."
                : "Checking GitHub Releases for updates..."}
            </div>
          )}

          {!checking && error && (
            <div
              style={{
                padding: "10px 12px",
                borderRadius: 6,
                border: "1px solid var(--danger)",
                background: "rgba(239, 68, 68, 0.08)",
                color: "var(--text-main)",
                fontSize: 12,
                lineHeight: 1.5,
              }}
            >
              <div style={{ fontWeight: 600, marginBottom: 4 }}>
                {isIt
                  ? "Impossibile verificare gli aggiornamenti"
                  : "Unable to check for updates"}
              </div>
              <div style={{ color: "var(--text-muted)", wordBreak: "break-word" }}>{error}</div>
            </div>
          )}

          {!checking && !error && updateInfo && !updateInfo.available && (
            <div style={{ fontSize: 13, lineHeight: 1.6, color: "var(--text-main)" }}>
              {isIt
                ? `Screenplay v${updateInfo.currentVersion} è già aggiornato all'ultima versione disponibile.`
                : `Screenplay v${updateInfo.currentVersion} is up to date.`}
            </div>
          )}

          {!checking && updateInfo && updateInfo.available && (
            <>
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  padding: "10px 12px",
                  borderRadius: 6,
                  border: "1px solid var(--border)",
                  background: "var(--bg-elevated)",
                }}
              >
                <div>
                  <div style={{ fontWeight: 700, fontSize: 14, color: "var(--text-main)" }}>
                    {isIt
                      ? `Nuova versione disponibile: v${updateInfo.version}`
                      : `New version available: v${updateInfo.version}`}
                  </div>
                  <div style={{ fontSize: 12, color: "var(--text-muted)", marginTop: 2 }}>
                    {isIt
                      ? `Versione installata: v${updateInfo.currentVersion}`
                      : `Installed version: v${updateInfo.currentVersion}`}
                    {formattedDate ? ` · ${formattedDate}` : ""}
                  </div>
                </div>
              </div>

              {updateInfo.body && updateInfo.body.trim().length > 0 && (
                <div
                  style={{
                    maxHeight: 200,
                    overflowY: "auto",
                    padding: "10px 12px",
                    borderRadius: 6,
                    border: "1px solid var(--border)",
                    background: "var(--bg-surface)",
                    fontSize: 12,
                    lineHeight: 1.55,
                    whiteSpace: "pre-wrap",
                    color: "var(--text-main)",
                  }}
                >
                  {updateInfo.body}
                </div>
              )}

              {hasUnsavedChanges && !installing && (
                <div
                  style={{
                    padding: "8px 10px",
                    borderRadius: 6,
                    border: "1px solid var(--accent)",
                    background: "rgba(212, 148, 40, 0.12)",
                    fontSize: 12,
                    lineHeight: 1.45,
                    color: "var(--text-main)",
                  }}
                >
                  {isIt
                    ? "Attenzione: hai modifiche non salvate in una o più schede. Salva prima di avviare l'aggiornamento perché l'app verrà riavviata."
                    : "Heads up: you have unsaved changes in one or more tabs. Save before installing because Screenplay will restart."}
                </div>
              )}

              {installing && (
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      fontSize: 12,
                      color: "var(--text-muted)",
                    }}
                  >
                    <span>
                      {progress?.phase === "installing"
                        ? isIt
                          ? "Installazione e riavvio in corso..."
                          : "Installing & restarting..."
                        : isIt
                        ? "Download aggiornamento in corso..."
                        : "Downloading update..."}
                    </span>
                    <span>
                      {progress?.phase === "downloading"
                        ? progress.total
                          ? `${formatMb(progress.downloaded)} / ${formatMb(progress.total)} (${pct}%)`
                          : formatMb(progress.downloaded)
                        : ""}
                    </span>
                  </div>
                  <div
                    style={{
                      height: 7,
                      borderRadius: 99,
                      background: "var(--border)",
                      overflow: "hidden",
                    }}
                  >
                    <div
                      style={{
                        height: "100%",
                        width:
                          progress?.phase === "installing"
                            ? "100%"
                            : `${pct ?? 35}%`,
                        background: "var(--accent)",
                        transition: "width 140ms ease",
                      }}
                    />
                  </div>
                </div>
              )}
            </>
          )}
        </div>

        <div className="modal-footer" style={{ justifyContent: "space-between" }}>
          <button className="btn" disabled={checking || installing} onClick={onCheckAgain}>
            {isIt ? "Ricontrolla" : "Check Again"}
          </button>
          <div style={{ display: "flex", gap: 8 }}>
            {!installing && (
              <button className="btn" onClick={onClose}>
                {updateInfo?.available
                  ? isIt
                    ? "Più tardi"
                    : "Later"
                  : t(language, "close")}
              </button>
            )}
            {updateInfo?.available && (
              <button className="btn primary" disabled={installing} onClick={onInstall}>
                {installing
                  ? isIt
                    ? "Aggiornamento..."
                    : "Updating..."
                  : isIt
                  ? "Scarica e riavvia"
                  : "Download & Restart"}
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};

