// SPDX-License-Identifier: AGPL-3.0-only

export interface VersionInfo {
  version: string;
  web_build_id: string;
  min_mobile_version: string;
  api_level: number;
}

export type VersionErrorCode =
  | "INVALID_VERSION_RESPONSE"
  | "VERSION_UNREACHABLE"
  | "INVALID_STATUS_URL";

export class VersionCheckError extends Error {
  constructor(
    public code: VersionErrorCode,
    message: string,
  ) {
    super(message);
    this.name = "VersionCheckError";
  }
}

export type FetchVersion = () => Promise<unknown>;

const SEMVER = /^\d{1,6}\.\d{1,6}\.\d{1,6}$/;
const BUILD_ID = /^[A-Za-z0-9._-]{1,128}$/;

function invalid(): VersionCheckError {
  return new VersionCheckError(
    "INVALID_VERSION_RESPONSE",
    "Version response is invalid",
  );
}

export function parseVersionInfo(raw: unknown): VersionInfo {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
    throw invalid();
  }
  const o = raw as Record<string, unknown>;
  const { version, web_build_id, min_mobile_version, api_level } = o;
  if (
    typeof version !== "string" ||
    !SEMVER.test(version) ||
    typeof min_mobile_version !== "string" ||
    !SEMVER.test(min_mobile_version) ||
    typeof web_build_id !== "string" ||
    !BUILD_ID.test(web_build_id) ||
    typeof api_level !== "number" ||
    !Number.isSafeInteger(api_level) ||
    api_level < 0
  ) {
    throw invalid();
  }
  return { version, web_build_id, min_mobile_version, api_level };
}

export function toVersionError(e: unknown): VersionCheckError {
  if (e instanceof VersionCheckError) {
    return e;
  }
  return new VersionCheckError(
    "VERSION_UNREACHABLE",
    "Version endpoint is unreachable",
  );
}

export function isClientOutdated(status: number, body: unknown): boolean {
  if (status !== 426 || typeof body !== "object" || body === null) {
    return false;
  }
  return (body as Record<string, unknown>).error === "CLIENT_OUTDATED";
}
