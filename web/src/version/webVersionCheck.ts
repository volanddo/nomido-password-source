// SPDX-License-Identifier: AGPL-3.0-only
import {
  VersionCheckError,
  isClientOutdated,
  parseVersionInfo,
  toVersionError,
  type FetchVersion,
} from "./versionInfo";

export interface VersionStorage {
  getItem(k: string): string | null;
  setItem(k: string, v: string): void;
  removeItem(k: string): void;
}

export interface WebVersionEnvironment {
  document: {
    visibilityState: string;
    addEventListener(t: "visibilitychange", l: () => void): void;
    removeEventListener(t: "visibilitychange", l: () => void): void;
  };
  serviceWorker?: {
    getRegistrations(): Promise<Array<{ unregister(): Promise<boolean> }>>;
  };
  caches?: { keys(): Promise<string[]>; delete(k: string): Promise<boolean> };
  reload(): void;
  setInterval(f: () => void, ms: number): unknown;
  clearInterval(h: unknown): void;
}

export interface PersistentMismatch {
  statusPageUrl: string;
  serverBuildId: string;
  clientBuildId: string;
}

export interface WebVersionCheckOptions {
  buildId: string;
  fetchVersion: FetchVersion;
  statusPageUrl: string;
  storage: VersionStorage;
  onPersistentMismatch(m: PersistentMismatch): void;
  onError?(e: VersionCheckError): void;
  intervalMs?: number;
  allowInsecure?: boolean;
  environment?: WebVersionEnvironment;
}

export type WebCheckOutcome =
  | "current"
  | "reloading"
  | "persistent-mismatch"
  | "error";

export const VERSION_RELOADS_KEY = "nomido:version-reloads";
export const MAX_VERSION_RELOADS = 2;

const DEFAULT_INTERVAL_MS = 600000;

function isPrivateIpv4(host: string): boolean {
  const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(host);
  if (!m) {
    return false;
  }
  const p = m.slice(1).map(Number);
  if (p.some((n) => n > 255)) {
    return false;
  }
  const [a, b] = p;
  return (
    a === 127 ||
    a === 10 ||
    (a === 192 && b === 168) ||
    (a === 172 && b >= 16 && b <= 31)
  );
}

function validateStatusUrl(url: string, allowInsecure: boolean): void {
  const bad = () =>
    new VersionCheckError("INVALID_STATUS_URL", "Status page URL is invalid");
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    throw bad();
  }
  if (parsed.protocol === "https:") {
    return;
  }
  if (parsed.protocol === "http:" && allowInsecure) {
    const host = parsed.hostname.replace(/^\[|\]$/g, "");
    if (host === "localhost" || host === "::1" || isPrivateIpv4(host)) {
      return;
    }
  }
  throw bad();
}

function defaultEnvironment(): WebVersionEnvironment {
  const g = globalThis as unknown as {
    document: WebVersionEnvironment["document"];
    navigator?: { serviceWorker?: WebVersionEnvironment["serviceWorker"] };
    caches?: WebVersionEnvironment["caches"];
    location: { reload(): void };
  };
  return {
    document: g.document,
    serviceWorker: g.navigator?.serviceWorker,
    caches: g.caches,
    reload: () => g.location.reload(),
    setInterval: (f, ms) => globalThis.setInterval(f, ms),
    clearInterval: (h) =>
      globalThis.clearInterval(h as ReturnType<typeof setInterval>),
  };
}

export class WebVersionCheck {
  private readonly o: WebVersionCheckOptions;
  private readonly env: WebVersionEnvironment;
  private readonly intervalMs: number;
  private timer: unknown = null;
  private started = false;
  private inFlight: Promise<WebCheckOutcome> | null = null;
  private notifiedBuild: string | null = null;
  private readonly onVisibility = (): void => {
    if (this.env.document.visibilityState === "visible") {
      this.safeCheck();
    }
  };

  constructor(o: WebVersionCheckOptions) {
    validateStatusUrl(o.statusPageUrl, o.allowInsecure === true);
    this.o = o;
    this.env = o.environment ?? defaultEnvironment();
    const i = o.intervalMs;
    this.intervalMs =
      typeof i === "number" && Number.isFinite(i) && i > 0
        ? i
        : DEFAULT_INTERVAL_MS;
  }

  start(): void {
    if (this.started) {
      return;
    }
    this.started = true;
    this.safeCheck();
    this.timer = this.env.setInterval(() => this.safeCheck(), this.intervalMs);
    this.env.document.addEventListener("visibilitychange", this.onVisibility);
  }

  stop(): void {
    if (!this.started) {
      return;
    }
    this.started = false;
    if (this.timer !== null) {
      this.env.clearInterval(this.timer);
      this.timer = null;
    }
    this.env.document.removeEventListener(
      "visibilitychange",
      this.onVisibility,
    );
  }

  checkNow(): Promise<WebCheckOutcome> {
    if (!this.inFlight) {
      const run = this.run().finally(() => {
        if (this.inFlight === run) {
          this.inFlight = null;
        }
      });
      this.inFlight = run;
    }
    return this.inFlight;
  }

  async handleResponse(
    status: number,
    body: unknown,
  ): Promise<WebCheckOutcome | null> {
    if (!isClientOutdated(status, body)) {
      return null;
    }
    return this.checkNow();
  }

  private safeCheck(): void {
    this.checkNow().catch(() => undefined);
  }

  private reportError(e: unknown): void {
    try {
      this.o.onError?.(toVersionError(e));
    } catch {
      // A throwing error handler is ignored.
    }
  }

  private async run(): Promise<WebCheckOutcome> {
    let serverBuild: string;
    try {
      serverBuild = parseVersionInfo(await this.o.fetchVersion()).web_build_id;
    } catch (e) {
      this.reportError(e);
      return "error";
    }
    if (serverBuild === this.o.buildId) {
      try {
        this.o.storage.removeItem(VERSION_RELOADS_KEY);
      } catch {
        // Counter cleanup is best effort.
      }
      return "current";
    }
    return this.handleMismatch(serverBuild);
  }

  private readCount(serverBuild: string): number {
    const raw = this.o.storage.getItem(VERSION_RELOADS_KEY);
    if (raw === null) {
      return 0;
    }
    try {
      const v: unknown = JSON.parse(raw);
      if (typeof v !== "object" || v === null) {
        return 0;
      }
      const r = v as Record<string, unknown>;
      if (
        r.build === serverBuild &&
        typeof r.count === "number" &&
        Number.isSafeInteger(r.count) &&
        r.count >= 0
      ) {
        return r.count;
      }
    } catch {
      // Malformed counter counts as 0.
    }
    return 0;
  }

  private async handleMismatch(serverBuild: string): Promise<WebCheckOutcome> {
    let count: number;
    try {
      count = this.readCount(serverBuild);
      if (count < MAX_VERSION_RELOADS) {
        this.o.storage.setItem(
          VERSION_RELOADS_KEY,
          JSON.stringify({ build: serverBuild, count: count + 1 }),
        );
      }
    } catch {
      return this.persistent(serverBuild);
    }
    if (count >= MAX_VERSION_RELOADS) {
      return this.persistent(serverBuild);
    }
    await this.cleanup();
    try {
      this.env.reload();
    } catch (e) {
      this.reportError(e);
    }
    return "reloading";
  }

  private async cleanup(): Promise<void> {
    try {
      const regs = (await this.env.serviceWorker?.getRegistrations()) ?? [];
      await Promise.all(
        regs.map((r) => r.unregister().catch(() => false)),
      );
    } catch {
      // Cleanup failures never block the reload.
    }
    try {
      const caches = this.env.caches;
      if (caches) {
        const keys = await caches.keys();
        await Promise.all(keys.map((k) => caches.delete(k).catch(() => false)));
      }
    } catch {
      // Cleanup failures never block the reload.
    }
  }

  private persistent(serverBuild: string): WebCheckOutcome {
    if (this.notifiedBuild !== serverBuild) {
      this.notifiedBuild = serverBuild;
      try {
        this.o.onPersistentMismatch({
          statusPageUrl: this.o.statusPageUrl,
          serverBuildId: serverBuild,
          clientBuildId: this.o.buildId,
        });
      } catch (e) {
        this.reportError(e);
      }
    }
    return "persistent-mismatch";
  }
}
