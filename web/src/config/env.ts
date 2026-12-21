const rawBuildId =
  typeof import.meta !== "undefined" && import.meta.env
    ? import.meta.env.VITE_WEB_BUILD_ID
    : undefined;

export const WEB_BUILD_ID: string =
  typeof rawBuildId === "string" ? rawBuildId.trim() : "dev";

export const PORTAL_URL = "https://nomidocloud.com";

export function resolveHomeStatusUrl(homeId?: string | null): string {
  const trimmed = typeof homeId === "string" ? homeId.trim() : "";
  if (trimmed.length > 0) {
    return `${PORTAL_URL}/homes/${encodeURIComponent(trimmed)}`;
  }
  return PORTAL_URL;
}
