import { useState } from "react";
import { FilePickerField, formatCount, GITHUB_SOURCE_HINT, githubSourceError, modMonogram, send, type StoreModItem } from "./App";

export interface DevPendingUpload {
  id: string;
  name: string;
  version: string;
  description: string;
  file: string;
  size: number;
  thumbnailUrl: string | null;
  submittedAt: string;
  updatesModId: string | null;
}

export interface DevRejectedUpload {
  id: string;
  name: string;
  version: string;
  file: string;
  author: string;
  submittedAt: string;
  rejectedAt: string;
  reason: string;
  status: "rejected";
  updatesModId: string | null;
}

export interface DevAccount {
  devId: string;
  name: string;
  totalDownloads: number;
  mods: (StoreModItem & { downloads: number; discordUsername?: string | null; needsGithubSource?: boolean })[];
  pending: DevPendingUpload[];
  rejected?: DevRejectedUpload[];
}

interface Props {
  isNative: boolean;
  signedIn: boolean;
  loading: boolean;
  busy: boolean;
  error: string | null;
  account: DevAccount | null;
  tokenShown: string | null;
  thumbPath: string;
  setThumbPath: (p: string) => void;
  onUploadNew: () => void;
  onUploadVersion: (m: StoreModItem) => void;
  copyText: (key: string, text: string) => void;
  copiedKey: string | null;
}

function authorName(a: StoreModItem["author"]): string {
  return typeof a === "string" ? a : a?.name || "";
}

export const GITHUB_SOURCE_REQUIRED_NOTICE =
  "Add a GitHub source link: it's required for your next update. Players use it to read the code and send pull requests.";

function timeAgo(iso: string): string {
  const t = Date.parse(iso);
  if (!t) return "";
  const s = Math.max(0, (Date.now() - t) / 1000);
  if (s < 3600) return `${Math.max(1, Math.round(s / 60))} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  return `${Math.round(s / 86400)} d ago`;
}

export function MyMods(p: Props) {
  const [tokenInput, setTokenInput] = useState("");
  const [editId, setEditId] = useState<string | null>(null);
  const [fName, setFName] = useState("");
  const [fDesc, setFDesc] = useState("");
  const [fAuthor, setFAuthor] = useState("");
  const [fSource, setFSource] = useState("");
  const [fLicense, setFLicense] = useState("");

  const editing = p.account?.mods.find((m) => m.id === editId) ?? null;
  const openEdit = (m: StoreModItem, focusSource = false) => {
    setEditId(m.id);
    setFName(m.name);
    setFDesc(m.description);
    setFAuthor(authorName(m.author));
    setFSource(m.source || "");
    setFLicense(m.license || "");
    p.setThumbPath("");
    if (focusSource) window.setTimeout(() => document.getElementById("dev-source")?.focus(), 0);
  };
  const fSourceError = githubSourceError(fSource);
  const saveEdit = () => {
    if (!editing || !fName.trim() || !fDesc.trim() || fSourceError) return;
    send({
      type: "dev_edit",
      id: editing.id,
      name: fName.trim(),
      description: fDesc.trim(),
      author_name: fAuthor.trim(),
      source: fSource.trim(),
      license: fLicense.trim(),
      thumbnail_path: p.thumbPath.trim(),
    });
    setEditId(null);
  };

  const unauthorized = Boolean(p.error && p.error.startsWith("unauthorized"));

  if (!p.signedIn) {
    return (
      <div className="view guide-view">
        <div className="view-header">
          <div>
            <h2>My Mods</h2>
            <p className="view-sub">Manage the mods you publish on the VIper Marketplace: edit listings, swap thumbnails, ship new versions and watch downloads.</p>
          </div>
        </div>
        <section className="card dev-signin-card">
          <h3>New here?</h3>
          <p className="guide-text">
            Upload your first mod. This launcher remembers you as its developer, so the mod and its downloads show
            up here.
          </p>
          <button type="button" className="btn-play btn-sm" onClick={p.onUploadNew}>
            Upload a Mod
          </button>
        </section>
        <section className="card dev-signin-card">
          <h3>Already a developer?</h3>
          <p className="guide-text">
            Paste your developer token: it starts with <code>vpr_</code>. Find it in My Mods on your other PC
            (Show token), or ask a moderator for one for a mod you already published.
          </p>
          {p.error && <div className="card status-card error"><p className="status-primary">{p.error}</p></div>}
          <div className="dev-token-row">
            <input
              className="modal-input mono"
              type="password"
              placeholder="vpr_..."
              value={tokenInput}
              onChange={(e) => setTokenInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && tokenInput.trim()) send({ type: "dev_sign_in", token: tokenInput.trim() });
              }}
            />
            <button
              type="button"
              className="btn-secondary"
              disabled={!tokenInput.trim()}
              onClick={() => send({ type: "dev_sign_in", token: tokenInput.trim() })}
            >
              Sign In
            </button>
          </div>
        </section>
      </div>
    );
  }

  const a = p.account;
  const rejected = a?.rejected ?? [];
  return (
    <div className="view marketplace-view">
      <div className="view-header">
        <div>
          <h2>My Mods</h2>
          <p className="view-sub">
            {a ? (
              <>
                Signed in as <strong>{a.name}</strong> · {a.mods.length} live · {a.pending.length} in review
                {rejected.length > 0 ? ` · ${rejected.length} rejected` : ""} ·{" "}
                <strong>{a.totalDownloads.toLocaleString("en-US")}</strong> total downloads
              </>
            ) : p.loading ? (
              "Loading your mods..."
            ) : (
              "Your developer account"
            )}
          </p>
        </div>
        <div className="view-actions">
          <button type="button" className="btn-secondary" onClick={p.onUploadNew}>
            Upload New Mod
          </button>
          <button type="button" className="btn-ghost" disabled={p.loading} onClick={() => send({ type: "dev_refresh" })}>
            {p.loading ? "Refreshing..." : "Refresh"}
          </button>
        </div>
      </div>

      {p.error && (
        <div className="card status-card error">
          <p className="status-primary">{unauthorized ? "This developer token is no longer valid" : "Could not load My Mods"}</p>
          <p className="status-secondary">{p.error}</p>
          {unauthorized && (
            <button type="button" className="btn-ghost btn-sm" onClick={() => send({ type: "dev_sign_out" })}>
              Sign out
            </button>
          )}
        </div>
      )}

      {a && a.mods.length === 0 && a.pending.length === 0 && rejected.length === 0 && (
        <div className="empty-state">No mods yet. Upload one and it shows here while it is reviewed.</div>
      )}

      {a && a.mods.length > 0 && (
        <>
          <div className="nav-section-label dev-section-label">Live on the Marketplace</div>
          <div className="mod-grid">
            {a.mods.map((m) => (
              <article key={m.id} className="mod-poster-card" onClick={() => openEdit(m)}>
                <div className="mod-poster-media">
                  {m.thumbnailUrl ? (
                    <img src={m.thumbnailUrl} alt={`${m.name} thumbnail`} loading="lazy" />
                  ) : (
                    <div className="mod-thumb-fallback">
                      <span className="mod-thumb-monogram">{modMonogram(m.name)}</span>
                    </div>
                  )}
                  <div className="mod-poster-top">
                    <span className="installed-pill">v{m.version}</span>
                  </div>
                  <span className="dl-badge" title={`${m.downloads.toLocaleString("en-US")} downloads`}>
                    <DownloadIcon />
                    {formatCount(m.downloads)}
                  </span>
                  <div className="mod-poster-scrim" />
                </div>
                <div className="mod-poster-footer">
                  <div className="mod-poster-title-wrap">
                    <h3>{m.name}</h3>
                    <span className="mod-poster-author">Click to edit</span>
                  </div>
                </div>
                {m.needsGithubSource && (
                  <div className="dev-source-banner" role="alert" onClick={(e) => e.stopPropagation()}>
                    <span>{GITHUB_SOURCE_REQUIRED_NOTICE}</span>
                    <button type="button" className="btn-play btn-sm" onClick={() => openEdit(m, true)}>
                      Add GitHub link
                    </button>
                  </div>
                )}
              </article>
            ))}
          </div>
        </>
      )}

      {a && a.pending.length > 0 && (
        <>
          <div className="nav-section-label dev-section-label">In review</div>
          <div className="dev-pending-list">
            {a.pending.map((s) => {
              const target = s.updatesModId ? a.mods.find((m) => m.id === s.updatesModId) : null;
              return (
                <div key={s.id} className="card dev-pending-row">
                  <div className="dev-pending-thumb">
                    {s.thumbnailUrl ? <img src={s.thumbnailUrl} alt="" /> : <span>{modMonogram(s.name)}</span>}
                  </div>
                  <div className="dev-pending-main">
                    <strong>{s.name}</strong> <span className="mono">v{s.version}</span>
                    <div className="mod-meta">
                      <span>{target ? `New version of ${target.name}` : "New mod"}</span>
                      <span>·</span>
                      <span>uploaded {timeAgo(s.submittedAt)}</span>
                      <span>·</span>
                      <span>waiting for a moderator</span>
                    </div>
                  </div>
                  <button
                    type="button"
                    className="btn-ghost btn-danger btn-sm"
                    disabled={p.busy}
                    onClick={() => {
                      if (window.confirm(`Withdraw ${s.name} v${s.version}? Its upload is deleted.`)) {
                        send({ type: "dev_withdraw", id: s.id });
                      }
                    }}
                  >
                    Withdraw
                  </button>
                </div>
              );
            })}
          </div>
        </>
      )}

      {a && rejected.length > 0 && (
        <>
          <div className="nav-section-label dev-section-label">Rejected</div>
          <div className="dev-pending-list">
            {rejected.map((r) => {
              const target = r.updatesModId ? a.mods.find((m) => m.id === r.updatesModId) : null;
              return (
                <div key={r.id} className="card dev-pending-row dev-rejected-row">
                  <div className="dev-pending-thumb">
                    <span>{modMonogram(r.name)}</span>
                  </div>
                  <div className="dev-pending-main">
                    <div className="dev-rejected-head">
                      <strong>{r.name}</strong>
                      {r.version && <span className="mono">v{r.version}</span>}
                      <span className="dev-rejected-badge">Rejected</span>
                    </div>
                    <div className="mod-meta">
                      <span>{target ? `Update for ${target.name}` : "New mod"}</span>
                      {r.rejectedAt && (
                        <>
                          <span>·</span>
                          <span>rejected {timeAgo(r.rejectedAt)}</span>
                        </>
                      )}
                    </div>
                    <p className="dev-rejected-note">
                      {r.reason?.trim() ? r.reason : "Rejected by a moderator (no note provided)."}
                    </p>
                  </div>
                  <button
                    type="button"
                    className="btn-ghost btn-sm"
                    disabled={p.busy}
                    onClick={() => send({ type: "dev_dismiss_rejected", id: r.id })}
                  >
                    Dismiss
                  </button>
                </div>
              );
            })}
          </div>
        </>
      )}

      <section className="card dev-token-card">
        <div>
          <strong>Developer token</strong>
          <p className="guide-text">
            Kept for this user on this PC (in Windows Credential Manager, on Windows). Paste it into My Mods on
            another PC to manage your mods there. Anyone with it can edit your listings: keep it private.
          </p>
          {p.tokenShown && <code className="dev-token-value">{p.tokenShown}</code>}
        </div>
        <div className="view-actions">
          {p.tokenShown ? (
            <>
              <button type="button" className="btn-secondary btn-sm" onClick={() => p.copyText("dev-token", p.tokenShown || "")}>
                {p.copiedKey === "dev-token" ? "Copied" : "Copy"}
              </button>
              <button type="button" className="btn-ghost btn-sm" onClick={() => send({ type: "dev_show_token", show: false })}>
                Hide
              </button>
            </>
          ) : (
            <button type="button" className="btn-ghost btn-sm" onClick={() => send({ type: "dev_show_token", show: true })}>
              Show token
            </button>
          )}
          <button
            type="button"
            className="btn-ghost btn-danger btn-sm"
            onClick={() => {
              if (window.confirm("Sign out of My Mods on this PC? Copy your token first if you have no other copy.")) {
                send({ type: "dev_sign_out" });
              }
            }}
          >
            Sign out
          </button>
        </div>
      </section>

      {editing && (
        <div className="modal-backdrop" onClick={() => setEditId(null)}>
          <div className="modal-card mod-inspect-modal dev-edit-modal" onClick={(e) => e.stopPropagation()}>
            <div className="mod-inspect-body">
            <div className="mod-inspect-head">
              <div>
                <h3>Edit {editing.name}</h3>
                <div className="mod-meta">
                  <span>v{editing.version}</span>
                  <span>·</span>
                  <span>{editing.downloads.toLocaleString("en-US")} downloads</span>
                  <span>·</span>
                  <span>text and thumbnail go live at once</span>
                </div>
              </div>
            </div>
            {editing.needsGithubSource && (
              <div className="dev-source-banner in-modal" role="alert">
                <span>{GITHUB_SOURCE_REQUIRED_NOTICE} Paste your public repo link below and save.</span>
              </div>
            )}
            <div className="upload-grid">
              <div className="modal-field">
                <label htmlFor="dev-name">Name *</label>
                <input id="dev-name" className="modal-input" value={fName} onChange={(e) => setFName(e.target.value)} />
              </div>
              <div className="modal-field">
                <label htmlFor="dev-author">Author name</label>
                <input id="dev-author" className="modal-input" value={fAuthor} onChange={(e) => setFAuthor(e.target.value)} />
              </div>
              <div className="modal-field full">
                <label htmlFor="dev-desc">Description *</label>
                <textarea
                  id="dev-desc"
                  className="modal-input"
                  rows={3}
                  maxLength={600}
                  value={fDesc}
                  onChange={(e) => setFDesc(e.target.value)}
                />
              </div>
              <div className="modal-field">
                <label htmlFor="dev-source">GitHub Source Repo *</label>
                <input
                  id="dev-source"
                  className="modal-input"
                  type="url"
                  required
                  placeholder="https://github.com/owner/repo"
                  autoComplete="off"
                  spellCheck={false}
                  aria-invalid={Boolean(fSourceError)}
                  value={fSource}
                  onChange={(e) => setFSource(e.target.value)}
                />
                {fSourceError ? (
                  <span className="field-error">{fSourceError}</span>
                ) : (
                  <span className="field-hint">{GITHUB_SOURCE_HINT}</span>
                )}
              </div>
              <div className="modal-field">
                <label htmlFor="dev-license">License</label>
                <input id="dev-license" className="modal-input" value={fLicense} onChange={(e) => setFLicense(e.target.value)} />
              </div>
              <div className="modal-field full">
                <FilePickerField
                  label="New thumbnail (optional)"
                  target="dev_thumb"
                  accept=".png,.jpg,.jpeg,.webp"
                  emptyLabel="Keep the current thumbnail"
                  hint="PNG, JPG or WebP, 4:3 looks best, up to 4 MB."
                  value={p.thumbPath}
                  isNative={p.isNative}
                  onChange={p.setThumbPath}
                />
              </div>
            </div>
            </div>
            <div className="modal-actions">
              <button
                type="button"
                className="btn-ghost"
                onClick={() => {
                  setEditId(null);
                  p.onUploadVersion(editing);
                }}
              >
                Upload New Version...
              </button>
              <span style={{ flex: 1 }} />
              <button type="button" className="btn-ghost" onClick={() => setEditId(null)}>
                Cancel
              </button>
              <button
                type="button"
                className="btn-play btn-sm"
                disabled={p.busy || !fName.trim() || !fDesc.trim() || Boolean(fSourceError)}
                onClick={saveEdit}
              >
                {p.busy ? "Saving..." : "Save"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

export function DownloadIcon() {
  return (
    <svg viewBox="0 0 16 16" width="12" height="12" fill="none" aria-hidden="true">
      <path
        d="M8 2.5V10M8 10L5 7M8 10L11 7M3 13H13"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
