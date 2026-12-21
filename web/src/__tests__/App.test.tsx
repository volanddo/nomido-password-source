import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "../App";
import {
  KDF_TYPE_PBKDF2_SHA256,
  deriveMasterKey,
  encryptBytes,
  encryptCipherBytes,
  encryptString,
  generateSymKey,
  stretchKey,
  type SymKey,
} from "../crypto/vaultCrypto";
import { clearAuthTokens } from "../services/api";
import { initVersionManager, stopVersionCheck } from "../services/versionManager";

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
}

function getRequestUrl(input: RequestInfo | URL): string {
  if (typeof input === "string") return input;
  return input instanceof URL ? input.toString() : input.url;
}

async function createEncryptedFixture(email: string, masterPassword: string) {
  const kdf = { kdfType: KDF_TYPE_PBKDF2_SHA256, iterations: 10 };
  const masterKey = await deriveMasterKey(masterPassword, email, kdf);
  const stretched = await stretchKey(masterKey);
  const userKey = generateSymKey();
  const wrappedUserKey = await encryptCipherBytes(userKey.raw, stretched);

  return {
    kdf,
    userKey,
    wrappedUserKey,
    syncPayload: {
      profile: { id: "user-1", email, name: "Alice", key: wrappedUserKey, privateKey: null, organizations: [] },
      folders: [{ id: "folder-1", name: await encryptString("Infrastructure", userKey), revisionDate: "2026-12-01T00:00:00Z" }],
      ciphers: [
        {
          id: "cipher-1",
          type: 1,
          name: await encryptString("Home NAS", userKey),
          notes: await encryptString("Primary local server", userKey),
          folderId: "folder-1",
          organizationId: null,
          favorite: true,
          login: {
            username: await encryptString("admin", userKey),
            password: await encryptString("s3cr3t-vault-pw", userKey),
            totp: await encryptString("JBSWY3DPEHPK3PXP", userKey),
            uris: [{ uri: await encryptString("https://nas.local", userKey), match: null }],
          },
          attachments: [],
        },
      ],
      userDecryption: { masterPasswordUnlock: { kdf, masterKeyWrappedUserKey: wrappedUserKey, salt: email } },
    },
  };
}

function createWebStorageMock(): Storage {
  const store = new Map<string, string>();
  return {
    get length() { return store.size; },
    clear: () => store.clear(),
    getItem: (key: string) => store.get(key) ?? null,
    key: (index: number) => Array.from(store.keys())[index] ?? null,
    removeItem: (key: string) => { store.delete(key); },
    setItem: (key: string, value: string) => { store.set(key, String(value)); },
  };
}

function assertNoSecretsInWebStorage(secrets: string[]) {
  expect(window.localStorage.length).toBe(0);
  const sessionEntries: string[] = [];
  for (let i = 0; i < window.sessionStorage.length; i += 1) {
    const key = window.sessionStorage.key(i);
    if (key) sessionEntries.push(`${key}=${window.sessionStorage.getItem(key) ?? ""}`);
  }
  const serialized = sessionEntries.join("\n");
  for (const secret of secrets) expect(serialized).not.toContain(secret);
}

describe("Nomidocloud Web Vault App", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    clearAuthTokens();
    vi.stubGlobal("localStorage", createWebStorageMock());
    vi.stubGlobal("sessionStorage", createWebStorageMock());
    initVersionManager({ buildId: "dev" });
  });

  afterEach(() => {
    cleanup();
    stopVersionCheck();
    clearAuthTokens();
    vi.unstubAllGlobals();
  });

  it("renders Loading state while /__nomido/session probe is pending", () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation(() => new Promise<Response>(() => {})),
    );
    render(<App />);
    expect(screen.getByText("Opening vault")).toBeTruthy();
    expect(screen.getByText("Checking Nomidocloud session...")).toBeTruthy();
  });

  it("renders Portal Sign-In CTA only when hubAuthMode is hub_only", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((input: RequestInfo | URL) => {
        const url = getRequestUrl(input);
        if (url === "/api/config") {
          return Promise.resolve(
            jsonResponse({ nomidocloud: { hubAuthMode: "hub_only", hubUrl: null, hubNasIdentifier: null } }),
          );
        }
        if (url === "/__nomido/session") {
          return Promise.resolve(
            jsonResponse(
              { error: "NOT_SIGNED_IN", home_id: "home-42", message: "Please sign in via Portal" },
              401,
            ),
          );
        }
        return Promise.resolve(jsonResponse({}, 404));
      }),
    );

    render(<App />);
    const portalLink = await screen.findByRole("link", {
      name: /Sign in via Nomidocloud Portal/i,
    });
    expect(portalLink.getAttribute("href")).toBe("https://nomidocloud.com/homes/home-42");
    expect(screen.queryByLabelText("Email")).toBeNull();
  });

  it("renders HOME_STOPPED status when Home relay reports 503 HOME_STOPPED", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((input: RequestInfo | URL) => {
        const url = getRequestUrl(input);
        if (url === "/api/config") {
          return Promise.resolve(jsonResponse({}, 503));
        }
        if (url === "/__nomido/session") {
          return Promise.resolve(
            jsonResponse(
              { error: "HOME_STOPPED", home_id: "home-99", message: "Home is offline" },
              503,
            ),
          );
        }
        return Promise.resolve(jsonResponse({}, 404));
      }),
    );

    render(<App />);
    expect(await screen.findByText("Home server stopped")).toBeTruthy();
    const portalLink = screen.getByRole("link", {
      name: /Manage Home on Nomidocloud Portal/i,
    });
    expect(portalLink.getAttribute("href")).toBe("https://nomidocloud.com/homes/home-99");
  });

  it("allows LAN fallback sign-in when hubAuthMode is hub_and_local and unlocks vault", async () => {
    const email = "alice@nomidocloud.com";
    const masterPw = "lan-master-password-123";
    const fixture = await createEncryptedFixture(email, masterPw);

    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((input: RequestInfo | URL) => {
        const url = getRequestUrl(input);
        if (url === "/api/config") {
          return Promise.resolve(
            jsonResponse({
              nomidocloud: { hubAuthMode: "hub_and_local", hubUrl: null, hubNasIdentifier: null },
            }),
          );
        }
        if (url === "/__nomido/session") {
          return Promise.resolve(
            jsonResponse({ error: "NOT_SIGNED_IN", home_id: null, message: "Sign in" }, 401),
          );
        }
        if (url === "/identity/accounts/prelogin") {
          return Promise.resolve(
            jsonResponse({ kdf: fixture.kdf.kdfType, kdfIterations: fixture.kdf.iterations }),
          );
        }
        if (url === "/identity/connect/token") {
          return Promise.resolve(
            jsonResponse({
              access_token: "lan-access-token",
              expires_in: 3600,
              token_type: "Bearer",
              Key: fixture.wrappedUserKey,
              UserDecryptionOptions: { HasMasterPassword: true },
            }),
          );
        }
        if (url === "/api/sync") {
          return Promise.resolve(jsonResponse(fixture.syncPayload));
        }
        return Promise.resolve(jsonResponse({}, 404));
      }),
    );

    render(<App />);
    const emailInput = await screen.findByLabelText("Email");
    fireEvent.change(emailInput, { target: { value: email } });
    fireEvent.change(screen.getByLabelText("Master password"), {
      target: { value: masterPw },
    });
    fireEvent.click(screen.getByRole("button", { name: "Sign in locally" }));

    expect(await screen.findByRole("heading", { name: "Home NAS" })).toBeTruthy();
    expect(screen.getByText("Infrastructure")).toBeTruthy();
    assertNoSecretsInWebStorage([masterPw, "s3cr3t-vault-pw", "JBSWY3DPEHPK3PXP"]);
  });

  it("handles CreateMasterPassword flow via /api/accounts/set-password", async () => {
    const email = "newuser@nomidocloud.com";
    const chosenPw = "fresh-strong-passphrase";
    let setPasswordPayload: Record<string, unknown> | null = null;
    let passwordInitialized = false;

    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = getRequestUrl(input);
        if (url === "/api/config") {
          return jsonResponse({ nomidocloud: { hubAuthMode: "hub_only", hubUrl: null, hubNasIdentifier: null } });
        }
        if (url === "/__nomido/session") {
          return jsonResponse({
            home_id: "home-1",
            product_id: "password",
            token: "hub-sso-jwt",
            expires_in: 300,
          });
        }
        if (url === "/identity/connect/token") {
          return jsonResponse({
            access_token: "hub-access-token",
            expires_in: 3600,
            token_type: "Bearer",
            UserDecryptionOptions: { HasMasterPassword: false },
          });
        }
        if (url === "/api/accounts/set-password" && init?.method === "POST") {
          setPasswordPayload = JSON.parse(String(init.body)) as Record<string, unknown>;
          passwordInitialized = true;
          return jsonResponse({ object: "set-password" });
        }
        if (url === "/api/sync") {
          return jsonResponse({
            profile: {
              id: "user-new",
              email,
              key: passwordInitialized ? String(setPasswordPayload?.key ?? "") : null,
              privateKey: null,
              organizations: [],
            },
            folders: [],
            ciphers: [],
            userDecryption: {
              masterPasswordUnlock: passwordInitialized
                ? {
                    kdf: { kdfType: 0, iterations: 600000 },
                    masterKeyWrappedUserKey: String(setPasswordPayload?.key ?? ""),
                    salt: email,
                  }
                : null,
            },
          });
        }
        return jsonResponse({}, 404);
      }),
    );

    render(<App />);
    expect(await screen.findByText("Create your master password")).toBeTruthy();

    fireEvent.change(screen.getByLabelText("Master password"), { target: { value: "short" } });
    fireEvent.change(screen.getByLabelText("Confirm master password"), { target: { value: "short" } });
    fireEvent.click(screen.getByRole("button", { name: "Create master password" }));
    expect((await screen.findByRole("alert")).textContent).toContain("at least 8 characters");
    expect(setPasswordPayload).toBeNull();

    fireEvent.change(screen.getByLabelText("Master password"), { target: { value: chosenPw } });
    fireEvent.change(screen.getByLabelText("Confirm master password"), { target: { value: "mismatch-pw" } });
    fireEvent.click(screen.getByRole("button", { name: "Create master password" }));
    expect((await screen.findByRole("alert")).textContent).toContain("do not match");
    expect(setPasswordPayload).toBeNull();
    assertNoSecretsInWebStorage(["short", chosenPw, "mismatch-pw"]);

    fireEvent.change(screen.getByLabelText("Confirm master password"), { target: { value: chosenPw } });
    fireEvent.change(screen.getByLabelText("Password hint (optional)"), { target: { value: "First setup" } });
    fireEvent.click(screen.getByRole("button", { name: "Create master password" }));

    await waitFor(() => expect(screen.getByText("No matching items.")).toBeTruthy());
    expect(setPasswordPayload).not.toBeNull();
    expect(typeof setPasswordPayload?.["key"]).toBe("string");
    expect(typeof setPasswordPayload?.["masterPasswordHash"]).toBe("string");
    assertNoSecretsInWebStorage([chosenPw]);
  });

  it("supports Locked -> Unlocked Cipher/Folder/Attachment CRUD and STORAGE_READ_ONLY banner", async () => {
    const email = "vault@nomidocloud.com";
    const masterPw = "unlock-secret-999";
    const fixture = await createEncryptedFixture(email, masterPw);
    const syncState = structuredClone(fixture.syncPayload);
    const attachmentStore = new Map<string, Uint8Array>();
    let userKeyRef: SymKey = fixture.userKey;
    let simulateReadOnly = false;

    const createObjectUrlMock = vi.fn(() => "blob:mock-download");
    const revokeObjectUrlMock = vi.fn();
    const origCreateObjectUrl = URL.createObjectURL;
    const origRevokeObjectUrl = URL.revokeObjectURL;
    Object.defineProperty(URL, "createObjectURL", { configurable: true, writable: true, value: createObjectUrlMock });
    Object.defineProperty(URL, "revokeObjectURL", { configurable: true, writable: true, value: revokeObjectUrlMock });
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});

    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = getRequestUrl(input);
        const method = init?.method ?? "GET";

        if (url === "/api/config") {
          return jsonResponse({ nomidocloud: { hubAuthMode: "hub_only", hubUrl: null, hubNasIdentifier: null } });
        }
        if (url === "/__nomido/session") {
          return jsonResponse({
            home_id: "home-7",
            product_id: "password",
            token: "hub-jwt",
            expires_in: 300,
          });
        }
        if (url === "/identity/connect/token") {
          return jsonResponse({
            access_token: "vault-access-token",
            expires_in: 3600,
            token_type: "Bearer",
            Key: fixture.wrappedUserKey,
            UserDecryptionOptions: { HasMasterPassword: true },
          });
        }
        if (url === "/api/sync") {
          return jsonResponse(syncState);
        }
        if (url === "/api/folders" && method === "POST") {
          const body = JSON.parse(String(init?.body)) as { name: string };
          syncState.folders.push({
            id: "folder-2",
            name: body.name,
            revisionDate: "2026-12-02T00:00:00Z",
          });
          return jsonResponse(syncState.folders[syncState.folders.length - 1]);
        }
        if (url === "/api/ciphers" && method === "POST") {
          if (simulateReadOnly) {
            return jsonResponse(
              { error: "STORAGE_READ_ONLY", message: "Quota exceeded, vault is read-only" },
              503,
            );
          }
          const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
          const created = {
            ...(body as (typeof syncState.ciphers)[number]),
            id: "cipher-2",
            attachments: [],
          };
          syncState.ciphers.push(created);
          return jsonResponse(created);
        }
        if (url === "/api/ciphers/cipher-2" && method === "PUT") {
          const body = JSON.parse(String(init?.body)) as Record<string, unknown>;
          const idx = syncState.ciphers.findIndex((c) => c.id === "cipher-2");
          syncState.ciphers[idx] = { ...syncState.ciphers[idx], ...body };
          return jsonResponse(syncState.ciphers[idx]);
        }
        if (url === "/api/ciphers/cipher-1/attachment/v2" && method === "POST") {
          const body = JSON.parse(String(init?.body)) as {
            fileName: string;
            fileSize: number;
            key: string;
          };
          syncState.ciphers[0].attachments = [
            {
              id: "att-1",
              fileName: body.fileName,
              size: String(body.fileSize),
              sizeName: "12 B",
              key: body.key,
              url: "/attachments/cipher-1/att-1?token=sig",
            } as never,
          ];
          return jsonResponse({ attachmentId: "att-1", url: "/api/ciphers/cipher-1/attachment/att-1" });
        }
        if (url === "/api/ciphers/cipher-1/attachment/att-1" && method === "POST") {
          const form = init?.body as FormData;
          const fileEntry = form.get("data") as Blob;
          const bytes = await new Promise<Uint8Array>((resolve, reject) => {
            if (typeof fileEntry.arrayBuffer === "function") {
              void fileEntry.arrayBuffer().then((b) => resolve(new Uint8Array(b)), reject);
              return;
            }
            const reader = new FileReader();
            reader.onload = () => resolve(new Uint8Array(reader.result as ArrayBuffer));
            reader.onerror = () => reject(reader.error ?? new Error("Read failed"));
            reader.readAsArrayBuffer(fileEntry);
          });
          attachmentStore.set("att-1", bytes);
          return jsonResponse({});
        }
        if (url === "/api/ciphers/cipher-1/attachment/att-1" && method === "GET") {
          return jsonResponse({ url: "/attachments/cipher-1/att-1?token=sig" });
        }
        if (url === "/attachments/cipher-1/att-1?token=sig" && method === "GET") {
          const rawBytes = attachmentStore.get("att-1") ?? (await encryptBytes(new Uint8Array([1, 2, 3]), userKeyRef));
          return new Response(rawBytes.slice().buffer, { status: 200 });
        }
        if (url === "/api/ciphers/cipher-1/attachment/att-1" && method === "DELETE") {
          syncState.ciphers[0].attachments = [];
          return new Response(null, { status: 204 });
        }
        if (url === "/api/ciphers/cipher-2" && method === "DELETE") {
          syncState.ciphers = syncState.ciphers.filter((c) => c.id !== "cipher-2");
          return new Response(null, { status: 204 });
        }
        return jsonResponse({}, 404);
      }),
    );

    render(<App />);
    expect(await screen.findByText("Vault locked")).toBeTruthy();

    fireEvent.change(screen.getByLabelText("Master password"), { target: { value: "wrong-master-pw" } });
    fireEvent.click(screen.getByRole("button", { name: "Unlock vault" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Incorrect master password");
    expect(screen.getByText("Vault locked")).toBeTruthy();
    assertNoSecretsInWebStorage(["wrong-master-pw"]);

    fireEvent.change(screen.getByLabelText("Master password"), { target: { value: masterPw } });
    fireEvent.click(screen.getByRole("button", { name: "Unlock vault" }));

    expect(await screen.findByRole("heading", { name: "Home NAS" })).toBeTruthy();
    expect(screen.getByText("Infrastructure")).toBeTruthy();
    expect(await screen.findByText("Copy TOTP")).toBeTruthy();

    // Folder creation
    fireEvent.change(screen.getByLabelText("New folder name"), { target: { value: "Banking" } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    expect(await screen.findByText("Banking")).toBeTruthy();

    // Cipher creation + edit + delete
    fireEvent.click(screen.getByRole("button", { name: "New item" }));
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Git Forge" } });
    fireEvent.change(screen.getByLabelText("Username"), { target: { value: "dev" } });
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "forge-pw-456" } });
    fireEvent.click(screen.getByRole("button", { name: "Create item" }));
    const gitForgeItem = await screen.findByText("Git Forge");

    fireEvent.click(gitForgeItem);
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Git Forge Updated" } });
    fireEvent.click(screen.getByRole("button", { name: "Save changes" }));
    expect(await screen.findByRole("heading", { name: "Git Forge Updated" })).toBeTruthy();

    fireEvent.click(screen.getAllByText("Git Forge Updated")[0]);
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => {
      expect(screen.queryByText("Git Forge Updated")).toBeNull();
    });

    // Attachment upload, download, delete
    const fileInput = screen.getByLabelText("Upload attachment") as HTMLInputElement;
    const testFile = new File([new TextEncoder().encode("backup-key")], "recovery.txt", {
      type: "text/plain",
    });
    fireEvent.change(fileInput, { target: { files: [testFile] } });
    expect(await screen.findByText("recovery.txt")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Download" }));
    await waitFor(() => {
      expect(createObjectUrlMock).toHaveBeenCalledTimes(1);
    });

    const deleteButtons = screen.getAllByRole("button", { name: "Delete" });
    fireEvent.click(deleteButtons[deleteButtons.length - 1]);
    await waitFor(() => {
      expect(screen.queryByText("recovery.txt")).toBeNull();
    });

    // Trigger 503 STORAGE_READ_ONLY banner (modal closes automatically)
    simulateReadOnly = true;
    fireEvent.click(screen.getByRole("button", { name: "New item" }));
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Blocked" } });
    fireEvent.click(screen.getByRole("button", { name: "Create item" }));
    const roBanner = await screen.findByTestId("storage-readonly-banner");
    expect(roBanner.textContent).toContain("STORAGE_READ_ONLY");
    expect(screen.queryByRole("dialog")).toBeNull();

    assertNoSecretsInWebStorage([
      masterPw,
      "s3cr3t-vault-pw",
      "JBSWY3DPEHPK3PXP",
      "forge-pw-456",
    ]);

    // Lock returns to Locked state
    fireEvent.click(screen.getByRole("button", { name: "Lock vault" }));
    expect(await screen.findByText("Vault locked")).toBeTruthy();

    Object.defineProperty(URL, "createObjectURL", { configurable: true, writable: true, value: origCreateObjectUrl });
    Object.defineProperty(URL, "revokeObjectURL", { configurable: true, writable: true, value: origRevokeObjectUrl });
  });

  it("renders Persistent Version Mismatch overlay when WebVersionCheck exhausts reloads", async () => {
    window.sessionStorage.setItem(
      "nomido:version-reloads",
      JSON.stringify({ build: "2026.2.0", count: 2 }),
    );
    vi.stubGlobal(
      "fetch",
      vi.fn().mockImplementation((input: RequestInfo | URL) => {
        const url = getRequestUrl(input);
        if (url === "/api/config") {
          return Promise.resolve(jsonResponse({ nomidocloud: { hubAuthMode: "hub_only", hubUrl: null, hubNasIdentifier: null } }));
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

    render(<App />);
    const outcome = await manager.checkNow();
    expect(outcome).toBe("persistent-mismatch");

    const overlay = await screen.findByTestId("version-mismatch-overlay");
    expect(overlay.textContent).toContain("2026.1.0");
    expect(overlay.textContent).toContain("2026.2.0");
    const statusLink = screen.getByRole("link", { name: /Home status on Portal/i });
    expect(statusLink.getAttribute("href")).toBe("https://nomidocloud.com/homes/home-77");
  });
});
