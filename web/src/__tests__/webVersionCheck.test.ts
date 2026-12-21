// SPDX-License-Identifier: AGPL-3.0-only
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  VersionCheckError,
  isClientOutdated,
  parseVersionInfo,
  toVersionError,
} from "../version/versionInfo";
import {
  MAX_VERSION_RELOADS,
  VERSION_RELOADS_KEY,
  WebVersionCheck,
  type VersionStorage,
  type WebVersionCheckOptions,
  type WebVersionEnvironment,
} from "../version/webVersionCheck";

const GOOD = {
  version: "1.2.3",
  web_build_id: "v1.2.3",
  min_mobile_version: "1.0.0",
  api_level: 3,
  extra: "ignored",
};

function memStorage(): VersionStorage & { map: Map<string, string> } {
  const map = new Map<string, string>();
  return {
    map,
    getItem: (k) => map.get(k) ?? null,
    setItem: (k, v) => {
      map.set(k, v);
    },
    removeItem: (k) => {
      map.delete(k);
    },
  };
}

function makeEnv() {
  let visListener: (() => void) | null = null;
  let tick: (() => void) | null = null;
  const unregister = vi.fn().mockResolvedValue(true);
  const env = {
    document: {
      visibilityState: "visible",
      addEventListener: vi.fn((_t: string, l: () => void) => {
        visListener = l;
      }),
      removeEventListener: vi.fn(() => {
        visListener = null;
      }),
    },
    serviceWorker: {
      getRegistrations: vi.fn().mockResolvedValue([{ unregister }]),
    },
    caches: {
      keys: vi.fn().mockResolvedValue(["a", "b"]),
      delete: vi.fn().mockResolvedValue(true),
    },
    reload: vi.fn(),
    setInterval: vi.fn((f: () => void, _ms?: number) => {
      tick = f;
      return 7;
    }),
    clearInterval: vi.fn(),
  };
  return {
    env: env as unknown as WebVersionEnvironment,
    raw: env,
    unregister,
    fireVisible: () => visListener?.(),
    fireTick: () => tick?.(),
    hasListener: () => visListener !== null,
  };
}

function make(over: Partial<WebVersionCheckOptions> = {}) {
  const e = makeEnv();
  const storage = memStorage();
  const onPersistentMismatch = vi.fn();
  const onError = vi.fn();
  const fetchVersion = vi.fn().mockResolvedValue({ ...GOOD, web_build_id: "v2" });
  const check = new WebVersionCheck({
    buildId: "v1",
    fetchVersion,
    statusPageUrl: "https://status.example.com",
    storage,
    onPersistentMismatch,
    onError,
    environment: e.env,
    ...over,
  });
  return { check, e, storage, onPersistentMismatch, onError, fetchVersion };
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("parseVersionInfo", () => {
  it("accepts a valid body and ignores extra keys", () => {
    expect(parseVersionInfo(GOOD)).toEqual({
      version: "1.2.3",
      web_build_id: "v1.2.3",
      min_mobile_version: "1.0.0",
      api_level: 3,
    });
  });

  it.each([
    null,
    "x",
    [],
    42,
    { ...GOOD, version: "1.2" },
    { ...GOOD, version: "1.2.3.4" },
    { ...GOOD, min_mobile_version: "a.b.c" },
    { ...GOOD, web_build_id: "" },
    { ...GOOD, web_build_id: "bad id" },
    { ...GOOD, web_build_id: "a".repeat(129) },
    { ...GOOD, api_level: -1 },
    { ...GOOD, api_level: 1.5 },
    { ...GOOD, api_level: "1" },
    { ...GOOD, api_level: Number.MAX_SAFE_INTEGER + 2 },
    { version: "1.2.3" },
  ])("rejects %j", (raw) => {
    expect(() => parseVersionInfo(raw)).toThrowError(VersionCheckError);
    try {
      parseVersionInfo(raw);
    } catch (e) {
      expect((e as VersionCheckError).code).toBe("INVALID_VERSION_RESPONSE");
    }
  });
});

describe("toVersionError and isClientOutdated", () => {
  it("keeps VersionCheckError and hides other messages", () => {
    const own = new VersionCheckError("INVALID_VERSION_RESPONSE", "m");
    expect(toVersionError(own)).toBe(own);
    const other = toVersionError(new Error("secret body"));
    expect(other.code).toBe("VERSION_UNREACHABLE");
    expect(other.message).not.toContain("secret");
  });

  it("is true only for 426 CLIENT_OUTDATED", () => {
    expect(isClientOutdated(426, { error: "CLIENT_OUTDATED" })).toBe(true);
    expect(isClientOutdated(400, { error: "CLIENT_OUTDATED" })).toBe(false);
    expect(isClientOutdated(426, { error: "OTHER" })).toBe(false);
    expect(isClientOutdated(426, null)).toBe(false);
    expect(isClientOutdated(426, "CLIENT_OUTDATED")).toBe(false);
  });
});

describe("status URL rules", () => {
  const code = (url: string, allowInsecure = false) => {
    try {
      make({ statusPageUrl: url, allowInsecure });
      return null;
    } catch (e) {
      return (e as VersionCheckError).code;
    }
  };

  it("accepts https", () => {
    expect(code("https://status.example.com/x")).toBeNull();
  });

  it("rejects http unless allowInsecure with a local host", () => {
    expect(code("http://localhost:8080")).toBe("INVALID_STATUS_URL");
    expect(code("http://localhost:8080", true)).toBeNull();
    expect(code("http://[::1]:8080", true)).toBeNull();
    expect(code("http://127.0.0.5", true)).toBeNull();
    expect(code("http://10.1.2.3", true)).toBeNull();
    expect(code("http://192.168.1.2", true)).toBeNull();
    expect(code("http://172.16.0.1", true)).toBeNull();
    expect(code("http://172.31.255.1", true)).toBeNull();
    expect(code("http://172.32.0.1", true)).toBe("INVALID_STATUS_URL");
    expect(code("http://8.8.8.8", true)).toBe("INVALID_STATUS_URL");
    expect(code("http://example.com", true)).toBe("INVALID_STATUS_URL");
  });

  it("rejects other schemes and garbage", () => {
    expect(code("ftp://example.com")).toBe("INVALID_STATUS_URL");
    expect(code("javascript:alert(1)")).toBe("INVALID_STATUS_URL");
    expect(code("not a url")).toBe("INVALID_STATUS_URL");
  });
});

describe("checkNow", () => {
  it("shares one run between concurrent calls", async () => {
    const { check, fetchVersion } = make();
    const [a, b] = await Promise.all([check.checkNow(), check.checkNow()]);
    expect(a).toBe(b);
    expect(fetchVersion).toHaveBeenCalledTimes(1);
    await check.checkNow();
    expect(fetchVersion).toHaveBeenCalledTimes(2);
  });

  it("reports fetch failures and invalid bodies", async () => {
    const f = make({ fetchVersion: vi.fn().mockRejectedValue(new Error("boom")) });
    expect(await f.check.checkNow()).toBe("error");
    expect(f.onError.mock.calls[0][0].code).toBe("VERSION_UNREACHABLE");
    const p = make({ fetchVersion: vi.fn().mockResolvedValue({}) });
    expect(await p.check.checkNow()).toBe("error");
    expect(p.onError.mock.calls[0][0].code).toBe("INVALID_VERSION_RESPONSE");
  });

  it("clears the counter on the same build", async () => {
    const m = make({
      fetchVersion: vi.fn().mockResolvedValue({ ...GOOD, web_build_id: "v1" }),
    });
    m.storage.map.set(VERSION_RELOADS_KEY, '{"build":"v2","count":1}');
    expect(await m.check.checkNow()).toBe("current");
    expect(m.storage.map.has(VERSION_RELOADS_KEY)).toBe(false);
  });

  it("reloads and counts up to the maximum, then goes persistent once", async () => {
    const m = make();
    for (let i = 1; i <= MAX_VERSION_RELOADS; i++) {
      expect(await m.check.checkNow()).toBe("reloading");
      expect(JSON.parse(m.storage.map.get(VERSION_RELOADS_KEY)!)).toEqual({
        build: "v2",
        count: i,
      });
    }
    expect(m.e.raw.reload).toHaveBeenCalledTimes(MAX_VERSION_RELOADS);
    expect(m.e.unregister).toHaveBeenCalledTimes(MAX_VERSION_RELOADS);
    expect(m.e.raw.caches.delete).toHaveBeenCalledWith("a");
    expect(await m.check.checkNow()).toBe("persistent-mismatch");
    expect(await m.check.checkNow()).toBe("persistent-mismatch");
    expect(m.onPersistentMismatch).toHaveBeenCalledTimes(1);
    expect(m.onPersistentMismatch).toHaveBeenCalledWith({
      statusPageUrl: "https://status.example.com",
      serverBuildId: "v2",
      clientBuildId: "v1",
    });
  });

  it("notifies again for a new server build", async () => {
    const fetchVersion = vi.fn();
    const m = make({ fetchVersion });
    m.storage.map.set(VERSION_RELOADS_KEY, '{"build":"v2","count":2}');
    fetchVersion.mockResolvedValue({ ...GOOD, web_build_id: "v2" });
    await m.check.checkNow();
    m.storage.map.set(VERSION_RELOADS_KEY, '{"build":"v3","count":2}');
    fetchVersion.mockResolvedValue({ ...GOOD, web_build_id: "v3" });
    await m.check.checkNow();
    expect(m.onPersistentMismatch).toHaveBeenCalledTimes(2);
  });

  it("treats a counter for another build as 0", async () => {
    const m = make();
    m.storage.map.set(VERSION_RELOADS_KEY, '{"build":"v9","count":2}');
    expect(await m.check.checkNow()).toBe("reloading");
    expect(JSON.parse(m.storage.map.get(VERSION_RELOADS_KEY)!).count).toBe(1);
  });

  it.each(["not json", "null", '{"build":"v2","count":"x"}', '{"build":"v2","count":-1}', "5"])(
    "treats malformed counter %s as 0",
    async (raw) => {
      const m = make();
      m.storage.map.set(VERSION_RELOADS_KEY, raw);
      expect(await m.check.checkNow()).toBe("reloading");
      expect(JSON.parse(m.storage.map.get(VERSION_RELOADS_KEY)!).count).toBe(1);
    },
  );

  it("is persistent when storage cannot be read", async () => {
    const m = make();
    m.storage.getItem = () => {
      throw new Error("blocked");
    };
    expect(await m.check.checkNow()).toBe("persistent-mismatch");
    expect(m.e.raw.reload).not.toHaveBeenCalled();
    expect(m.onPersistentMismatch).toHaveBeenCalledTimes(1);
  });

  it("is persistent when storage cannot be written", async () => {
    const m = make();
    m.storage.setItem = () => {
      throw new Error("quota");
    };
    expect(await m.check.checkNow()).toBe("persistent-mismatch");
    expect(m.e.raw.reload).not.toHaveBeenCalled();
  });

  it("still reloads when cleanup fails", async () => {
    const m = make();
    m.e.raw.serviceWorker.getRegistrations.mockRejectedValue(new Error("x"));
    m.e.raw.caches.keys.mockRejectedValue(new Error("y"));
    expect(await m.check.checkNow()).toBe("reloading");
    expect(m.e.raw.reload).toHaveBeenCalledTimes(1);
  });

  it("routes a throwing mismatch callback to onError", async () => {
    const m = make({
      onPersistentMismatch: () => {
        throw new Error("host");
      },
    });
    m.storage.map.set(VERSION_RELOADS_KEY, '{"build":"v2","count":2}');
    expect(await m.check.checkNow()).toBe("persistent-mismatch");
    expect(m.onError).toHaveBeenCalledTimes(1);
  });

  it("swallows a throwing onError", async () => {
    const m = make({
      fetchVersion: vi.fn().mockRejectedValue(new Error("x")),
      onError: () => {
        throw new Error("host");
      },
    });
    expect(await m.check.checkNow()).toBe("error");
  });
});

describe("start and stop", () => {
  it("checks at once, on interval and on visibility; stop clears", async () => {
    const m = make();
    m.check.start();
    m.check.start();
    expect(m.fetchVersion).toHaveBeenCalledTimes(1);
    expect(m.e.raw.setInterval).toHaveBeenCalledTimes(1);
    expect(m.e.raw.setInterval.mock.calls[0][1]).toBe(600000);
    await vi.waitFor(() => expect(m.e.raw.reload).toHaveBeenCalledTimes(1));
    m.e.fireTick();
    await vi.waitFor(() => expect(m.e.raw.reload).toHaveBeenCalledTimes(2));
    await new Promise((r) => setTimeout(r, 5));
    expect(m.fetchVersion).toHaveBeenCalledTimes(2);
    m.e.fireVisible();
    await vi.waitFor(() => expect(m.fetchVersion).toHaveBeenCalledTimes(3));
    await new Promise((r) => setTimeout(r, 5));
    m.e.raw.document.visibilityState = "hidden";
    m.e.fireVisible();
    expect(m.fetchVersion).toHaveBeenCalledTimes(3);
    m.check.stop();
    m.check.stop();
    expect(m.e.raw.clearInterval).toHaveBeenCalledTimes(1);
    expect(m.e.hasListener()).toBe(false);
  });

  it.each([0, -5, Number.NaN, Number.POSITIVE_INFINITY])(
    "falls back to 600000 for interval %s",
    (ms) => {
      const m = make({ intervalMs: ms });
      m.check.start();
      expect(m.e.raw.setInterval.mock.calls[0][1]).toBe(600000);
      m.check.stop();
    },
  );

  it("honours a valid interval", () => {
    const m = make({ intervalMs: 1234 });
    m.check.start();
    expect(m.e.raw.setInterval.mock.calls[0][1]).toBe(1234);
  });

  it("never leaves an unhandled rejection from timer checks", async () => {
    const seen: unknown[] = [];
    const h = (e: unknown) => seen.push(e);
    const proc = (globalThis as unknown as {
      process: { on(n: string, f: (e: unknown) => void): void; off(n: string, f: (e: unknown) => void): void };
    }).process;
    proc.on("unhandledRejection", h);
    const m = make({
      fetchVersion: vi.fn().mockRejectedValue(new Error("x")),
      onError: () => {
        throw new Error("host");
      },
    });
    m.check.start();
    m.e.fireTick();
    await new Promise((r) => setTimeout(r, 20));
    proc.off("unhandledRejection", h);
    expect(seen).toEqual([]);
  });
});

describe("handleResponse", () => {
  it("returns null unless 426 CLIENT_OUTDATED, else checks", async () => {
    const m = make();
    expect(await m.check.handleResponse(500, { error: "CLIENT_OUTDATED" })).toBeNull();
    expect(await m.check.handleResponse(426, { error: "X" })).toBeNull();
    expect(m.fetchVersion).not.toHaveBeenCalled();
    expect(await m.check.handleResponse(426, { error: "CLIENT_OUTDATED" })).toBe(
      "reloading",
    );
  });
});
