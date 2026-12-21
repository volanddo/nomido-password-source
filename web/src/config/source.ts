import { WEB_BUILD_ID } from "./env";

export const SOURCE_REPOSITORY_URL = "https://github.com/volanddo/nomido-password-source";

export function resolveSourceUrl(buildId: string = WEB_BUILD_ID): string {
  if (/^v\d{1,6}\.\d{1,6}\.\d{1,6}$/.test(buildId)) {
    return `${SOURCE_REPOSITORY_URL}/tree/${buildId}`;
  }
  return SOURCE_REPOSITORY_URL;
}
