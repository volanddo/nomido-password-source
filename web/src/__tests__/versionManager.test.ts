import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  PersistentMismatch,
  VersionStorage,
  WebVersionEnvironment,
} from "../version/webVersionCheck";
import { apiFetch, clearAuthTokens } from "../services/api";
import {
  fetchServerVersion,
  getVersionState,
  handleOutdatedResponse,
  initVersionManager,
  stopVersionCheck,
} from "../services/versionManager";

function createStorageMock(): VersionStorage {
  const map = new Map<string, string>();
  return {
    getItem: (k) => map.get(k) ?? null,
    setItem: (k, v) => {
      map.set(k, v);
    },
    removeItem: (k) => {
      map.delete(k);
    },
  };
}

function createEnvMock() {
  const reload = vi.fn();
  const unregister = vi.fn().mockResolvedValue(true);
  const cacheDelete = vi.fn().mockResolvedValue(true);

  const environment: WebVersionEnvironment = {
    document: {
      visibilityState: "visible",
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    },
    serviceWorker: {
      getRegistrations: vi.fn().mockResolvedValue([{ unregister }]),
    },
    caches: {
      keys: vi.fn().mockResolvedValue(["v1-shell"]),
      delete: cacheDelete,
    },
    reload,
    setInterval: () => 1,
    clearInterval: vi.fn(),
  };

  return { environment, reload, unregister, cacheDelete };
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

describe("versionManager & 426 CLIENT_OUTDATED interception", () => {
  beforeEach(() => {
    clearAuthTokens();
    stopVersionCheck();
  });

  afterEach(() => {
    stopVersionCheck();
    vi.unstubAllGlobals();
  });

  it("is a no-op reload when buildId is dev or empty", async () => {
    const { environment, reload } = createEnvMock();
    const fetchVersion = vi.fn().mockResolvedValue({
      version: "2026.1.0",
      web_build_id: "prod-build-42",
      min_mobile_version: "1.0.0",
      api_level: 1,
    });

    for (const devId of ["dev", ""]) {
      const mgr = initVersionManager({
        buildId: devId,
        fetchVersion,
        environment,
        storage: createStorageMock(),
      });
      mgr.start();
      await expect(mgr.checkNow()).resolves.toBe("current");
      await expect(
        mgr.handleOutdatedResponse(426, { error: "CLIENT_OUTDATED" }),
      ).resolves.toBeNull();
      expect(reload).not.toHaveBeenCalled();
      expect(fetchVersion).not.toHaveBeenCalled();
    }
  });

  it("reloads up to MAX_VERSION_RELOADS and surfaces persistent mismatch afterwards", async () => {
    const { environment, reload, unregister, cacheDelete } = createEnvMock();
    const storage = createStorageMock();
    const mismatches: PersistentMismatch[] = [];

    const fetchVersion = vi.fn().mockResolvedValue({
      version: "2026.1.0",
      web_build_id: "build-200",
      min_mobile_version: "1.0.0",
      api_level: 1,
    });

    const mgr = initVersionManager({
      buildId: "build-100",
      homeId: "home-7",
      fetchVersion,
      storage,
      environment,
      onPersistentMismatch: (m) => mismatches.push(m),
    });

    expect(await mgr.checkNow()).toBe("reloading");
    expect(unregister).toHaveBeenCalledTimes(1);
    expect(cacheDelete).toHaveBeenCalledWith("v1-shell");
    expect(reload).toHaveBeenCalledTimes(1);

    expect(await mgr.checkNow()).toBe("reloading");
    expect(reload).toHaveBeenCalledTimes(2);

    expect(await mgr.checkNow()).toBe("persistent-mismatch");
    expect(reload).toHaveBeenCalledTimes(2);
    expect(mismatches).toEqual([
      {
        statusPageUrl: "https://nomidocloud.com/homes/home-7",
        serverBuildId: "build-200",
        clientBuildId: "build-100",
      },
    ]);
    expect(getVersionState().status).toBe("persistent-mismatch");
    expect(getVersionState().persistentMismatch).toEqual(mismatches[0]);
  });

  it("fetchServerVersion requests /api/version with cache no-store", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      jsonResponse({
        version: "2026.1.0",
        web_build_id: "build-100",
        min_mobile_version: "1.0.0",
        api_level: 1,
      }),
    );
    vi.stubGlobal("fetch", fetchMock);

    const payload = await fetchServerVersion();
    expect(payload).toMatchObject({ web_build_id: "build-100" });
    expect(fetchMock).toHaveBeenCalledWith("/api/version", {
      method: "GET",
      cache: "no-store",
      headers: { Accept: "application/json" },
    });
  });

  it("intercepts 426 CLIENT_OUTDATED in apiFetch and suppresses check on /api/version and /__nomido/*", async () => {
    const { environment, reload } = createEnvMock();
    const storage = createStorageMock();

    const fetchMock = vi.fn(async (input: string) => {
      if (input === "/api/version") {
        return jsonResponse({
          version: "2026.1.0",
          web_build_id: "build-new",
          min_mobile_version: "1.0.0",
          api_level: 1,
        });
      }
      return jsonResponse({ error: "CLIENT_OUTDATED" }, 426);
    });
    vi.stubGlobal("fetch", fetchMock);

    initVersionManager({
      buildId: "build-old",
      storage,
      environment,
    });

    // Exempt paths must NOT trigger version check or reload
    await apiFetch("/api/version");
    await apiFetch("/__nomido/session");
    expect(reload).not.toHaveBeenCalled();

    // Normal API endpoint returning 426 CLIENT_OUTDATED MUST trigger version check -> reload
    const res = await apiFetch("/api/sync");
    expect(res.status).toBe(426);
    expect(reload).toHaveBeenCalledTimes(1);

    // Direct handleOutdatedResponse with non-426 status is ignored
    await expect(
      handleOutdatedResponse(500, { error: "CLIENT_OUTDATED" }),
    ).resolves.toBeNull();
  });
});
