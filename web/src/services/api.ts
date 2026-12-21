import { handleOutdatedResponse } from "./versionManager";

const DEVICE_ID_STORAGE_KEY = "nomido:device-id";

let inMemoryAccessToken: string | null = null;
let inMemoryRefreshToken: string | null = null;
let inMemoryFallbackDeviceId: string | null = null;

export class StorageReadOnlyError extends Error {
  readonly code = "STORAGE_READ_ONLY" as const;
  readonly status = 503 as const;

  constructor(message = "User storage is currently read-only") {
    super(message);
    this.name = "StorageReadOnlyError";
  }
}

export class ApiError extends Error {
  readonly status: number;
  readonly body: unknown;

  constructor(status: number, message: string, body: unknown = null) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.body = body;
  }
}

export interface ApiFetchInit extends RequestInit {
  skipAuth?: boolean;
  skipOutdatedCheck?: boolean;
}

export interface ServerConfigResponse {
  version?: string;
  server?: { name?: string; url?: string };
  settings?: {
    disableUserRegistration?: boolean;
    suppressOnboardingInterstitials?: boolean;
  };
  nomidocloud?: {
    hubAuthMode: "hub_only" | "hub_and_local" | "local_only";
    hubUrl: string | null;
    hubNasIdentifier: string | null;
  };
  [key: string]: unknown;
}

export interface TokenResponse {
  access_token: string;
  expires_in: number;
  token_type: string;
  refresh_token?: string;
  Key?: string;
  PrivateKey?: string | null;
  Kdf?: number;
  KdfIterations?: number;
  KdfMemory?: number | null;
  KdfParallelism?: number | null;
  AccountKeys?: {
    publicKeyEncryptionKeyPair?: {
      wrappedPrivateKey?: string | null;
      publicKey?: string | null;
    };
  } | null;
  UserDecryptionOptions?: {
    HasMasterPassword?: boolean;
    MasterPasswordUnlock?: {
      Kdf?: {
        KdfType: number;
        Iterations: number;
        Memory?: number | null;
        Parallelism?: number | null;
      };
      MasterKeyWrappedUserKey?: string;
      MasterKeyEncryptedUserKey?: string;
      Salt?: string;
    } | null;
  };
  [key: string]: unknown;
}

export interface PreloginResponse {
  kdf: number;
  kdfIterations: number;
  kdfMemory?: number | null;
  kdfParallelism?: number | null;
  kdfSettings?: {
    kdfType: number;
    iterations: number;
    memory?: number | null;
    parallelism?: number | null;
  };
}

export interface SetPasswordPayload {
  kdf: number;
  kdfIterations: number;
  kdfMemory?: number | null;
  kdfParallelism?: number | null;
  key: string;
  keys?: {
    publicKey: string;
    encryptedPrivateKey: string;
  };
  masterPasswordHash: string;
  masterPasswordHint?: string | null;
  orgIdentifier?: string | null;
}

export interface AccountsKeysResponse {
  key?: string | null;
  publicKey?: string;
  privateKey?: string;
  accountKeys?: {
    publicKeyEncryptionKeyPair?: {
      wrappedPrivateKey?: string;
      publicKey?: string;
    };
  } | null;
}

export interface TwoFactorParams {
  provider: number;
  token: string;
  remember?: boolean;
}

export function setAuthTokens(
  accessToken: string | null,
  refreshToken: string | null = null,
): void {
  inMemoryAccessToken = accessToken;
  inMemoryRefreshToken = refreshToken;
}

export function getAccessToken(): string | null {
  return inMemoryAccessToken;
}

export function getRefreshToken(): string | null {
  return inMemoryRefreshToken;
}

export function clearAuthTokens(): void {
  inMemoryAccessToken = null;
  inMemoryRefreshToken = null;
}

export function getOrCreateDeviceId(): string {
  try {
    if (typeof globalThis.sessionStorage !== "undefined") {
      const existing = globalThis.sessionStorage.getItem(DEVICE_ID_STORAGE_KEY);
      if (existing && existing.trim().length > 0) {
        return existing;
      }
      const created = globalThis.crypto.randomUUID();
      globalThis.sessionStorage.setItem(DEVICE_ID_STORAGE_KEY, created);
      return created;
    }
  } catch {
    // Fall back to process-lifetime UUID when sessionStorage is unavailable.
  }
  if (!inMemoryFallbackDeviceId) {
    inMemoryFallbackDeviceId = globalThis.crypto.randomUUID();
  }
  return inMemoryFallbackDeviceId;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function extractPathname(input: string): string {
  try {
    return new URL(input, "https://localhost.invalid").pathname;
  } catch {
    return input;
  }
}

function shouldSuppressOutdatedCheck(input: string): boolean {
  const pathname = extractPathname(input);
  return pathname === "/api/version" || pathname.startsWith("/__nomido/");
}

async function tryReadJson(response: Response): Promise<unknown> {
  try {
    return await response.clone().json();
  } catch {
    return null;
  }
}

function extractErrorMessage(body: unknown, status: number): string {
  if (isRecord(body)) {
    if (typeof body.error_description === "string" && body.error_description) {
      return body.error_description;
    }
    if (typeof body.message === "string" && body.message) {
      return body.message;
    }
    if (
      isRecord(body.ErrorModel) &&
      typeof body.ErrorModel.Message === "string" &&
      body.ErrorModel.Message
    ) {
      return body.ErrorModel.Message;
    }
    if (typeof body.error === "string" && body.error) {
      return body.error;
    }
  }
  return `Request failed with HTTP ${status}`;
}

export async function apiFetch(
  input: string,
  init: ApiFetchInit = {},
): Promise<Response> {
  const { skipAuth = false, skipOutdatedCheck = false, headers: rawHeaders, ...rest } =
    init;

  const headers = new Headers(rawHeaders);
  if (!skipAuth && inMemoryAccessToken && !headers.has("Authorization")) {
    headers.set("Authorization", `Bearer ${inMemoryAccessToken}`);
  }

  const response = await fetch(input, {
    ...rest,
    headers,
  });

  if (
    response.status === 426 &&
    !skipOutdatedCheck &&
    !shouldSuppressOutdatedCheck(input)
  ) {
    const body = await tryReadJson(response);
    await handleOutdatedResponse(response.status, body);
  }

  if (response.status === 503) {
    const body = await tryReadJson(response);
    if (isRecord(body) && body.error === "STORAGE_READ_ONLY") {
      const msg =
        typeof body.message === "string" && body.message
          ? body.message
          : "User storage is currently read-only";
      throw new StorageReadOnlyError(msg);
    }
  }

  return response;
}

async function apiJson<T>(input: string, init: ApiFetchInit = {}): Promise<T> {
  const headers = new Headers(init.headers);
  if (!headers.has("Accept")) {
    headers.set("Accept", "application/json");
  }
  const response = await apiFetch(input, { ...init, headers });
  const body = await tryReadJson(response);
  if (!response.ok) {
    throw new ApiError(
      response.status,
      extractErrorMessage(body, response.status),
      body,
    );
  }
  return body as T;
}

export function fetchServerConfig(): Promise<ServerConfigResponse> {
  return apiJson<ServerConfigResponse>("/api/config", {
    method: "GET",
    skipAuth: true,
  });
}

export async function exchangeHubToken(
  hubToken: string,
): Promise<TokenResponse> {
  const params = new URLSearchParams({
    grant_type: "nomidocloud_hub",
    hub_token: hubToken,
    client_id: "web",
    scope: "api offline_access",
    device_identifier: getOrCreateDeviceId(),
    device_name: "Nomidocloud Web",
    device_type: "9",
  });
  const tokens = await apiJson<TokenResponse>("/identity/connect/token", {
    method: "POST",
    skipAuth: true,
    headers: {
      "Content-Type": "application/x-www-form-urlencoded",
    },
    body: params.toString(),
  });
  setAuthTokens(tokens.access_token, tokens.refresh_token ?? null);
  return tokens;
}

export function prelogin(email: string): Promise<PreloginResponse> {
  return apiJson<PreloginResponse>("/identity/accounts/prelogin", {
    method: "POST",
    skipAuth: true,
    headers: {
      "Content-Type": "application/json",
    },
    body: JSON.stringify({ email }),
  });
}

export async function loginWithPassword(
  email: string,
  passwordHash: string,
  twoFactor?: TwoFactorParams,
): Promise<TokenResponse> {
  const params = new URLSearchParams({
    grant_type: "password",
    username: email,
    password: passwordHash,
    client_id: "web",
    scope: "api offline_access",
    device_identifier: getOrCreateDeviceId(),
    device_name: "Nomidocloud Web",
    device_type: "9",
  });
  if (twoFactor) {
    params.set("two_factor_provider", String(twoFactor.provider));
    params.set("two_factor_token", twoFactor.token);
    if (twoFactor.remember) {
      params.set("two_factor_remember", "1");
    }
  }
  const tokens = await apiJson<TokenResponse>("/identity/connect/token", {
    method: "POST",
    skipAuth: true,
    headers: {
      "Content-Type": "application/x-www-form-urlencoded",
    },
    body: params.toString(),
  });
  setAuthTokens(tokens.access_token, tokens.refresh_token ?? null);
  return tokens;
}

export function setPassword(
  payload: SetPasswordPayload,
): Promise<{ object: string }> {
  return apiJson<{ object: string }>("/api/accounts/set-password", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
    },
    body: JSON.stringify(payload),
  });
}

export function fetchAccountsKeys(): Promise<AccountsKeysResponse> {
  return apiJson<AccountsKeysResponse>("/api/accounts/keys", {
    method: "GET",
  });
}

export function fetchSync<T = Record<string, unknown>>(): Promise<T> {
  return apiJson<T>("/api/sync", {
    method: "GET",
  });
}

export function createCipher<T = Record<string, unknown>>(
  body: Record<string, unknown>,
): Promise<T> {
  return apiJson<T>("/api/ciphers", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
    },
    body: JSON.stringify(body),
  });
}

export function updateCipher<T = Record<string, unknown>>(
  id: string,
  body: Record<string, unknown>,
): Promise<T> {
  return apiJson<T>(`/api/ciphers/${encodeURIComponent(id)}`, {
    method: "PUT",
    headers: {
      "Content-Type": "application/json",
    },
    body: JSON.stringify(body),
  });
}

export async function deleteCipher(id: string): Promise<void> {
  await apiJson<unknown>(`/api/ciphers/${encodeURIComponent(id)}`, {
    method: "DELETE",
  });
}

export interface AttachmentUploadResponse {
  attachmentId: string;
  url: string;
  cipherResponse?: Record<string, unknown>;
}

export async function uploadAttachment(
  cipherId: string,
  fileName: string,
  keyStr: string,
  dataBytes: Uint8Array,
): Promise<AttachmentUploadResponse> {
  const encodedCipherId = encodeURIComponent(cipherId);
  const meta = await apiJson<AttachmentUploadResponse>(
    `/api/ciphers/${encodedCipherId}/attachment/v2`,
    {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
      },
      body: JSON.stringify({
        fileName,
        fileSize: dataBytes.byteLength,
        key: keyStr,
      }),
    },
  );

  const form = new FormData();
  const payloadCopy = dataBytes.slice().buffer;
  form.append(
    "data",
    new Blob([payloadCopy], { type: "application/octet-stream" }),
    fileName,
  );

  const uploadRes = await apiFetch(
    `/api/ciphers/${encodedCipherId}/attachment/${encodeURIComponent(meta.attachmentId)}`,
    {
      method: "POST",
      body: form,
    },
  );
  if (!uploadRes.ok) {
    const body = await tryReadJson(uploadRes);
    throw new ApiError(
      uploadRes.status,
      extractErrorMessage(body, uploadRes.status),
      body,
    );
  }
  return meta;
}

export async function downloadAttachmentUrl(
  cipherId: string,
  attId: string,
): Promise<string> {
  const data = await apiJson<{ url: string }>(
    `/api/ciphers/${encodeURIComponent(cipherId)}/attachment/${encodeURIComponent(attId)}`,
    {
      method: "GET",
    },
  );
  return data.url;
}

export async function deleteAttachment(
  cipherId: string,
  attId: string,
): Promise<Record<string, unknown>> {
  return apiJson<Record<string, unknown>>(
    `/api/ciphers/${encodeURIComponent(cipherId)}/attachment/${encodeURIComponent(attId)}`,
    {
      method: "DELETE",
    },
  );
}

export function createFolder<T = Record<string, unknown>>(
  nameEnc: string,
): Promise<T> {
  return apiJson<T>("/api/folders", {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
    },
    body: JSON.stringify({ name: nameEnc }),
  });
}
