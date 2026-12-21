import { argon2id } from "@noble/hashes/argon2";
import { expand } from "@noble/hashes/hkdf";
import { pbkdf2 } from "@noble/hashes/pbkdf2";
import { sha256 } from "@noble/hashes/sha2";
import { afterEach, describe, expect, it, vi } from "vitest";
import { generateTotp } from "../crypto/totp";
import {
  ENC_TYPE_AES_CBC_256_HMAC_SHA256,
  ENC_TYPE_RSA_2048_OAEP_SHA1,
  ENC_TYPE_RSA_2048_OAEP_SHA256,
  KDF_TYPE_ARGON2ID,
  KDF_TYPE_PBKDF2_SHA256,
  base64ToBytes,
  bytesToBase64,
  constantTimeEqual,
  createSetPasswordKeys,
  decryptBytes,
  decryptString,
  deriveMasterKey,
  deriveMasterPasswordHash,
  encryptBytes,
  encryptString,
  generateSymKey,
  stretchKey,
  unwrapOrgKeys,
  unwrapUserKey,
} from "../crypto/vaultCrypto";

const utf8 = new TextEncoder();

function flipFirstBitInBase64(b64: string): string {
  const bytes = base64ToBytes(b64);
  bytes[0] ^= 0x01;
  return bytesToBase64(bytes);
}

describe("vaultCrypto KDF & key stretching", () => {
  it("derives PBKDF2-SHA256 master key and master password hash matching @noble/hashes reference", async () => {
    const password = "correct-horse-battery-staple";
    const email = "  Alice@Example.COM ";
    const masterKey = await deriveMasterKey(password, email, {
      kdfType: KDF_TYPE_PBKDF2_SHA256,
      iterations: 100_000,
    });

    const expectedKey = pbkdf2(sha256, utf8.encode(password), utf8.encode("alice@example.com"), {
      c: 100_000,
      dkLen: 32,
    });
    expect(constantTimeEqual(masterKey, expectedKey)).toBe(true);

    const passwordHash = await deriveMasterPasswordHash(masterKey, password);
    const expectedHashBytes = pbkdf2(sha256, expectedKey, utf8.encode(password), {
      c: 1,
      dkLen: 32,
    });
    expect(passwordHash).toBe(bytesToBase64(expectedHashBytes));
  });

  it("derives Argon2id master key using SHA-256(lowercase email) salt and MiB memory", async () => {
    const password = "argon2-master-password";
    const email = "Bob@Nomidocloud.Test";
    const masterKey = await deriveMasterKey(password, email, {
      kdfType: KDF_TYPE_ARGON2ID,
      iterations: 2,
      memory: 16,
      parallelism: 1,
    });

    const emailSha256 = sha256(utf8.encode("bob@nomidocloud.test"));
    const expected = argon2id(utf8.encode(password), emailSha256, {
      t: 2,
      m: 16 * 1024,
      p: 1,
      dkLen: 32,
    });
    expect(constantTimeEqual(masterKey, expected)).toBe(true);
  });

  it("rejects invalid KDF parameters", async () => {
    await expect(
      deriveMasterKey("pw", "", { kdfType: KDF_TYPE_PBKDF2_SHA256, iterations: 100_000 }),
    ).rejects.toThrow(/Email salt/);
    await expect(
      deriveMasterKey("pw", "a@b.c", { kdfType: KDF_TYPE_PBKDF2_SHA256, iterations: 0 }),
    ).rejects.toThrow(/positive integer/);
    await expect(
      deriveMasterKey("pw", "a@b.c", {
        kdfType: KDF_TYPE_ARGON2ID,
        iterations: 2,
        memory: null,
        parallelism: 1,
      }),
    ).rejects.toThrow(/memory/);
    await expect(
      deriveMasterKey("pw", "a@b.c", { kdfType: 99, iterations: 1 }),
    ).rejects.toThrow(/Unsupported KDF/);
  });

  it("stretches 32-byte master key into 64-byte SymKey via RFC 5869 HKDF-Expand", async () => {
    const masterKey = new Uint8Array(32).fill(0x42);
    const stretched = await stretchKey(masterKey);

    const expectedEnc = expand(sha256, masterKey, utf8.encode("enc"), 32);
    const expectedMac = expand(sha256, masterKey, utf8.encode("mac"), 32);

    expect(stretched.raw.byteLength).toBe(64);
    expect(constantTimeEqual(stretched.encKey, expectedEnc)).toBe(true);
    expect(constantTimeEqual(stretched.macKey, expectedMac)).toBe(true);
    expect(constantTimeEqual(stretched.raw.slice(0, 32), expectedEnc)).toBe(true);
    expect(constantTimeEqual(stretched.raw.slice(32, 64), expectedMac)).toBe(true);
  });
});

describe("vaultCrypto key hierarchy & RSA-OAEP org unwrapping", () => {
  it("creates set-password keys, unwraps userKey, and unwraps RSA-OAEP org keys", async () => {
    const masterKey = await deriveMasterKey("VaultPass#2026", "user@nomidocloud.com", {
      kdfType: KDF_TYPE_PBKDF2_SHA256,
      iterations: 10_000,
    });
    const stretched = await stretchKey(masterKey);
    const created = await createSetPasswordKeys(masterKey);

    expect(created.wrappedUserKey.startsWith("2.")).toBe(true);
    expect(created.encryptedPrivateKey.startsWith("2.")).toBe(true);
    expect(created.publicKey.length).toBeGreaterThan(200);

    const userKey = await unwrapUserKey(created.wrappedUserKey, stretched);
    expect(userKey.raw.byteLength).toBe(64);

    // Import SPKI publicKey and encrypt an organization SymKey with RSA-OAEP SHA-1 (EncType 4)
    const spkiBytes = base64ToBytes(created.publicKey);
    const rsaPubSha1 = await globalThis.crypto.subtle.importKey(
      "spki",
      new Uint8Array(spkiBytes),
      { name: "RSA-OAEP", hash: "SHA-1" },
      false,
      ["encrypt"],
    );
    const orgKey1 = generateSymKey();
    const ct1 = new Uint8Array(
      await globalThis.crypto.subtle.encrypt(
        { name: "RSA-OAEP" },
        rsaPubSha1,
        new Uint8Array(orgKey1.raw),
      ),
    );

    // Also test EncType 3 (RSA-OAEP SHA-256)
    const rsaPubSha256 = await globalThis.crypto.subtle.importKey(
      "spki",
      new Uint8Array(spkiBytes),
      { name: "RSA-OAEP", hash: "SHA-256" },
      false,
      ["encrypt"],
    );
    const orgKey2 = generateSymKey();
    const ct2 = new Uint8Array(
      await globalThis.crypto.subtle.encrypt(
        { name: "RSA-OAEP" },
        rsaPubSha256,
        new Uint8Array(orgKey2.raw),
      ),
    );

    const orgMap = await unwrapOrgKeys(
      [
        {
          id: "org-sha1",
          key: `${ENC_TYPE_RSA_2048_OAEP_SHA1}.${bytesToBase64(ct1)}`,
        },
        {
          id: "org-sha256",
          key: `${ENC_TYPE_RSA_2048_OAEP_SHA256}.${bytesToBase64(ct2)}`,
        },
        { id: "org-empty", key: null },
      ],
      created.encryptedPrivateKey,
      userKey,
    );

    expect(orgMap.size).toBe(2);
    expect(constantTimeEqual(orgMap.get("org-sha1")!.raw, orgKey1.raw)).toBe(true);
    expect(constantTimeEqual(orgMap.get("org-sha256")!.raw, orgKey2.raw)).toBe(true);
  });

  it("returns empty map when no organization keys are present", async () => {
    const userKey = generateSymKey();
    const orgMap = await unwrapOrgKeys([{ id: "org-none", key: "" }], "", userKey);
    expect(orgMap.size).toBe(0);
  });
});

describe("vaultCrypto EncType 2 encryption & SEC-1 MAC-before-decrypt", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("roundtrips strings including empty string and UTF-8 emoji", async () => {
    const key = generateSymKey();
    for (const sample of ["", "hello world", "Nomidocloud 🔐🔑 — äöü 日本語"]) {
      const cipherString = await encryptString(sample, key);
      expect(cipherString.startsWith(`${ENC_TYPE_AES_CBC_256_HMAC_SHA256}.`)).toBe(true);
      const decrypted = await decryptString(cipherString, key);
      expect(decrypted).toBe(sample);
    }
  });

  it("roundtrips binary attachments in EncArrayBuffer format", async () => {
    const key = generateSymKey();
    const payload = new Uint8Array([0, 1, 2, 3, 255, 128, 64, 32, 16, 8, 4, 2, 1]);
    const encrypted = await encryptBytes(payload, key);
    expect(encrypted[0]).toBe(ENC_TYPE_AES_CBC_256_HMAC_SHA256);
    expect(encrypted.byteLength).toBe(1 + 16 + 32 + 16);

    const decrypted = await decryptBytes(encrypted, key);
    expect(constantTimeEqual(decrypted, payload)).toBe(true);

    const emptyDecrypted = await decryptBytes(
      await encryptBytes(new Uint8Array(0), key),
      key,
    );
    expect(emptyDecrypted.byteLength).toBe(0);
  });

  it("SEC-1: rejects tampered MAC, IV, ciphertext, or wrong key BEFORE calling AES-CBC decrypt (strings)", async () => {
    const key = generateSymKey();
    const wrongKey = generateSymKey();
    const cipherString = await encryptString("top-secret-password", key);
    const [ivB64, ctB64, macB64] = cipherString.slice(2).split("|");

    const tamperedMac = `2.${ivB64}|${ctB64}|${flipFirstBitInBase64(macB64)}`;
    const tamperedIv = `2.${flipFirstBitInBase64(ivB64)}|${ctB64}|${macB64}`;
    const tamperedCt = `2.${ivB64}|${flipFirstBitInBase64(ctB64)}|${macB64}`;

    const decryptSpy = vi.spyOn(globalThis.crypto.subtle, "decrypt");

    await expect(decryptString(tamperedMac, key)).rejects.toThrow(/HMAC/);
    await expect(decryptString(tamperedIv, key)).rejects.toThrow(/HMAC/);
    await expect(decryptString(tamperedCt, key)).rejects.toThrow(/HMAC/);
    await expect(decryptString(cipherString, wrongKey)).rejects.toThrow(/HMAC/);
    await expect(unwrapUserKey(tamperedMac, key)).rejects.toThrow(/HMAC/);

    expect(decryptSpy).not.toHaveBeenCalled();
  });

  it("SEC-1: rejects tampered MAC, IV, ciphertext, or wrong key BEFORE calling AES-CBC decrypt (attachments)", async () => {
    const key = generateSymKey();
    const wrongKey = generateSymKey();
    const encrypted = await encryptBytes(new Uint8Array([10, 20, 30, 40]), key);

    const tamperedIv = encrypted.slice();
    tamperedIv[1] ^= 0x01;

    const tamperedMac = encrypted.slice();
    tamperedMac[17] ^= 0x01;

    const tamperedCt = encrypted.slice();
    tamperedCt[49] ^= 0x01;

    const decryptSpy = vi.spyOn(globalThis.crypto.subtle, "decrypt");

    await expect(decryptBytes(tamperedIv, key)).rejects.toThrow(/HMAC/);
    await expect(decryptBytes(tamperedMac, key)).rejects.toThrow(/HMAC/);
    await expect(decryptBytes(tamperedCt, key)).rejects.toThrow(/HMAC/);
    await expect(decryptBytes(encrypted, wrongKey)).rejects.toThrow(/HMAC/);

    expect(decryptSpy).not.toHaveBeenCalled();
  });
});

describe("RFC 6238 TOTP generator", () => {
  // RFC 6238 Appendix B secrets
  const sha1Secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"; // "12345678901234567890"
  const sha256Secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA===="; // 32 bytes
  const sha512Secret =
    "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNA==";

  const vectors: Array<{
    timeSec: number;
    algo: "SHA1" | "SHA256" | "SHA512";
    secret: string;
    expected: string;
  }> = [
    { timeSec: 59, algo: "SHA1", secret: sha1Secret, expected: "94287082" },
    { timeSec: 59, algo: "SHA256", secret: sha256Secret, expected: "46119246" },
    { timeSec: 59, algo: "SHA512", secret: sha512Secret, expected: "90693936" },
    { timeSec: 1111111109, algo: "SHA1", secret: sha1Secret, expected: "07081804" },
    { timeSec: 1111111109, algo: "SHA256", secret: sha256Secret, expected: "68084774" },
    { timeSec: 1111111109, algo: "SHA512", secret: sha512Secret, expected: "25091201" },
    { timeSec: 1234567890, algo: "SHA1", secret: sha1Secret, expected: "89005924" },
    { timeSec: 2000000000, algo: "SHA1", secret: sha1Secret, expected: "69279037" },
    { timeSec: 20000000000, algo: "SHA1", secret: sha1Secret, expected: "65353130" },
  ];

  it("matches all RFC 6238 Appendix B test vectors for SHA1, SHA256, and SHA512", async () => {
    for (const vec of vectors) {
      const uri = `otpauth://totp/Nomidocloud:user@example.com?secret=${encodeURIComponent(vec.secret)}&algorithm=${vec.algo}&digits=8&period=30`;
      const result = await generateTotp(uri, vec.timeSec * 1000);
      expect(result).not.toBeNull();
      expect(result!.code).toBe(vec.expected);
      expect(result!.period).toBe(30);
    }
  });

  it("supports raw Base32 secrets with spaces/lowercase and computes remaining seconds", async () => {
    const spaced = "gezd gnbv gy3t qojq gezd gnbv gy3t qojq";
    const result = await generateTotp(spaced, 59_000);
    expect(result).toEqual({
      code: "287082",
      period: 30,
      remaining: 1,
    });
  });

  it("returns null for empty, HOTP, invalid Base32, or unsupported algorithms", async () => {
    expect(await generateTotp("   ")).toBeNull();
    expect(
      await generateTotp("otpauth://hotp/Test?secret=GEZDGNBVGY3TQOJQ"),
    ).toBeNull();
    expect(await generateTotp("INVALID!19")).toBeNull();
    expect(
      await generateTotp(
        "otpauth://totp/Test?secret=GEZDGNBVGY3TQOJQ&algorithm=MD5",
      ),
    ).toBeNull();
  });
});
