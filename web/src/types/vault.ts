import {
  KDF_TYPE_PBKDF2_SHA256,
  decryptCipherBytes,
  decryptString,
  encryptString,
  symKeyFromBytes,
  type KdfConfig,
  type SymKey,
} from "../crypto/vaultCrypto";
import type { PreloginResponse, TokenResponse } from "../services/api";

export const CIPHER_TYPE_LOGIN = 1 as const;
export const CIPHER_TYPE_SECURE_NOTE = 2 as const;
export const CIPHER_TYPE_CARD = 3 as const;
export const CIPHER_TYPE_IDENTITY = 4 as const;

export type CipherType =
  | typeof CIPHER_TYPE_LOGIN
  | typeof CIPHER_TYPE_SECURE_NOTE
  | typeof CIPHER_TYPE_CARD
  | typeof CIPHER_TYPE_IDENTITY;

export const FIELD_TYPE_TEXT = 0 as const;
export const FIELD_TYPE_HIDDEN = 1 as const;

export type HubAuthMode = "hub_only" | "hub_and_local" | "local_only";

export interface EncryptedAttachmentPayload {
  id: string;
  fileName?: string | null;
  size?: string | number | null;
  sizeName?: string | null;
  key?: string | null;
  url?: string | null;
}

export interface EncryptedLoginPayload {
  username?: string | null;
  password?: string | null;
  totp?: string | null;
  uris?: Array<{ uri?: string | null; match?: number | null }> | null;
}

export interface EncryptedCardPayload {
  cardholderName?: string | null;
  brand?: string | null;
  number?: string | null;
  expMonth?: string | null;
  expYear?: string | null;
  code?: string | null;
}

export interface EncryptedIdentityPayload {
  title?: string | null;
  firstName?: string | null;
  middleName?: string | null;
  lastName?: string | null;
  username?: string | null;
  company?: string | null;
  email?: string | null;
  phone?: string | null;
  address1?: string | null;
  city?: string | null;
  state?: string | null;
  postalCode?: string | null;
  country?: string | null;
}

export interface EncryptedFieldPayload {
  type?: number | null;
  name?: string | null;
  value?: string | null;
}

export interface EncryptedCipherPayload {
  id: string;
  type: number;
  name: string;
  notes?: string | null;
  folderId?: string | null;
  organizationId?: string | null;
  key?: string | null;
  favorite?: boolean | null;
  reprompt?: number | null;
  revisionDate?: string | null;
  deletedDate?: string | null;
  login?: EncryptedLoginPayload | null;
  secureNote?: { type?: number | null } | null;
  card?: EncryptedCardPayload | null;
  identity?: EncryptedIdentityPayload | null;
  fields?: EncryptedFieldPayload[] | null;
  attachments?: EncryptedAttachmentPayload[] | null;
}

export interface EncryptedFolderPayload {
  id: string;
  name: string;
  revisionDate?: string | null;
}

export interface SyncProfilePayload {
  id: string;
  email: string;
  name?: string | null;
  key?: string | null;
  privateKey?: string | null;
  organizations?: Array<{ id: string; name?: string | null; key?: string | null }> | null;
  accountKeys?: {
    publicKeyEncryptionKeyPair?: { wrappedPrivateKey?: string | null; publicKey?: string | null } | null;
  } | null;
}

export interface SyncResponsePayload {
  profile: SyncProfilePayload;
  ciphers?: EncryptedCipherPayload[] | null;
  folders?: EncryptedFolderPayload[] | null;
  userDecryption?: {
    masterPasswordUnlock?: {
      kdf?: { kdfType: number; iterations: number; memory?: number | null; parallelism?: number | null } | null;
      masterKeyWrappedUserKey?: string | null;
      masterKeyEncryptedUserKey?: string | null;
      salt?: string | null;
    } | null;
  } | null;
}

export interface DecryptedAttachment {
  id: string;
  fileName: string;
  size: string;
  sizeName: string;
  key: string | null;
  url: string | null;
}

export interface DecryptedLoginData {
  username: string;
  password: string;
  totp: string;
  uris: Array<{ uri: string; match: number | null }>;
}

export interface DecryptedCardData {
  cardholderName: string;
  brand: string;
  number: string;
  expMonth: string;
  expYear: string;
  code: string;
}

export interface DecryptedIdentityData {
  title: string;
  firstName: string;
  middleName: string;
  lastName: string;
  username: string;
  company: string;
  email: string;
  phone: string;
  address1: string;
  city: string;
  state: string;
  postalCode: string;
  country: string;
}

export interface DecryptedField {
  type: number;
  name: string;
  value: string;
}

export interface DecryptedCipher {
  id: string;
  type: CipherType;
  name: string;
  notes: string;
  folderId: string | null;
  organizationId: string | null;
  key: string | null;
  favorite: boolean;
  revisionDate: string | null;
  deletedDate: string | null;
  login?: DecryptedLoginData;
  card?: DecryptedCardData;
  identity?: DecryptedIdentityData;
  fields: DecryptedField[];
  attachments: DecryptedAttachment[];
  decryptionError?: string;
}

export interface DecryptedFolder {
  id: string;
  name: string;
  revisionDate: string | null;
}

export interface CipherDraft {
  id?: string;
  type: CipherType;
  name: string;
  notes: string;
  folderId: string | null;
  organizationId: string | null;
  favorite: boolean;
  login: DecryptedLoginData;
  card: DecryptedCardData;
  identity: DecryptedIdentityData;
  fields: DecryptedField[];
}

export interface LockedVaultContext {
  email: string;
  profileId: string;
  kdf: KdfConfig;
  wrappedUserKey: string;
  privateKey: string | null;
  organizations: Array<{ id: string; key?: string | null }>;
  encryptedCiphers: EncryptedCipherPayload[];
  encryptedFolders: EncryptedFolderPayload[];
}

export type VaultAppState =
  | { kind: "loading"; message: string }
  | {
      kind: "auth";
      reason: "not_signed_in" | "home_stopped" | "error";
      message: string;
      homeId: string | null;
      hubAuthMode: HubAuthMode;
      lanAllowed: boolean;
      portalUrl: string;
    }
  | { kind: "create_master_password"; email: string; profileId: string; kdf: KdfConfig }
  | { kind: "locked"; context: LockedVaultContext }
  | {
      kind: "unlocked";
      email: string;
      profileId: string;
      ciphers: DecryptedCipher[];
      folders: DecryptedFolder[];
      storageReadOnlyMessage: string | null;
    };

const DEFAULT_KDF: KdfConfig = { kdfType: KDF_TYPE_PBKDF2_SHA256, iterations: 600000 };
const CARD_KEYS: Array<keyof DecryptedCardData> = ["cardholderName", "brand", "number", "expMonth", "expYear", "code"];
const IDENTITY_KEYS: Array<keyof DecryptedIdentityData> = [
  "title", "firstName", "middleName", "lastName", "username", "company",
  "email", "phone", "address1", "city", "state", "postalCode", "country",
];

export function resolvePreloginKdf(pre: PreloginResponse): KdfConfig {
  if (pre.kdfSettings) {
    return {
      kdfType: pre.kdfSettings.kdfType,
      iterations: pre.kdfSettings.iterations,
      memory: pre.kdfSettings.memory,
      parallelism: pre.kdfSettings.parallelism,
    };
  }
  return {
    kdfType: pre.kdf ?? KDF_TYPE_PBKDF2_SHA256,
    iterations: pre.kdfIterations ?? 600000,
    memory: pre.kdfMemory,
    parallelism: pre.kdfParallelism,
  };
}

export function resolveSessionKdf(tokens: TokenResponse | null, sync: SyncResponsePayload | null): KdfConfig {
  const syncKdf = sync?.userDecryption?.masterPasswordUnlock?.kdf;
  if (syncKdf) return { kdfType: syncKdf.kdfType, iterations: syncKdf.iterations, memory: syncKdf.memory, parallelism: syncKdf.parallelism };
  const tokKdf = tokens?.UserDecryptionOptions?.MasterPasswordUnlock?.Kdf;
  if (tokKdf) return { kdfType: tokKdf.KdfType, iterations: tokKdf.Iterations, memory: tokKdf.Memory, parallelism: tokKdf.Parallelism };
  if (typeof tokens?.Kdf === "number" && typeof tokens?.KdfIterations === "number") {
    return { kdfType: tokens.Kdf, iterations: tokens.KdfIterations, memory: tokens.KdfMemory, parallelism: tokens.KdfParallelism };
  }
  return DEFAULT_KDF;
}

export function resolveWrappedUserKey(tokens: TokenResponse | null, sync: SyncResponsePayload | null): string | null {
  return (
    sync?.userDecryption?.masterPasswordUnlock?.masterKeyWrappedUserKey ??
    sync?.userDecryption?.masterPasswordUnlock?.masterKeyEncryptedUserKey ??
    sync?.profile?.key ??
    tokens?.UserDecryptionOptions?.MasterPasswordUnlock?.MasterKeyWrappedUserKey ??
    tokens?.UserDecryptionOptions?.MasterPasswordUnlock?.MasterKeyEncryptedUserKey ??
    tokens?.Key ??
    null
  );
}

export function resolvePrivateKey(tokens: TokenResponse | null, sync: SyncResponsePayload | null): string | null {
  return (
    sync?.profile?.privateKey ??
    sync?.profile?.accountKeys?.publicKeyEncryptionKeyPair?.wrappedPrivateKey ??
    tokens?.PrivateKey ??
    tokens?.AccountKeys?.publicKeyEncryptionKeyPair?.wrappedPrivateKey ??
    null
  );
}

export async function resolveCipherSymKey(wrappedCipherKey: string | null | undefined, baseKey: SymKey): Promise<SymKey> {
  if (!wrappedCipherKey) return baseKey;
  return symKeyFromBytes(await decryptCipherBytes(wrappedCipherKey, baseKey));
}

async function decOpt(value: string | null | undefined, key: SymKey): Promise<string> {
  return value ? decryptString(value, key) : "";
}

async function encOpt(value: string, key: SymKey): Promise<string | null> {
  const trimmed = value.trim();
  return trimmed.length > 0 ? encryptString(trimmed, key) : null;
}

async function encExactOpt(value: string, key: SymKey): Promise<string | null> {
  return value.length > 0 ? encryptString(value, key) : null;
}

async function decryptRecordFields<K extends string>(
  source: Partial<Record<K, string | null>> | null | undefined,
  keys: readonly K[],
  symKey: SymKey,
): Promise<Record<K, string>> {
  const out = {} as Record<K, string>;
  for (const field of keys) {
    out[field] = await decOpt(source?.[field], symKey);
  }
  return out;
}

async function encryptRecordFields<K extends string>(
  source: Record<K, string>,
  keys: readonly K[],
  symKey: SymKey,
): Promise<Record<K, string | null>> {
  const out = {} as Record<K, string | null>;
  for (const field of keys) {
    out[field] = await encOpt(source[field], symKey);
  }
  return out;
}

export async function decryptFolderList(folders: EncryptedFolderPayload[], userKey: SymKey): Promise<DecryptedFolder[]> {
  return Promise.all(
    folders.map(async (folder) => ({
      id: folder.id,
      name: await decOpt(folder.name, userKey).catch(() => "Encrypted folder"),
      revisionDate: folder.revisionDate ?? null,
    })),
  );
}

export async function decryptCipherItem(
  raw: EncryptedCipherPayload,
  userKey: SymKey,
  orgKeys: Map<string, SymKey>,
): Promise<DecryptedCipher> {
  const type = ([1, 2, 3, 4].includes(raw.type) ? raw.type : CIPHER_TYPE_LOGIN) as CipherType;
  const baseKey = raw.organizationId ? orgKeys.get(raw.organizationId) ?? null : userKey;
  const baseMeta = {
    id: raw.id,
    type,
    folderId: raw.folderId ?? null,
    organizationId: raw.organizationId ?? null,
    key: raw.key ?? null,
    favorite: Boolean(raw.favorite),
    revisionDate: raw.revisionDate ?? null,
    deletedDate: raw.deletedDate ?? null,
  };
  if (!baseKey) {
    return { ...baseMeta, name: "Encrypted item", notes: "", fields: [], attachments: [], decryptionError: "Organization key unavailable" };
  }
  try {
    const key = await resolveCipherSymKey(raw.key, baseKey);
    const login =
      type === CIPHER_TYPE_LOGIN && raw.login
        ? {
            username: await decOpt(raw.login.username, key),
            password: await decOpt(raw.login.password, key),
            totp: await decOpt(raw.login.totp, key),
            uris: await Promise.all((raw.login.uris ?? []).map(async (u) => ({ uri: await decOpt(u.uri, key), match: u.match ?? null }))),
          }
        : undefined;
    const card = type === CIPHER_TYPE_CARD && raw.card ? ((await decryptRecordFields(raw.card, CARD_KEYS, key)) as DecryptedCardData) : undefined;
    const identity =
      type === CIPHER_TYPE_IDENTITY && raw.identity
        ? ((await decryptRecordFields(raw.identity, IDENTITY_KEYS, key)) as DecryptedIdentityData)
        : undefined;
    const fields = await Promise.all((raw.fields ?? []).map(async (f) => ({ type: Number(f.type ?? 0), name: await decOpt(f.name, key), value: await decOpt(f.value, key) })));
    const attachments = await Promise.all(
      (raw.attachments ?? []).map(async (a) => ({
        id: a.id,
        fileName: await decOpt(a.fileName, key).catch(() => "attachment"),
        size: String(a.size ?? "0"),
        sizeName: a.sizeName ?? "",
        key: a.key ?? null,
        url: a.url ?? null,
      })),
    );
    return { ...baseMeta, name: (await decOpt(raw.name, key)) || "Untitled", notes: await decOpt(raw.notes, key), login, card, identity, fields, attachments };
  } catch (err) {
    return { ...baseMeta, name: "Decryption error", notes: "", fields: [], attachments: [], decryptionError: err instanceof Error ? err.message : "Decryption failed" };
  }
}

export async function encryptCipherDraft(
  draft: CipherDraft,
  profileId: string,
  baseKey: SymKey,
  existingWrappedKey: string | null,
): Promise<Record<string, unknown>> {
  const key = await resolveCipherSymKey(existingWrappedKey, baseKey);
  const payload: Record<string, unknown> = {
    type: draft.type,
    name: await encryptString(draft.name.trim() || "Untitled", key),
    notes: await encExactOpt(draft.notes, key),
    folderId: draft.folderId || null,
    organizationId: draft.organizationId || null,
    key: existingWrappedKey,
    encryptedFor: profileId,
    favorite: draft.favorite,
    fields: await Promise.all(
      draft.fields
        .filter((f) => f.name.trim().length > 0 || f.value.length > 0)
        .map(async (f) => ({ type: f.type, name: await encOpt(f.name, key), value: await encExactOpt(f.value, key) })),
    ),
  };
  if (draft.type === CIPHER_TYPE_LOGIN) {
    payload.login = {
      username: await encOpt(draft.login.username, key),
      password: await encExactOpt(draft.login.password, key),
      totp: await encOpt(draft.login.totp, key),
      uris: await Promise.all(draft.login.uris.filter((u) => u.uri.trim().length > 0).map(async (u) => ({ uri: await encryptString(u.uri.trim(), key), match: u.match }))),
    };
  } else if (draft.type === CIPHER_TYPE_SECURE_NOTE) {
    payload.secureNote = { type: 0 };
  } else if (draft.type === CIPHER_TYPE_CARD) {
    payload.card = await encryptRecordFields(draft.card, CARD_KEYS, key);
  } else if (draft.type === CIPHER_TYPE_IDENTITY) {
    payload.identity = await encryptRecordFields(draft.identity, IDENTITY_KEYS, key);
  }
  return payload;
}
