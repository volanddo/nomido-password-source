import { useEffect, useMemo, useState, type ChangeEvent, type FormEvent, type ReactNode } from "react";
import { generateTotp, type TotpCode } from "../crypto/totp";
import type { PersistentMismatch } from "../services/versionManager";
import {
  CIPHER_TYPE_CARD,
  CIPHER_TYPE_IDENTITY,
  CIPHER_TYPE_LOGIN,
  CIPHER_TYPE_SECURE_NOTE,
  FIELD_TYPE_HIDDEN,
  type CipherType,
  type DecryptedCipher,
  type DecryptedFolder,
  type VaultAppState,
} from "../types/vault";

function BrandHeader() {
  return (
    <div className="np-brand">
      <span className="np-brand-mark" aria-hidden="true">N</span>
      <span>Nomidocloud Password</span>
    </div>
  );
}

function KvRow({ label, value, mono, actions }: { label: string; value: ReactNode; mono?: boolean; actions?: ReactNode }) {
  return (
    <div className="np-kv-row">
      <div>
        <div className="np-kv-label">{label}</div>
        <div className={mono ? "np-kv-value np-mono" : "np-kv-value"}>{value}</div>
      </div>
      {actions}
    </div>
  );
}

function cipherTypeLabel(type: CipherType): string {
  switch (type) {
    case CIPHER_TYPE_LOGIN: return "Login";
    case CIPHER_TYPE_SECURE_NOTE: return "Secure Note";
    case CIPHER_TYPE_CARD: return "Card";
    case CIPHER_TYPE_IDENTITY: return "Identity";
  }
}

function cipherSubtitle(cipher: DecryptedCipher): string {
  if (cipher.decryptionError) return "Decryption failed";
  if (cipher.type === CIPHER_TYPE_LOGIN) return cipher.login?.username || cipher.login?.uris[0]?.uri || "Login";
  if (cipher.type === CIPHER_TYPE_CARD) return cipher.card?.brand || cipher.card?.cardholderName || "Card";
  if (cipher.type === CIPHER_TYPE_IDENTITY) return cipher.identity?.email || cipher.identity?.company || "Identity";
  return "Secure Note";
}

export function VersionMismatchOverlay({ mismatch }: { mismatch: PersistentMismatch }) {
  return (
    <div className="np-version-overlay" role="alertdialog" aria-modal="true" aria-labelledby="np-version-mismatch-title" data-testid="version-mismatch-overlay">
      <div className="np-card">
        <BrandHeader />
        <h2 id="np-version-mismatch-title" className="np-title">Web app update required</h2>
        <p className="np-subtitle">
          A persistent version mismatch was detected between this browser tab (<code className="np-mono">{mismatch.clientBuildId}</code>) and the server (<code className="np-mono">{mismatch.serverBuildId}</code>).
        </p>
        <div className="np-row">
          <button type="button" className="np-btn np-btn-primary" onClick={() => window.location.reload()}>Reload app</button>
          <a className="np-btn np-btn-secondary" href={mismatch.statusPageUrl} target="_blank" rel="noopener noreferrer">Home status on Portal</a>
        </div>
      </div>
    </div>
  );
}

export function LoadingView({ message }: { message: string }) {
  return (
    <main className="np-shell-center">
      <section className="np-card" aria-busy="true">
        <BrandHeader />
        <h1 className="np-title">Opening vault</h1>
        <p className="np-subtitle">{message}</p>
      </section>
    </main>
  );
}

export interface AuthViewProps {
  state: Extract<VaultAppState, { kind: "auth" }>;
  busy: boolean;
  error: string | null;
  onRetrySession: () => void;
  onLanLogin: (email: string, masterPassword: string, twoFactorCode: string) => Promise<void>;
}

export function AuthView({ state, busy, error, onRetrySession, onLanLogin }: AuthViewProps) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [twoFactorCode, setTwoFactorCode] = useState("");

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    await onLanLogin(email, password, twoFactorCode);
  };

  return (
    <main className="np-shell-center">
      <section className="np-card">
        <BrandHeader />
        <h1 className="np-title">{state.reason === "home_stopped" ? "Home server stopped" : "Sign in to your vault"}</h1>
        <p className="np-subtitle">{state.message}</p>
        {error && <div className="np-alert np-alert-error" role="alert">{error}</div>}
        <div className="np-row">
          <a className="np-btn np-btn-primary" href={state.portalUrl} rel="noopener noreferrer">
            {state.reason === "home_stopped" ? "Manage Home on Nomidocloud Portal" : "Sign in via Nomidocloud Portal"}
          </a>
          <button type="button" className="np-btn np-btn-secondary" onClick={onRetrySession} disabled={busy}>Retry session</button>
        </div>
        {state.lanAllowed && (
          <>
            <div className="np-divider">or sign in on LAN</div>
            <form className="np-form" onSubmit={(e) => void handleSubmit(e)}>
              <div className="np-field">
                <label className="np-label" htmlFor="lan-email">Email</label>
                <input id="lan-email" type="email" required autoComplete="email" className="np-input" value={email} disabled={busy} onChange={(e) => setEmail(e.target.value)} />
              </div>
              <div className="np-field">
                <label className="np-label" htmlFor="lan-master-password">Master password</label>
                <input id="lan-master-password" type="password" required autoComplete="current-password" className="np-input" value={password} disabled={busy} onChange={(e) => setPassword(e.target.value)} />
              </div>
              <div className="np-field">
                <label className="np-label" htmlFor="lan-two-factor">2FA code (if enabled)</label>
                <input id="lan-two-factor" type="text" inputMode="numeric" className="np-input np-mono" value={twoFactorCode} disabled={busy} onChange={(e) => setTwoFactorCode(e.target.value)} placeholder="Optional 6-digit code" />
              </div>
              <button type="submit" className="np-btn np-btn-primary" disabled={busy}>{busy ? "Signing in..." : "Sign in locally"}</button>
            </form>
          </>
        )}
      </section>
    </main>
  );
}

export interface CreateMasterPasswordViewProps {
  email: string;
  busy: boolean;
  error: string | null;
  onCreateMasterPassword: (password: string, hint: string) => Promise<void>;
  onSignOut: () => void;
}

export function CreateMasterPasswordView({ email, busy, error, onCreateMasterPassword, onSignOut }: CreateMasterPasswordViewProps) {
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [hint, setHint] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (password.length < 8) {
      setLocalError("Master password must be at least 8 characters.");
      return;
    }
    if (password !== confirm) {
      setLocalError("Master passwords do not match.");
      return;
    }
    setLocalError(null);
    await onCreateMasterPassword(password, hint);
  };

  return (
    <main className="np-shell-center">
      <section className="np-card">
        <BrandHeader />
        <h1 className="np-title">Create your master password</h1>
        <p className="np-subtitle">Set up zero-knowledge encryption for <strong>{email}</strong>. Your master password never leaves this browser.</p>
        {(localError || error) && <div className="np-alert np-alert-error" role="alert">{localError ?? error}</div>}
        <form className="np-form" onSubmit={(e) => void handleSubmit(e)}>
          <div className="np-field">
            <label className="np-label" htmlFor="setup-master-password">Master password</label>
            <input id="setup-master-password" type="password" required autoComplete="new-password" className="np-input" value={password} disabled={busy} onChange={(e) => setPassword(e.target.value)} />
          </div>
          <div className="np-field">
            <label className="np-label" htmlFor="setup-confirm-password">Confirm master password</label>
            <input id="setup-confirm-password" type="password" required autoComplete="new-password" className="np-input" value={confirm} disabled={busy} onChange={(e) => setConfirm(e.target.value)} />
          </div>
          <div className="np-field">
            <label className="np-label" htmlFor="setup-hint">Password hint (optional)</label>
            <input id="setup-hint" type="text" className="np-input" value={hint} disabled={busy} onChange={(e) => setHint(e.target.value)} />
          </div>
          <div className="np-row">
            <button type="submit" className="np-btn np-btn-primary" disabled={busy}>{busy ? "Initializing keys..." : "Create master password"}</button>
            <button type="button" className="np-btn np-btn-ghost" onClick={onSignOut} disabled={busy}>Sign out</button>
          </div>
        </form>
      </section>
    </main>
  );
}

export interface LockedViewProps {
  email: string;
  busy: boolean;
  error: string | null;
  onUnlock: (password: string) => Promise<void>;
  onSignOut: () => void;
}

export function LockedView({ email, busy, error, onUnlock, onSignOut }: LockedViewProps) {
  const [password, setPassword] = useState("");
  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    await onUnlock(password);
  };

  return (
    <main className="np-shell-center">
      <section className="np-card">
        <BrandHeader />
        <h1 className="np-title">Vault locked</h1>
        <p className="np-subtitle">Enter your master password to decrypt items for <strong>{email}</strong>.</p>
        {error && <div className="np-alert np-alert-error" role="alert">{error}</div>}
        <form className="np-form" onSubmit={(e) => void handleSubmit(e)}>
          <div className="np-field">
            <label className="np-label" htmlFor="unlock-master-password">Master password</label>
            <input id="unlock-master-password" type="password" required autoComplete="current-password" className="np-input" value={password} disabled={busy} onChange={(e) => setPassword(e.target.value)} />
          </div>
          <div className="np-row">
            <button type="submit" className="np-btn np-btn-primary" disabled={busy}>{busy ? "Decrypting..." : "Unlock vault"}</button>
            <button type="button" className="np-btn np-btn-ghost" onClick={onSignOut} disabled={busy}>Sign out</button>
          </div>
        </form>
      </section>
    </main>
  );
}

export interface UnlockedVaultViewProps {
  email: string;
  ciphers: DecryptedCipher[];
  folders: DecryptedFolder[];
  storageReadOnlyMessage: string | null;
  busy: boolean;
  actionError: string | null;
  onDismissReadOnly: () => void;
  onDismissError: () => void;
  onOpenNewCipher: (defaultFolderId: string | null) => void;
  onOpenEditCipher: (cipher: DecryptedCipher) => void;
  onDeleteCipher: (cipherId: string) => Promise<void>;
  onCreateFolder: (name: string) => Promise<void>;
  onUploadAttachment: (cipherId: string, file: File) => Promise<void>;
  onDownloadAttachment: (cipher: DecryptedCipher, attachmentId: string) => Promise<void>;
  onDeleteAttachment: (cipherId: string, attachmentId: string) => Promise<void>;
  onLock: () => void;
  onSignOut: () => void;
}

export function UnlockedVaultView({
  email,
  ciphers,
  folders,
  storageReadOnlyMessage,
  busy,
  actionError,
  onDismissReadOnly,
  onDismissError,
  onOpenNewCipher,
  onOpenEditCipher,
  onDeleteCipher,
  onCreateFolder,
  onUploadAttachment,
  onDownloadAttachment,
  onDeleteAttachment,
  onLock,
  onSignOut,
}: UnlockedVaultViewProps) {
  const [filter, setFilter] = useState<"all" | "favorites" | string>("all");
  const [search, setSearch] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(ciphers[0]?.id ?? null);
  const [newFolderName, setNewFolderName] = useState("");
  const [revealSecret, setRevealSecret] = useState(false);
  const [copyStatus, setCopyStatus] = useState<string | null>(null);
  const [totpCode, setTotpCode] = useState<TotpCode | null>(null);

  const visibleCiphers = useMemo(() => {
    const q = search.trim().toLowerCase();
    return ciphers.filter((cipher) => {
      if (filter === "favorites" && !cipher.favorite) return false;
      if (filter !== "all" && filter !== "favorites" && cipher.folderId !== filter) return false;
      if (!q) return true;
      const haystack = [cipher.name, cipher.notes, cipher.login?.username ?? "", cipher.login?.uris.map((u) => u.uri).join(" ") ?? ""].join(" ").toLowerCase();
      return haystack.includes(q);
    });
  }, [ciphers, filter, search]);

  const selectedCipher = visibleCiphers.find((c) => c.id === selectedId) ?? visibleCiphers[0] ?? null;

  useEffect(() => {
    setRevealSecret(false);
  }, [selectedCipher?.id]);

  useEffect(() => {
    const totpSecret = selectedCipher?.login?.totp?.trim();
    if (!totpSecret) {
      setTotpCode(null);
      return;
    }
    let active = true;
    const refresh = () => {
      void generateTotp(totpSecret).then((next) => {
        if (active) setTotpCode(next);
      });
    };
    refresh();
    const timer = window.setInterval(refresh, 1000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [selectedCipher?.id, selectedCipher?.login?.totp]);

  const copyText = async (label: string, value: string) => {
    try {
      if (navigator.clipboard?.writeText) await navigator.clipboard.writeText(value);
      setCopyStatus(`Copied ${label}`);
    } catch {
      setCopyStatus(`Unable to copy ${label}`);
    }
  };

  const handleFolderSubmit = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = newFolderName.trim();
    if (!trimmed) return;
    await onCreateFolder(trimmed);
    setNewFolderName("");
  };

  const handleFileChange = async (cipherId: string, e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (file) await onUploadAttachment(cipherId, file);
  };

  const defaultFolderId = filter !== "all" && filter !== "favorites" ? filter : null;

  return (
    <div className="np-vault-shell">
      <header className="np-topbar">
        <BrandHeader />
        <div className="np-topbar-actions">
          <span className="np-user-pill">{email}</span>
          <button type="button" className="np-btn np-btn-primary np-btn-sm" onClick={() => onOpenNewCipher(defaultFolderId)} disabled={busy}>New item</button>
          <button type="button" className="np-btn np-btn-secondary np-btn-sm" onClick={onLock}>Lock vault</button>
          <button type="button" className="np-btn np-btn-ghost np-btn-sm" onClick={onSignOut}>Sign out</button>
        </div>
      </header>

      <div style={{ padding: "12px 20px 0" }}>
        {storageReadOnlyMessage && (
          <div className="np-alert np-alert-warning" role="alert" data-testid="storage-readonly-banner">
            <span><strong>STORAGE_READ_ONLY:</strong> {storageReadOnlyMessage}</span>
            <button type="button" className="np-btn np-btn-ghost np-btn-sm" onClick={onDismissReadOnly}>Dismiss</button>
          </div>
        )}
        {actionError && (
          <div className="np-alert np-alert-error" role="alert">
            <span>{actionError}</span>
            <button type="button" className="np-btn np-btn-ghost np-btn-sm" onClick={onDismissError} style={{ marginLeft: 10 }}>Dismiss</button>
          </div>
        )}
        {copyStatus && <div className="np-alert np-alert-success" role="status">{copyStatus}</div>}
      </div>

      <div className="np-vault-body">
        <aside className="np-sidebar" aria-label="Vault navigation">
          <div>
            <div className="np-nav-section-title">Vault</div>
            <div className="np-nav-list">
              <button type="button" className="np-nav-item" data-active={filter === "all"} onClick={() => setFilter("all")}>
                <span>All items</span><span>{ciphers.length}</span>
              </button>
              <button type="button" className="np-nav-item" data-active={filter === "favorites"} onClick={() => setFilter("favorites")}>
                <span>Favorites</span><span>{ciphers.filter((c) => c.favorite).length}</span>
              </button>
            </div>
          </div>

          <div>
            <div className="np-nav-section-title">Folders</div>
            <div className="np-nav-list">
              {folders.map((folder) => (
                <button key={folder.id} type="button" className="np-nav-item" data-active={filter === folder.id} onClick={() => setFilter(folder.id)}>
                  <span>{folder.name}</span><span>{ciphers.filter((c) => c.folderId === folder.id).length}</span>
                </button>
              ))}
            </div>
            <form className="np-row" style={{ marginTop: 10 }} onSubmit={(e) => void handleFolderSubmit(e)}>
              <input aria-label="New folder name" className="np-input" style={{ flex: 1, minWidth: 0 }} placeholder="New folder" value={newFolderName} disabled={busy} onChange={(e) => setNewFolderName(e.target.value)} />
              <button type="submit" className="np-btn np-btn-secondary np-btn-sm" disabled={busy}>Add</button>
            </form>
          </div>
        </aside>

        <section className="np-list-pane" aria-label="Vault items">
          <input aria-label="Search vault" className="np-input" type="search" placeholder="Search vault..." value={search} onChange={(e) => setSearch(e.target.value)} />
          {visibleCiphers.length === 0 ? (
            <div className="np-empty">No matching items.</div>
          ) : (
            <div className="np-cipher-list">
              {visibleCiphers.map((cipher) => (
                <button key={cipher.id} type="button" className="np-cipher-item" data-active={selectedCipher?.id === cipher.id} onClick={() => setSelectedId(cipher.id)}>
                  <div className="np-cipher-title-row">
                    <span>{cipher.name}</span>
                    {cipher.favorite && <span aria-label="Favorite">★</span>}
                  </div>
                  <div className="np-cipher-sub">{cipherSubtitle(cipher)}</div>
                </button>
              ))}
            </div>
          )}
        </section>

        <section className="np-detail-pane" aria-label="Item details">
          {!selectedCipher ? (
            <div className="np-empty">Select an item or create a new one.</div>
          ) : (
            <div className="np-detail-card">
              <div className="np-detail-header">
                <div>
                  <div className="np-kv-label">{cipherTypeLabel(selectedCipher.type)}</div>
                  <h2 style={{ margin: "4px 0 0" }}>{selectedCipher.name}</h2>
                </div>
                <div className="np-row">
                  <button type="button" className="np-btn np-btn-secondary np-btn-sm" onClick={() => onOpenEditCipher(selectedCipher)} disabled={busy || Boolean(selectedCipher.decryptionError)}>Edit</button>
                  <button type="button" className="np-btn np-btn-danger np-btn-sm" onClick={() => void onDeleteCipher(selectedCipher.id)} disabled={busy}>Delete</button>
                </div>
              </div>

              {selectedCipher.decryptionError && <div className="np-alert np-alert-error" role="alert">{selectedCipher.decryptionError}</div>}

              {selectedCipher.type === CIPHER_TYPE_LOGIN && selectedCipher.login && (
                <>
                  {selectedCipher.login.username && (
                    <KvRow label="Username" value={selectedCipher.login.username} actions={<button type="button" className="np-btn np-btn-secondary np-btn-sm" onClick={() => void copyText("username", selectedCipher.login?.username ?? "")}>Copy username</button>} />
                  )}
                  {selectedCipher.login.password && (
                    <KvRow
                      label="Password"
                      mono
                      value={revealSecret ? selectedCipher.login.password : "••••••••••••"}
                      actions={
                        <div className="np-row">
                          <button type="button" className="np-btn np-btn-ghost np-btn-sm" onClick={() => setRevealSecret((v) => !v)}>{revealSecret ? "Hide" : "Show"}</button>
                          <button type="button" className="np-btn np-btn-secondary np-btn-sm" onClick={() => void copyText("password", selectedCipher.login?.password ?? "")}>Copy password</button>
                        </div>
                      }
                    />
                  )}
                  {totpCode && (
                    <KvRow
                      label="Authenticator (TOTP)"
                      value={
                        <div className="np-totp-badge">
                          <span>{totpCode.code}</span>
                          <span style={{ fontSize: "0.8rem", color: "var(--np-text-muted)" }}>{totpCode.remaining}s</span>
                        </div>
                      }
                      actions={<button type="button" className="np-btn np-btn-secondary np-btn-sm" onClick={() => void copyText("TOTP", totpCode.code)}>Copy TOTP</button>}
                    />
                  )}
                  {selectedCipher.login.uris.map((entry, idx) => <KvRow key={idx} label="Website" value={entry.uri} />)}
                </>
              )}

              {selectedCipher.type === CIPHER_TYPE_CARD && selectedCipher.card && (
                <KvRow
                  label="Card"
                  value={<>{selectedCipher.card.brand} {selectedCipher.card.cardholderName} <span className="np-mono">{revealSecret ? selectedCipher.card.number : "••••"}</span></>}
                  actions={<button type="button" className="np-btn np-btn-ghost np-btn-sm" onClick={() => setRevealSecret((v) => !v)}>{revealSecret ? "Hide" : "Show"}</button>}
                />
              )}

              {selectedCipher.type === CIPHER_TYPE_IDENTITY && selectedCipher.identity && (
                <KvRow
                  label="Identity"
                  value={`${[selectedCipher.identity.firstName, selectedCipher.identity.lastName].filter(Boolean).join(" ")}${selectedCipher.identity.email ? ` (${selectedCipher.identity.email})` : ""}`}
                />
              )}

              {selectedCipher.notes && <KvRow label="Notes" value={<span style={{ whiteSpace: "pre-wrap" }}>{selectedCipher.notes}</span>} />}

              {selectedCipher.fields.map((field, idx) => (
                <KvRow key={idx} label={field.name || "Custom field"} mono value={field.type === FIELD_TYPE_HIDDEN && !revealSecret ? "••••••" : field.value} />
              ))}

              <div className="np-field">
                <div className="np-row" style={{ justifyContent: "space-between" }}>
                  <span className="np-label">Attachments</span>
                  <label className="np-btn np-btn-secondary np-btn-sm">
                    Upload attachment
                    <input aria-label="Upload attachment" type="file" style={{ display: "none" }} disabled={busy} onChange={(e) => void handleFileChange(selectedCipher.id, e)} />
                  </label>
                </div>
                {selectedCipher.attachments.length === 0 ? (
                  <div className="np-cipher-sub">No attachments</div>
                ) : (
                  selectedCipher.attachments.map((att) => (
                    <KvRow
                      key={att.id}
                      label={att.sizeName || `${att.size} B`}
                      value={att.fileName}
                      actions={
                        <div className="np-row">
                          <button type="button" className="np-btn np-btn-secondary np-btn-sm" disabled={busy} onClick={() => void onDownloadAttachment(selectedCipher, att.id)}>Download</button>
                          <button type="button" className="np-btn np-btn-danger np-btn-sm" disabled={busy} onClick={() => void onDeleteAttachment(selectedCipher.id, att.id)}>Delete</button>
                        </div>
                      }
                    />
                  ))
                )}
              </div>
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
