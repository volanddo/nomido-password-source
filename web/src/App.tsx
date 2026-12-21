import { useCallback, useEffect, useRef, useState } from "react";
import { CipherModal } from "./components/CipherModal";
import {
  AuthView,
  CreateMasterPasswordView,
  LoadingView,
  LockedView,
  UnlockedVaultView,
  VersionMismatchOverlay,
} from "./components/VaultViews";
import { resolveHomeStatusUrl } from "./config/env";
import {
  createSetPasswordKeys,
  decryptBytes,
  decryptCipherBytes,
  deriveMasterKey,
  deriveMasterPasswordHash,
  encryptBytes,
  encryptCipherBytes,
  encryptString,
  generateSymKey,
  stretchKey,
  symKeyFromBytes,
  unwrapOrgKeys,
  unwrapUserKey,
  type SymKey,
} from "./crypto/vaultCrypto";
import {
  StorageReadOnlyError,
  apiFetch,
  clearAuthTokens,
  createCipher,
  createFolder,
  deleteAttachment,
  deleteCipher,
  downloadAttachmentUrl,
  exchangeHubToken,
  fetchServerConfig,
  fetchSync,
  loginWithPassword,
  prelogin,
  setPassword,
  updateCipher,
  uploadAttachment,
  type ServerConfigResponse,
  type TokenResponse,
} from "./services/api";
import { startVersionCheck, stopVersionCheck, useVersionState } from "./services/versionManager";
import {
  decryptCipherItem,
  decryptFolderList,
  encryptCipherDraft,
  resolveCipherSymKey,
  resolvePreloginKdf,
  resolvePrivateKey,
  resolveSessionKdf,
  resolveWrappedUserKey,
  type CipherDraft,
  type DecryptedCipher,
  type HubAuthMode,
  type LockedVaultContext,
  type SyncResponsePayload,
  type VaultAppState,
} from "./types/vault";
import { probeAppOriginSession } from "./utils/appOrigin";

function isStorageReadOnlyError(err: unknown): err is StorageReadOnlyError {
  return (
    err instanceof StorageReadOnlyError ||
    (typeof err === "object" && err !== null && (err as { code?: unknown }).code === "STORAGE_READ_ONLY")
  );
}

function getErrorMessage(err: unknown): string {
  return err instanceof Error && err.message ? err.message : "Unexpected error";
}

async function readBlobBytes(blob: Blob): Promise<Uint8Array> {
  if (typeof blob.arrayBuffer === "function") {
    return new Uint8Array(await blob.arrayBuffer());
  }
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(new Uint8Array(reader.result as ArrayBuffer));
    reader.onerror = () => reject(reader.error ?? new Error("Failed to read file"));
    reader.readAsArrayBuffer(blob);
  });
}

export function App() {
  const versionState = useVersionState();
  const [state, setState] = useState<VaultAppState>({
    kind: "loading",
    message: "Checking Nomidocloud session...",
  });
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [modalTarget, setModalTarget] = useState<{
    cipher: DecryptedCipher | null;
    defaultFolderId: string | null;
  } | null>(null);

  const keysRef = useRef<{ userKey: SymKey | null; orgKeys: Map<string, SymKey> }>({
    userKey: null,
    orgKeys: new Map(),
  });
  const lockedContextRef = useRef<LockedVaultContext | null>(null);

  const wipeVaultMemory = useCallback(() => {
    keysRef.current = { userKey: null, orgKeys: new Map() };
    lockedContextRef.current = null;
  }, []);

  const unlockWithMasterKey = useCallback(async (context: LockedVaultContext, masterKey: Uint8Array) => {
    const stretched = await stretchKey(masterKey);
    const userKey = await unwrapUserKey(context.wrappedUserKey, stretched);
    const orgKeys = context.privateKey
      ? await unwrapOrgKeys(context.organizations, context.privateKey, userKey)
      : new Map<string, SymKey>();

    keysRef.current = { userKey, orgKeys };
    lockedContextRef.current = context;

    const [ciphers, folders] = await Promise.all([
      Promise.all(context.encryptedCiphers.map((c) => decryptCipherItem(c, userKey, orgKeys))),
      decryptFolderList(context.encryptedFolders, userKey),
    ]);
    setState({
      kind: "unlocked",
      email: context.email,
      profileId: context.profileId,
      ciphers,
      folders,
      storageReadOnlyMessage: null,
    });
  }, []);

  const applyAuthenticatedSync = useCallback(
    async (tokens: TokenResponse | null, sync: SyncResponsePayload, preDerivedMasterKey?: Uint8Array) => {
      const kdf = resolveSessionKdf(tokens, sync);
      const hasMasterPassword = tokens?.UserDecryptionOptions?.HasMasterPassword ?? Boolean(resolveWrappedUserKey(tokens, sync));
      const wrappedUserKey = resolveWrappedUserKey(tokens, sync);

      if (!hasMasterPassword || !wrappedUserKey) {
        setState({ kind: "create_master_password", email: sync.profile.email, profileId: sync.profile.id, kdf });
        return;
      }

      const context: LockedVaultContext = {
        email: sync.profile.email,
        profileId: sync.profile.id,
        kdf,
        wrappedUserKey,
        privateKey: resolvePrivateKey(tokens, sync),
        organizations: sync.profile.organizations ?? [],
        encryptedCiphers: sync.ciphers ?? [],
        encryptedFolders: sync.folders ?? [],
      };
      lockedContextRef.current = context;
      if (preDerivedMasterKey) {
        await unlockWithMasterKey(context, preDerivedMasterKey);
        return;
      }
      setState({ kind: "locked", context });
    },
    [unlockWithMasterKey],
  );

  const bootstrapSession = useCallback(async () => {
    setActionError(null);
    setState({ kind: "loading", message: "Checking Nomidocloud session..." });

    let config: ServerConfigResponse | null = null;
    try {
      config = await fetchServerConfig();
    } catch {
      config = null;
    }
    const hubAuthMode: HubAuthMode = config?.nomidocloud?.hubAuthMode ?? "hub_only";
    const lanAllowed = hubAuthMode === "hub_and_local" || hubAuthMode === "local_only";

    const probe = await probeAppOriginSession();
    if (probe.status === "authenticated") {
      try {
        const tokens = await exchangeHubToken(probe.session.token);
        const sync = await fetchSync<SyncResponsePayload>();
        await applyAuthenticatedSync(tokens, sync);
        return;
      } catch (err) {
        clearAuthTokens();
        wipeVaultMemory();
        setState({
          kind: "auth",
          reason: "error",
          message: getErrorMessage(err),
          homeId: probe.session.home_id,
          hubAuthMode,
          lanAllowed,
          portalUrl: resolveHomeStatusUrl(probe.session.home_id),
        });
        return;
      }
    }

    const reason =
      probe.status === "unauthenticated"
        ? "not_signed_in"
        : probe.code === "HOME_STOPPED"
          ? "home_stopped"
          : "error";

    setState({
      kind: "auth",
      reason,
      message: probe.message,
      homeId: probe.homeId,
      hubAuthMode,
      lanAllowed,
      portalUrl: resolveHomeStatusUrl(probe.homeId),
    });
  }, [applyAuthenticatedSync, wipeVaultMemory]);

  useEffect(() => {
    startVersionCheck();
    void bootstrapSession();
    return () => {
      stopVersionCheck();
    };
  }, [bootstrapSession]);

  const refreshUnlockedVault = useCallback(async () => {
    const userKey = keysRef.current.userKey;
    if (!userKey) return;
    const sync = await fetchSync<SyncResponsePayload>();
    if (keysRef.current.userKey !== userKey) return;
    const orgKeys = keysRef.current.orgKeys;
    const context: LockedVaultContext = {
      email: sync.profile.email,
      profileId: sync.profile.id,
      kdf: resolveSessionKdf(null, sync),
      wrappedUserKey: resolveWrappedUserKey(null, sync) ?? "",
      privateKey: resolvePrivateKey(null, sync),
      organizations: sync.profile.organizations ?? [],
      encryptedCiphers: sync.ciphers ?? [],
      encryptedFolders: sync.folders ?? [],
    };
    lockedContextRef.current = context;
    const [ciphers, folders] = await Promise.all([
      Promise.all(context.encryptedCiphers.map((c) => decryptCipherItem(c, userKey, orgKeys))),
      decryptFolderList(context.encryptedFolders, userKey),
    ]);
    if (keysRef.current.userKey !== userKey) return;
    setState((prev) => {
      if (prev.kind !== "unlocked") return prev;
      return {
        kind: "unlocked",
        email: sync.profile.email,
        profileId: sync.profile.id,
        ciphers,
        folders,
        storageReadOnlyMessage: prev.storageReadOnlyMessage,
      };
    });
  }, []);

  const handleLanLogin = async (email: string, masterPassword: string, twoFactorCode: string) => {
    setBusy(true);
    setActionError(null);
    try {
      const pre = await prelogin(email);
      const kdf = resolvePreloginKdf(pre);
      const masterKey = await deriveMasterKey(masterPassword, email, kdf);
      const passwordHash = await deriveMasterPasswordHash(masterKey, masterPassword);
      const trimmedCode = twoFactorCode.trim();
      const tokens = await loginWithPassword(
        email,
        passwordHash,
        trimmedCode ? { provider: 0, token: trimmedCode } : undefined,
      );
      const sync = await fetchSync<SyncResponsePayload>();
      await applyAuthenticatedSync(tokens, sync, masterKey);
    } catch (err) {
      clearAuthTokens();
      setActionError(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCreateMasterPassword = async (password: string, hint: string) => {
    if (state.kind !== "create_master_password") return;
    setBusy(true);
    setActionError(null);
    try {
      const masterKey = await deriveMasterKey(password, state.email, state.kdf);
      const masterPasswordHash = await deriveMasterPasswordHash(masterKey, password);
      const keys = await createSetPasswordKeys(masterKey);
      await setPassword({
        kdf: state.kdf.kdfType,
        kdfIterations: state.kdf.iterations,
        kdfMemory: state.kdf.memory ?? null,
        kdfParallelism: state.kdf.parallelism ?? null,
        key: keys.wrappedUserKey,
        keys: { publicKey: keys.publicKey, encryptedPrivateKey: keys.encryptedPrivateKey },
        masterPasswordHash,
        masterPasswordHint: hint.trim() || null,
      });
      const sync = await fetchSync<SyncResponsePayload>();
      await applyAuthenticatedSync(null, sync, masterKey);
    } catch (err) {
      setActionError(isStorageReadOnlyError(err) ? `STORAGE_READ_ONLY: ${err.message}` : getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleUnlock = async (masterPassword: string) => {
    if (state.kind !== "locked") return;
    setBusy(true);
    setActionError(null);
    try {
      const masterKey = await deriveMasterKey(masterPassword, state.context.email, state.context.kdf);
      await unlockWithMasterKey(state.context, masterKey);
    } catch {
      setActionError("Incorrect master password or vault decryption failed.");
    } finally {
      setBusy(false);
    }
  };

  const handleMutationError = (err: unknown) => {
    if (isStorageReadOnlyError(err)) {
      setModalTarget(null);
      setState((prev) => (prev.kind === "unlocked" ? { ...prev, storageReadOnlyMessage: err.message } : prev));
      return;
    }
    setActionError(getErrorMessage(err));
  };

  const handleSaveCipher = async (draft: CipherDraft) => {
    if (state.kind !== "unlocked" || !keysRef.current.userKey) return;
    const baseKey = draft.organizationId ? keysRef.current.orgKeys.get(draft.organizationId) ?? null : keysRef.current.userKey;
    if (!baseKey) {
      setActionError("Missing encryption key for target organization.");
      return;
    }
    setBusy(true);
    setActionError(null);
    try {
      const payload = await encryptCipherDraft(draft, state.profileId, baseKey, modalTarget?.cipher?.key ?? null);
      if (draft.id) await updateCipher(draft.id, payload);
      else await createCipher(payload);
      setModalTarget(null);
      await refreshUnlockedVault();
    } catch (err) {
      handleMutationError(err);
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteCipher = async (cipherId: string) => {
    setBusy(true);
    setActionError(null);
    try {
      await deleteCipher(cipherId);
      await refreshUnlockedVault();
    } catch (err) {
      handleMutationError(err);
    } finally {
      setBusy(false);
    }
  };

  const handleCreateFolder = async (name: string) => {
    const userKey = keysRef.current.userKey;
    if (!userKey) return;
    setBusy(true);
    setActionError(null);
    try {
      await createFolder(await encryptString(name, userKey));
      await refreshUnlockedVault();
    } catch (err) {
      handleMutationError(err);
    } finally {
      setBusy(false);
    }
  };

  const handleUploadAttachment = async (cipherId: string, file: File) => {
    if (state.kind !== "unlocked" || !keysRef.current.userKey) return;
    const cipher = state.ciphers.find((c) => c.id === cipherId);
    const baseKey = cipher?.organizationId ? keysRef.current.orgKeys.get(cipher.organizationId) ?? null : keysRef.current.userKey;
    if (!baseKey) {
      setActionError("Missing encryption key for attachment upload.");
      return;
    }
    setBusy(true);
    setActionError(null);
    try {
      const cipherKey = await resolveCipherSymKey(cipher?.key, baseKey);
      const attKey = generateSymKey();
      const encAttKey = await encryptCipherBytes(attKey.raw, cipherKey);
      const encName = await encryptString(file.name, cipherKey);
      const encData = await encryptBytes(await readBlobBytes(file), attKey);
      await uploadAttachment(cipherId, encName, encAttKey, encData);
      await refreshUnlockedVault();
    } catch (err) {
      handleMutationError(err);
    } finally {
      setBusy(false);
    }
  };

  const handleDownloadAttachment = async (cipher: DecryptedCipher, attachmentId: string) => {
    const userKey = keysRef.current.userKey;
    const att = cipher.attachments.find((a) => a.id === attachmentId);
    const baseKey = cipher.organizationId ? keysRef.current.orgKeys.get(cipher.organizationId) ?? null : userKey;
    if (!userKey || !att || !baseKey) return;
    setBusy(true);
    setActionError(null);
    try {
      const cipherKey = await resolveCipherSymKey(cipher.key, baseKey);
      const attKey = att.key ? symKeyFromBytes(await decryptCipherBytes(att.key, cipherKey)) : cipherKey;
      const url = await downloadAttachmentUrl(cipher.id, att.id);
      const response = await apiFetch(url, { method: "GET", skipAuth: true });
      if (!response.ok) throw new Error(`Attachment download failed with HTTP ${response.status}`);
      const plainBytes = await decryptBytes(new Uint8Array(await response.arrayBuffer()), attKey);
      const copy = new Uint8Array(plainBytes.byteLength);
      copy.set(plainBytes);
      const objectUrl = URL.createObjectURL(new Blob([copy.buffer], { type: "application/octet-stream" }));
      const anchor = document.createElement("a");
      anchor.href = objectUrl;
      anchor.download = att.fileName;
      document.body.appendChild(anchor);
      anchor.click();
      anchor.remove();
      window.setTimeout(() => URL.revokeObjectURL(objectUrl), 1000);
    } catch (err) {
      handleMutationError(err);
    } finally {
      setBusy(false);
    }
  };

  const handleDeleteAttachment = async (cipherId: string, attachmentId: string) => {
    setBusy(true);
    setActionError(null);
    try {
      await deleteAttachment(cipherId, attachmentId);
      await refreshUnlockedVault();
    } catch (err) {
      handleMutationError(err);
    } finally {
      setBusy(false);
    }
  };

  const handleLock = () => {
    keysRef.current = { userKey: null, orgKeys: new Map() };
    setModalTarget(null);
    setActionError(null);
    if (lockedContextRef.current) {
      setState({ kind: "locked", context: lockedContextRef.current });
      return;
    }
    void bootstrapSession();
  };

  const handleSignOut = () => {
    wipeVaultMemory();
    clearAuthTokens();
    setModalTarget(null);
    void bootstrapSession();
  };

  return (
    <>
      {versionState.persistentMismatch && <VersionMismatchOverlay mismatch={versionState.persistentMismatch} />}
      {state.kind === "loading" && <LoadingView message={state.message} />}
      {state.kind === "auth" && (
        <AuthView state={state} busy={busy} error={actionError} onRetrySession={() => void bootstrapSession()} onLanLogin={handleLanLogin} />
      )}
      {state.kind === "create_master_password" && (
        <CreateMasterPasswordView email={state.email} busy={busy} error={actionError} onCreateMasterPassword={handleCreateMasterPassword} onSignOut={handleSignOut} />
      )}
      {state.kind === "locked" && (
        <LockedView email={state.context.email} busy={busy} error={actionError} onUnlock={handleUnlock} onSignOut={handleSignOut} />
      )}
      {state.kind === "unlocked" && (
        <UnlockedVaultView
          email={state.email}
          ciphers={state.ciphers}
          folders={state.folders}
          storageReadOnlyMessage={state.storageReadOnlyMessage}
          busy={busy}
          actionError={actionError}
          onDismissReadOnly={() => setState((prev) => (prev.kind === "unlocked" ? { ...prev, storageReadOnlyMessage: null } : prev))}
          onDismissError={() => setActionError(null)}
          onOpenNewCipher={(defaultFolderId) => {
            setActionError(null);
            setModalTarget({ cipher: null, defaultFolderId });
          }}
          onOpenEditCipher={(cipher) => {
            setActionError(null);
            setModalTarget({ cipher, defaultFolderId: cipher.folderId });
          }}
          onDeleteCipher={handleDeleteCipher}
          onCreateFolder={handleCreateFolder}
          onUploadAttachment={handleUploadAttachment}
          onDownloadAttachment={handleDownloadAttachment}
          onDeleteAttachment={handleDeleteAttachment}
          onLock={handleLock}
          onSignOut={handleSignOut}
        />
      )}
      {modalTarget && (
        <CipherModal
          initialCipher={modalTarget.cipher}
          folders={state.kind === "unlocked" ? state.folders : []}
          defaultFolderId={modalTarget.defaultFolderId}
          busy={busy}
          error={actionError}
          onClose={() => {
            setActionError(null);
            setModalTarget(null);
          }}
          onSubmit={handleSaveCipher}
        />
      )}
    </>
  );
}

export default App;
