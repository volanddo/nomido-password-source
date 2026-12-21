import { useSyncExternalStore } from "react";
import { VersionCheckError } from "../version/versionInfo";
import {
  WebVersionCheck,
  type PersistentMismatch,
  type VersionStorage,
  type WebCheckOutcome,
  type WebVersionEnvironment,
} from "../version/webVersionCheck";
import { WEB_BUILD_ID, resolveHomeStatusUrl } from "../config/env";

export type { PersistentMismatch, VersionStorage, WebCheckOutcome, WebVersionEnvironment };
export { VersionCheckError };

export interface VersionState {
  status: "idle" | "current" | "reloading" | "persistent-mismatch" | "error";
  persistentMismatch: PersistentMismatch | null;
  lastError: VersionCheckError | null;
}

export interface VersionManagerOptions {
  buildId?: string;
  homeId?: string | null;
  statusPageUrl?: string;
  fetchVersion?: () => Promise<unknown>;
  storage?: VersionStorage;
  environment?: WebVersionEnvironment;
  intervalMs?: number;
  allowInsecure?: boolean;
  onPersistentMismatch?: (mismatch: PersistentMismatch) => void;
  onError?: (error: VersionCheckError) => void;
}

function createMemoryStorage(): VersionStorage {
  const store = new Map<string, string>();
  return {
    getItem: (key) => store.get(key) ?? null,
    setItem: (key, value) => {
      store.set(key, value);
    },
    removeItem: (key) => {
      store.delete(key);
    },
  };
}

function defaultVersionStorage(): VersionStorage {
  try {
    if (typeof globalThis.sessionStorage !== "undefined") {
      return globalThis.sessionStorage;
    }
  } catch {
    // Fall back to in-memory storage when sessionStorage is blocked.
  }
  return createMemoryStorage();
}

export function isDevBuildId(buildId: string = WEB_BUILD_ID): boolean {
  const trimmed = buildId.trim();
  return trimmed === "" || trimmed === "dev";
}

export async function fetchServerVersion(): Promise<unknown> {
  const response = await fetch("/api/version", {
    method: "GET",
    cache: "no-store",
    headers: {
      Accept: "application/json",
    },
  });
  if (!response.ok) {
    throw new VersionCheckError(
      "VERSION_UNREACHABLE",
      `Version endpoint returned HTTP ${response.status}`,
    );
  }
  return response.json();
}

const INITIAL_STATE: VersionState = {
  status: "idle",
  persistentMismatch: null,
  lastError: null,
};

let currentState: VersionState = INITIAL_STATE;
const globalListeners = new Set<() => void>();

function setVersionState(next: VersionState): void {
  currentState = next;
  for (const listener of globalListeners) {
    listener();
  }
}

export class VersionManager {
  private readonly checker: WebVersionCheck | null;
  private readonly devMode: boolean;

  constructor(options: VersionManagerOptions = {}) {
    const buildId = options.buildId ?? WEB_BUILD_ID;
    this.devMode = isDevBuildId(buildId);

    if (this.devMode) {
      this.checker = null;
      return;
    }

    const statusPageUrl =
      options.statusPageUrl ?? resolveHomeStatusUrl(options.homeId);

    this.checker = new WebVersionCheck({
      buildId,
      fetchVersion: options.fetchVersion ?? fetchServerVersion,
      statusPageUrl,
      storage: options.storage ?? defaultVersionStorage(),
      intervalMs: options.intervalMs,
      allowInsecure: options.allowInsecure,
      environment: options.environment,
      onPersistentMismatch: (mismatch) => {
        setVersionState({
          status: "persistent-mismatch",
          persistentMismatch: mismatch,
          lastError: null,
        });
        options.onPersistentMismatch?.(mismatch);
      },
      onError: (error) => {
        setVersionState({
          status: currentState.persistentMismatch
            ? "persistent-mismatch"
            : "error",
          persistentMismatch: currentState.persistentMismatch,
          lastError: error,
        });
        options.onError?.(error);
      },
    });
  }

  start(): void {
    this.checker?.start();
  }

  stop(): void {
    this.checker?.stop();
  }

  private applyOutcomeState(outcome: WebCheckOutcome | null): void {
    if (outcome === "current" || outcome === "reloading") {
      setVersionState({
        status: outcome,
        persistentMismatch: null,
        lastError: null,
      });
    }
  }

  async checkNow(): Promise<WebCheckOutcome> {
    if (this.devMode || !this.checker) {
      this.applyOutcomeState("current");
      return "current";
    }
    const outcome = await this.checker.checkNow();
    this.applyOutcomeState(outcome);
    return outcome;
  }

  async handleOutdatedResponse(
    status: number,
    body: unknown,
  ): Promise<WebCheckOutcome | null> {
    if (this.devMode || !this.checker) {
      return null;
    }
    const outcome = await this.checker.handleResponse(status, body);
    this.applyOutcomeState(outcome);
    return outcome;
  }
}

let activeManager: VersionManager | null = null;

export function initVersionManager(
  options: VersionManagerOptions = {},
): VersionManager {
  activeManager?.stop();
  setVersionState(INITIAL_STATE);
  activeManager = new VersionManager(options);
  return activeManager;
}

export function getVersionManager(): VersionManager {
  if (!activeManager) {
    activeManager = new VersionManager();
  }
  return activeManager;
}

export function startVersionCheck(
  options?: VersionManagerOptions,
): VersionManager {
  const manager = options ? initVersionManager(options) : getVersionManager();
  manager.start();
  return manager;
}

export function stopVersionCheck(): void {
  activeManager?.stop();
}

export function handleOutdatedResponse(
  status: number,
  body: unknown,
): Promise<WebCheckOutcome | null> {
  return getVersionManager().handleOutdatedResponse(status, body);
}

export function getVersionState(): VersionState {
  return currentState;
}

export function subscribeVersionState(listener: () => void): () => void {
  globalListeners.add(listener);
  return () => {
    globalListeners.delete(listener);
  };
}

export function useVersionState(): VersionState {
  return useSyncExternalStore(
    subscribeVersionState,
    getVersionState,
    getVersionState,
  );
}
