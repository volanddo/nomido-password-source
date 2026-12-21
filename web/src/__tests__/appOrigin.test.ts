import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PORTAL_URL, resolveHomeStatusUrl } from "../config/env";
import {
  StorageReadOnlyError,
  apiFetch,
  clearAuthTokens,
  createCipher,
  createFolder,
  exchangeHubToken,
  fetchServerConfig,
  getAccessToken,
  getOrCreateDeviceId,
  uploadAttachment,
} from "../services/api";
import { probeAppOriginSession } from "../utils/appOrigin";

function jsonResponse(
  body: unknown,
  status = 200,
  contentType = "application/json; charset=utf-8",
): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": contentType },
  });
}

describe("env.resolveHomeStatusUrl", () => {
  it("resolves portal URL with and without homeId", () => {
    expect(resolveHomeStatusUrl()).toBe(PORTAL_URL);
    expect(resolveHomeStatusUrl("   ")).toBe(PORTAL_URL);
    expect(resolveHomeStatusUrl("home-abc")).toBe(
      "https://nomidocloud.com/homes/home-abc",
    );
  });
});

describe("probeAppOriginSession", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("returns authenticated when /__nomido/session returns valid JSON payload", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      jsonResponse({
        home_id: "home-123",
        product_id: "password",
        token: "hub-jwt-token",
        expires_in: 300,
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const result = await probeAppOriginSession();
    expect(result).toEqual({
      status: "authenticated",
      session: {
        home_id: "home-123",
        product_id: "password",
        token: "hub-jwt-token",
        expires_in: 300,
      },
    });
    expect(fetchMock).toHaveBeenCalledWith("/__nomido/session", {
      method: "GET",
      credentials: "same-origin",
      cache: "no-store",
      headers: { Accept: "application/json" },
    });
  });

  it("fails closed on non-JSON responses such as HTML SPA fallbacks", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        new Response("<!doctype html><html></html>", {
          status: 200,
          headers: { "Content-Type": "text/html" },
        }),
      ),
    );

    const result = await probeAppOriginSession();
    expect(result.status).toBe("error");
    if (result.status === "error") {
      expect(result.code).toBe("INVALID_RESPONSE");
    }
  });

  it("fails closed on malformed session payload fields", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        jsonResponse({
          home_id: "home-123",
          product_id: "password",
          token: "",
          expires_in: 0,
        }),
      ),
    );

    const result = await probeAppOriginSession();
    expect(result.status).toBe("error");
    if (result.status === "error") {
      expect(result.code).toBe("INVALID_RESPONSE");
    }
  });

  it("maps 401 NOT_SIGNED_IN to unauthenticated", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        jsonResponse(
          {
            error: "NOT_SIGNED_IN",
            home_id: "home-123",
            message: "Sign in via Portal",
          },
          401,
        ),
      ),
    );

    const result = await probeAppOriginSession();
    expect(result).toEqual({
      status: "unauthenticated",
      code: "NOT_SIGNED_IN",
      statusCode: 401,
      homeId: "home-123",
      message: "Sign in via Portal",
    });
  });

  it("maps 503 HOME_STOPPED to error", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue(
        jsonResponse(
          {
            error: "HOME_STOPPED",
            home_id: "home-999",
            message: "Home container is stopped",
          },
          503,
        ),
      ),
    );

    const result = await probeAppOriginSession();
    expect(result).toEqual({
      status: "error",
      code: "HOME_STOPPED",
      statusCode: 503,
      homeId: "home-999",
      message: "Home container is stopped",
    });
  });

  it("maps network rejections to NETWORK_ERROR", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockRejectedValue(new TypeError("Failed to fetch")),
    );

    const result = await probeAppOriginSession();
    expect(result.status).toBe("error");
    if (result.status === "error") {
      expect(result.code).toBe("NETWORK_ERROR");
    }
  });
});

function createMemoryStorage(): Storage {
  const data = new Map<string, string>();
  return {
    get length() {
      return data.size;
    },
    clear: () => {
      data.clear();
    },
    getItem: (key: string) => data.get(key) ?? null,
    key: (index: number) => Array.from(data.keys())[index] ?? null,
    removeItem: (key: string) => {
      data.delete(key);
    },
    setItem: (key: string, value: string) => {
      data.set(key, String(value));
    },
  };
}

describe("api service (hub token exchange, memory-only auth, 503 STORAGE_READ_ONLY)", () => {
  let localStore: Storage;
  let sessionStore: Storage;

  beforeEach(() => {
    clearAuthTokens();
    localStore = createMemoryStorage();
    sessionStore = createMemoryStorage();
    vi.stubGlobal("localStorage", localStore);
    vi.stubGlobal("sessionStorage", sessionStore);
  });

  afterEach(() => {
    clearAuthTokens();
    vi.unstubAllGlobals();
  });

  it("exchanges hub token, holds bearer token strictly in memory, and injects Bearer header", async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        jsonResponse({
          access_token: "mem-access-jwt",
          refresh_token: "mem-refresh-jwt",
          expires_in: 3600,
          token_type: "Bearer",
        }),
      )
      .mockResolvedValueOnce(
        jsonResponse({
          nomidocloud: {
            hubAuthMode: "hub_and_local",
            hubUrl: "https://hub.nomidocloud.com",
            hubNasIdentifier: "home-1",
          },
        }),
      )
      .mockResolvedValueOnce(jsonResponse({ id: "folder-1", name: "2.enc" }));

    vi.stubGlobal("fetch", fetchMock);

    const tokenData = await exchangeHubToken("relay-hub-token");
    expect(tokenData.access_token).toBe("mem-access-jwt");
    expect(getAccessToken()).toBe("mem-access-jwt");

    // SEC-1: tokens must never be persisted to localStorage or sessionStorage
    expect(localStore.length).toBe(0);
    expect(sessionStore.length).toBe(1);
    expect(sessionStore.getItem("nomido:device-id")).toBe(
      getOrCreateDeviceId(),
    );

    const [exchangeUrl, exchangeInit] = fetchMock.mock.calls[0] as [
      string,
      RequestInit,
    ];
    expect(exchangeUrl).toBe("/identity/connect/token");
    const params = new URLSearchParams(String(exchangeInit.body));
    expect(params.get("grant_type")).toBe("nomidocloud_hub");
    expect(params.get("hub_token")).toBe("relay-hub-token");
    expect(params.get("client_id")).toBe("web");
    expect(params.get("scope")).toBe("api offline_access");
    expect(params.get("device_identifier")).toBe(getOrCreateDeviceId());

    const config = await fetchServerConfig();
    expect(config.nomidocloud?.hubAuthMode).toBe("hub_and_local");

    await createFolder("2.enc");
    const [, folderInit] = fetchMock.mock.calls[2] as [string, RequestInit];
    const headers = new Headers(folderInit.headers);
    expect(headers.get("Authorization")).toBe("Bearer mem-access-jwt");
  });

  it("throws StorageReadOnlyError on 503 STORAGE_READ_ONLY across apiFetch and write helpers", async () => {
    const readOnlyResp = () =>
      jsonResponse(
        {
          error: "STORAGE_READ_ONLY",
          message: "User storage is currently read-only",
        },
        503,
      );

    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValueOnce(readOnlyResp())
        .mockResolvedValueOnce(readOnlyResp())
        .mockResolvedValueOnce(readOnlyResp()),
    );

    await expect(
      apiFetch("/api/ciphers", { method: "POST", body: "{}" }),
    ).rejects.toBeInstanceOf(StorageReadOnlyError);

    await expect(createCipher({ name: "2.enc" })).rejects.toBeInstanceOf(
      StorageReadOnlyError,
    );

    await expect(
      uploadAttachment(
        "cipher-1",
        "2.filename",
        "2.key",
        new Uint8Array([1, 2, 3]),
      ),
    ).rejects.toBeInstanceOf(StorageReadOnlyError);
  });
});
