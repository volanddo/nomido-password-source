import { describe, it, expect, vi, afterEach } from "vitest";
import { render, screen, cleanup } from "@testing-library/react";
import { resolveSourceUrl } from "../config/source";
import { SourceFooter } from "../components/SourceFooter";
import { AppShell } from "../AppShell";
import { initVersionManager, stopVersionCheck } from "../services/versionManager";

function getRequestUrl(input: RequestInfo | URL): string {
  if (typeof input === "string") return input;
  if (input instanceof URL) return input.pathname;
  return input.url;
}

function jsonResponse(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: { "Content-Type": "application/json" },
  });
}

describe("sourceConfig and SourceFooter", () => {
  afterEach(() => {
    cleanup();
    stopVersionCheck();
    window.sessionStorage.clear();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it("resolves source url correctly for various build ids", () => {
    expect(resolveSourceUrl("v1.0.3")).toBe("https://github.com/volanddo/nomido-password-source/tree/v1.0.3");
    expect(resolveSourceUrl("dev")).toBe("https://github.com/volanddo/nomido-password-source");
    expect(resolveSourceUrl("")).toBe("https://github.com/volanddo/nomido-password-source");
    expect(resolveSourceUrl("1.0.3")).toBe("https://github.com/volanddo/nomido-password-source");
    expect(resolveSourceUrl("v1.0")).toBe("https://github.com/volanddo/nomido-password-source");
    expect(resolveSourceUrl("v1.0.3/../x")).toBe("https://github.com/volanddo/nomido-password-source");
  });

  it("renders source footer with correct link attributes and default href", () => {
    render(<SourceFooter />);
    const link = screen.getByRole("link", { name: /source code/i });
    expect(link.getAttribute("target")).toBe("_blank");
    expect(link.getAttribute("rel")).toBe("noopener noreferrer");
    expect(link.getAttribute("href")).toBe("https://github.com/volanddo/nomido-password-source");
  });

  it("AppShell shows source link while loading", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation(() => new Promise(() => {})),
    );

    render(<AppShell />);
    expect(await screen.findByText("Opening vault")).toBeTruthy();
    const link = screen.getByRole("link", { name: /source code/i });
    expect(link.getAttribute("href")).toBe("https://github.com/volanddo/nomido-password-source");
  });

  it("AppShell shows source link on sign-in view", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((input: RequestInfo | URL) => {
        const url = getRequestUrl(input);
        if (url === "/api/config") {
          return Promise.resolve(
            jsonResponse({
              environment: {},
              settings: { disableUserRegistration: false },
              featureStates: {},
              nomidocloud: { hubAuthMode: "hub_only", hubUrl: null, hubNasIdentifier: null },
            }),
          );
        }
        if (url === "/__nomido/session") {
          return Promise.resolve(
            jsonResponse({ error: "NOT_SIGNED_IN", home_id: "home-42", message: "Please sign in via Portal" }, 401),
          );
        }
        return Promise.resolve(jsonResponse({}, 404));
      }),
    );

    render(<AppShell />);
    await screen.findByRole("link", { name: /Sign in via Nomidocloud Portal/i });
    const link = screen.getByRole("link", { name: /source code/i });
    expect(link.getAttribute("href")).toBe("https://github.com/volanddo/nomido-password-source");
  });

  it("AppShell shows source link with version mismatch overlay open", async () => {
    window.sessionStorage.setItem(
      "nomido:version-reloads",
      JSON.stringify({ build: "2026.2.0", count: 2 }),
    );
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((input: RequestInfo | URL) => {
        const url = getRequestUrl(input);
        if (url === "/api/config") {
          return Promise.resolve(
            jsonResponse({
              environment: {},
              settings: { disableUserRegistration: false },
              featureStates: {},
              nomidocloud: { hubAuthMode: "hub_only", hubUrl: null, hubNasIdentifier: null },
            }),
          );
        }
        if (url === "/__nomido/session") {
          return Promise.resolve(
            jsonResponse({ error: "NOT_SIGNED_IN", home_id: "home-77", message: "Sign in" }, 401),
          );
        }
        return Promise.resolve(jsonResponse({}, 404));
      }),
    );

    const manager = initVersionManager({
      buildId: "2026.1.0",
      homeId: "home-77",
      fetchVersion: async () => ({
        version: "2026.2.0",
        web_build_id: "2026.2.0",
        min_mobile_version: "2026.1.0",
        api_level: 1,
      }),
      storage: window.sessionStorage,
    });

    render(<AppShell />);
    const outcome = await manager.checkNow();
    expect(outcome).toBe("persistent-mismatch");

    const overlay = await screen.findByTestId("version-mismatch-overlay");
    expect(overlay).toBeTruthy();

    const link = screen.getByRole("link", { name: /source code/i });
    expect(link.getAttribute("href")).toBe("https://github.com/volanddo/nomido-password-source");
  });
});
