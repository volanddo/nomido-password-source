import { argon2idAsync } from "@noble/hashes/argon2";

export const KDF_TYPE_PBKDF2_SHA256 = 0;
export const KDF_TYPE_ARGON2ID = 1;

export const ENC_TYPE_AES_CBC_256_HMAC_SHA256 = 2;
export const ENC_TYPE_RSA_2048_OAEP_SHA256 = 3;
export const ENC_TYPE_RSA_2048_OAEP_SHA1 = 4;

const SYM_KEY_BYTES = 64;
const KEY_PART_BYTES = 32;
const AES_BLOCK_BYTES = 16;
const HMAC_BYTES = 32;

export type KdfConfig = {
  kdfType: number;
  iterations: number;
  memory?: number | null;
  parallelism?: number | null;
};

export type SymKey = {
  encKey: Uint8Array;
  macKey: Uint8Array;
  raw: Uint8Array;
};

export type OrgKeyInput = {
  id: string;
  key?: string | null;
};

export type SetPasswordKeys = {
  wrappedUserKey: string;
  publicKey: string;
  encryptedPrivateKey: string;
};

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder("utf-8", { fatal: true });

function utf8Encode(value: string): Uint8Array<ArrayBuffer> {
  const encoded = textEncoder.encode(value);
  const copy = new Uint8Array(encoded.byteLength);
  copy.set(encoded);
  return copy;
}

function utf8Decode(bytes: Uint8Array): string {
  return textDecoder.decode(bytes);
}

function toBuf(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy;
}

function concatBytes(...parts: Uint8Array[]): Uint8Array<ArrayBuffer> {
  const total = parts.reduce((sum, part) => sum + part.byteLength, 0);
  const out = new Uint8Array(total);
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.byteLength;
  }
  return out;
}

export function bytesToBase64(bytes: Uint8Array): string {
  if (bytes.byteLength === 0) {
    return "";
  }
  const chunkSize = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.byteLength; i += chunkSize) {
    const chunk = bytes.subarray(i, i + chunkSize);
    binary += String.fromCharCode(...chunk);
  }
  return globalThis.btoa(binary);
}

export function base64ToBytes(b64: string): Uint8Array {
  if (b64.length === 0) {
    return new Uint8Array(0);
  }
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(b64) || b64.length % 4 !== 0) {
    throw new Error("Invalid base64 encoding");
  }
  const binary = globalThis.atob(b64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

export function constantTimeEqual(a: Uint8Array, b: Uint8Array): boolean {
  if (a.byteLength !== b.byteLength) {
    return false;
  }
  let diff = 0;
  for (let i = 0; i < a.byteLength; i += 1) {
    diff |= a[i] ^ b[i];
  }
  return diff === 0;
}

export function symKeyFromBytes(raw: Uint8Array): SymKey {
  if (raw.byteLength !== SYM_KEY_BYTES) {
    throw new Error(
      `Invalid symmetric key length: expected ${SYM_KEY_BYTES} bytes, got ${raw.byteLength}`,
    );
  }
  const copy = toBuf(raw);
  return {
    encKey: copy.slice(0, KEY_PART_BYTES),
    macKey: copy.slice(KEY_PART_BYTES, SYM_KEY_BYTES),
    raw: copy,
  };
}

export function generateSymKey(): SymKey {
  const raw = new Uint8Array(SYM_KEY_BYTES);
  globalThis.crypto.getRandomValues(raw);
  return symKeyFromBytes(raw);
}

export async function deriveMasterKey(
  password: string,
  email: string,
  kdf: KdfConfig,
): Promise<Uint8Array> {
  const normalizedEmail = email.trim().toLowerCase();
  if (!normalizedEmail) {
    throw new Error("Email salt is required for key derivation");
  }
  if (!Number.isInteger(kdf.iterations) || kdf.iterations < 1) {
    throw new Error("KDF iterations must be a positive integer");
  }

  const passwordBytes = utf8Encode(password);
  const emailBytes = utf8Encode(normalizedEmail);

  if (kdf.kdfType === KDF_TYPE_PBKDF2_SHA256) {
    const baseKey = await globalThis.crypto.subtle.importKey(
      "raw",
      passwordBytes,
      "PBKDF2",
      false,
      ["deriveBits"],
    );
    const bits = await globalThis.crypto.subtle.deriveBits(
      {
        name: "PBKDF2",
        salt: emailBytes,
        iterations: kdf.iterations,
        hash: "SHA-256",
      },
      baseKey,
      256,
    );
    return new Uint8Array(bits);
  }

  if (kdf.kdfType === KDF_TYPE_ARGON2ID) {
    const memoryMb = kdf.memory;
    const parallelism = kdf.parallelism;
    if (typeof memoryMb !== "number" || !Number.isInteger(memoryMb) || memoryMb < 1) {
      throw new Error("Argon2id memory (MB) must be a positive integer");
    }
    if (
      typeof parallelism !== "number" ||
      !Number.isInteger(parallelism) ||
      parallelism < 1
    ) {
      throw new Error("Argon2id parallelism must be a positive integer");
    }

    const saltHash = new Uint8Array(
      await globalThis.crypto.subtle.digest("SHA-256", emailBytes),
    );
    const derived = await argon2idAsync(passwordBytes, saltHash, {
      t: kdf.iterations,
      m: memoryMb * 1024,
      p: parallelism,
      dkLen: 32,
    });
    return new Uint8Array(derived);
  }

  throw new Error(`Unsupported KDF type: ${kdf.kdfType}`);
}

export async function deriveMasterPasswordHash(
  masterKey: Uint8Array,
  password: string,
): Promise<string> {
  if (masterKey.byteLength !== KEY_PART_BYTES) {
    throw new Error(
      `Invalid master key length: expected ${KEY_PART_BYTES} bytes, got ${masterKey.byteLength}`,
    );
  }
  const baseKey = await globalThis.crypto.subtle.importKey(
    "raw",
    toBuf(masterKey),
    "PBKDF2",
    false,
    ["deriveBits"],
  );
  const bits = await globalThis.crypto.subtle.deriveBits(
    {
      name: "PBKDF2",
      salt: utf8Encode(password),
      iterations: 1,
      hash: "SHA-256",
    },
    baseKey,
    256,
  );
  return bytesToBase64(new Uint8Array(bits));
}

async function hkdfExpandSha256(
  prk: Uint8Array,
  info: Uint8Array,
  lengthBytes: number,
): Promise<Uint8Array> {
  const hmacKey = await globalThis.crypto.subtle.importKey(
    "raw",
    toBuf(prk),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const blocks = Math.ceil(lengthBytes / HMAC_BYTES);
  const out = new Uint8Array(blocks * HMAC_BYTES);
  let prev: Uint8Array = new Uint8Array(0);
  for (let counter = 1; counter <= blocks; counter += 1) {
    const input = concatBytes(prev, info, new Uint8Array([counter]));
    const sig = new Uint8Array(
      await globalThis.crypto.subtle.sign("HMAC", hmacKey, input),
    );
    out.set(sig, (counter - 1) * HMAC_BYTES);
    prev = sig;
  }
  return out.slice(0, lengthBytes);
}

export async function stretchKey(masterKey: Uint8Array): Promise<SymKey> {
  if (masterKey.byteLength !== KEY_PART_BYTES) {
    throw new Error(
      `Invalid master key length: expected ${KEY_PART_BYTES} bytes, got ${masterKey.byteLength}`,
    );
  }
  const encKey = await hkdfExpandSha256(masterKey, utf8Encode("enc"), KEY_PART_BYTES);
  const macKey = await hkdfExpandSha256(masterKey, utf8Encode("mac"), KEY_PART_BYTES);
  return symKeyFromBytes(concatBytes(encKey, macKey));
}

async function computeHmacSha256(
  macKey: Uint8Array,
  iv: Uint8Array,
  ciphertext: Uint8Array,
): Promise<Uint8Array> {
  const hmacKey = await globalThis.crypto.subtle.importKey(
    "raw",
    toBuf(macKey),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const sig = await globalThis.crypto.subtle.sign(
    "HMAC",
    hmacKey,
    concatBytes(iv, ciphertext),
  );
  return new Uint8Array(sig);
}

async function aesCbcEncryptWithMac(
  plaintext: Uint8Array,
  key: SymKey,
): Promise<{ iv: Uint8Array; ciphertext: Uint8Array; mac: Uint8Array }> {
  const iv = new Uint8Array(AES_BLOCK_BYTES);
  globalThis.crypto.getRandomValues(iv);

  const aesKey = await globalThis.crypto.subtle.importKey(
    "raw",
    toBuf(key.encKey),
    { name: "AES-CBC" },
    false,
    ["encrypt"],
  );
  const ciphertext = new Uint8Array(
    await globalThis.crypto.subtle.encrypt(
      { name: "AES-CBC", iv: toBuf(iv) },
      aesKey,
      toBuf(plaintext),
    ),
  );
  const mac = await computeHmacSha256(key.macKey, iv, ciphertext);
  return { iv, ciphertext, mac };
}

async function verifyMacThenDecrypt(
  key: SymKey,
  iv: Uint8Array,
  ciphertext: Uint8Array,
  mac: Uint8Array,
): Promise<Uint8Array> {
  if (iv.byteLength !== AES_BLOCK_BYTES) {
    throw new Error(`Invalid IV length: expected ${AES_BLOCK_BYTES} bytes`);
  }
  if (mac.byteLength !== HMAC_BYTES) {
    throw new Error(`Invalid MAC length: expected ${HMAC_BYTES} bytes`);
  }
  if (
    ciphertext.byteLength < AES_BLOCK_BYTES ||
    ciphertext.byteLength % AES_BLOCK_BYTES !== 0
  ) {
    throw new Error("Invalid AES-CBC ciphertext length");
  }

  const expectedMac = await computeHmacSha256(key.macKey, iv, ciphertext);
  if (!constantTimeEqual(expectedMac, mac)) {
    throw new Error("Ciphertext authentication failed (HMAC mismatch)");
  }

  const aesKey = await globalThis.crypto.subtle.importKey(
    "raw",
    toBuf(key.encKey),
    { name: "AES-CBC" },
    false,
    ["decrypt"],
  );
  const plaintext = await globalThis.crypto.subtle.decrypt(
    { name: "AES-CBC", iv: toBuf(iv) },
    aesKey,
    toBuf(ciphertext),
  );
  return new Uint8Array(plaintext);
}

function parseEncType2CipherString(cipherString: string): {
  iv: Uint8Array;
  ciphertext: Uint8Array;
  mac: Uint8Array;
} {
  const dotIdx = cipherString.indexOf(".");
  if (dotIdx === -1) {
    throw new Error("Invalid cipher string: missing encryption type prefix");
  }
  const encType = Number(cipherString.slice(0, dotIdx));
  if (encType !== ENC_TYPE_AES_CBC_256_HMAC_SHA256) {
    throw new Error(`Unsupported cipher string encryption type: ${encType}`);
  }
  const parts = cipherString.slice(dotIdx + 1).split("|");
  if (parts.length !== 3 || parts.some((p) => p.length === 0)) {
    throw new Error("Invalid EncType 2 cipher string format");
  }
  return {
    iv: base64ToBytes(parts[0]),
    ciphertext: base64ToBytes(parts[1]),
    mac: base64ToBytes(parts[2]),
  };
}

export async function encryptCipherBytes(
  plaintext: Uint8Array,
  key: SymKey,
): Promise<string> {
  const { iv, ciphertext, mac } = await aesCbcEncryptWithMac(plaintext, key);
  return `${ENC_TYPE_AES_CBC_256_HMAC_SHA256}.${bytesToBase64(iv)}|${bytesToBase64(ciphertext)}|${bytesToBase64(mac)}`;
}

export async function decryptCipherBytes(
  cipherString: string,
  key: SymKey,
): Promise<Uint8Array> {
  const { iv, ciphertext, mac } = parseEncType2CipherString(cipherString);
  return verifyMacThenDecrypt(key, iv, ciphertext, mac);
}

export async function encryptString(
  plaintext: string,
  key: SymKey,
): Promise<string> {
  return encryptCipherBytes(utf8Encode(plaintext), key);
}

export async function decryptString(
  cipherString: string,
  key: SymKey,
): Promise<string> {
  const plainBytes = await decryptCipherBytes(cipherString, key);
  return utf8Decode(plainBytes);
}

export async function encryptBytes(
  plaintext: Uint8Array,
  key: SymKey,
): Promise<Uint8Array> {
  const { iv, ciphertext, mac } = await aesCbcEncryptWithMac(plaintext, key);
  return concatBytes(
    new Uint8Array([ENC_TYPE_AES_CBC_256_HMAC_SHA256]),
    iv,
    mac,
    ciphertext,
  );
}

export async function decryptBytes(
  encryptedBuffer: Uint8Array,
  key: SymKey,
): Promise<Uint8Array> {
  const minLength = 1 + AES_BLOCK_BYTES + HMAC_BYTES + AES_BLOCK_BYTES;
  if (encryptedBuffer.byteLength < minLength) {
    throw new Error("Invalid encrypted binary attachment length");
  }
  const encType = encryptedBuffer[0];
  if (encType !== ENC_TYPE_AES_CBC_256_HMAC_SHA256) {
    throw new Error(`Unsupported binary attachment encryption type: ${encType}`);
  }
  const iv = encryptedBuffer.subarray(1, 1 + AES_BLOCK_BYTES);
  const mac = encryptedBuffer.subarray(
    1 + AES_BLOCK_BYTES,
    1 + AES_BLOCK_BYTES + HMAC_BYTES,
  );
  const ciphertext = encryptedBuffer.subarray(1 + AES_BLOCK_BYTES + HMAC_BYTES);
  return verifyMacThenDecrypt(key, iv, ciphertext, mac);
}

export async function createSetPasswordKeys(
  masterKey: Uint8Array,
): Promise<SetPasswordKeys> {
  const stretched = await stretchKey(masterKey);
  const userKey = generateSymKey();
  const wrappedUserKey = await encryptCipherBytes(userKey.raw, stretched);

  const keyPair = await globalThis.crypto.subtle.generateKey(
    {
      name: "RSA-OAEP",
      modulusLength: 2048,
      publicExponent: new Uint8Array([0x01, 0x00, 0x01]),
      hash: "SHA-1",
    },
    true,
    ["encrypt", "decrypt"],
  );

  const spki = new Uint8Array(
    await globalThis.crypto.subtle.exportKey("spki", keyPair.publicKey),
  );
  const pkcs8 = new Uint8Array(
    await globalThis.crypto.subtle.exportKey("pkcs8", keyPair.privateKey),
  );
  const encryptedPrivateKey = await encryptCipherBytes(pkcs8, userKey);

  return {
    wrappedUserKey,
    publicKey: bytesToBase64(spki),
    encryptedPrivateKey,
  };
}

export async function unwrapUserKey(
  encryptedUserKey: string,
  stretched: SymKey,
): Promise<SymKey> {
  const raw = await decryptCipherBytes(encryptedUserKey, stretched);
  return symKeyFromBytes(raw);
}

function parseRsaCipherString(cipherString: string): {
  hash: "SHA-1" | "SHA-256";
  ciphertext: Uint8Array;
} {
  const dotIdx = cipherString.indexOf(".");
  if (dotIdx === -1) {
    throw new Error("Invalid RSA cipher string: missing encryption type prefix");
  }
  const encType = Number(cipherString.slice(0, dotIdx));
  const payload = cipherString.slice(dotIdx + 1).split("|")[0];
  if (!payload) {
    throw new Error("Invalid RSA cipher string: empty ciphertext");
  }
  if (encType === ENC_TYPE_RSA_2048_OAEP_SHA1) {
    return { hash: "SHA-1", ciphertext: base64ToBytes(payload) };
  }
  if (encType === ENC_TYPE_RSA_2048_OAEP_SHA256) {
    return { hash: "SHA-256", ciphertext: base64ToBytes(payload) };
  }
  throw new Error(`Unsupported RSA encryption type: ${encType}`);
}

export async function unwrapOrgKeys(
  profileOrgs: OrgKeyInput[],
  encryptedPrivateKey: string,
  userKey: SymKey,
): Promise<Map<string, SymKey>> {
  const orgKeys = new Map<string, SymKey>();
  const pending = profileOrgs.filter(
    (org) => typeof org.key === "string" && org.key.trim().length > 0,
  );
  if (pending.length === 0) {
    return orgKeys;
  }

  const pkcs8Bytes = await decryptCipherBytes(encryptedPrivateKey, userKey);
  const rsaKeyCache = new Map<"SHA-1" | "SHA-256", CryptoKey>();

  const getPrivateKey = async (hash: "SHA-1" | "SHA-256"): Promise<CryptoKey> => {
    const cached = rsaKeyCache.get(hash);
    if (cached) {
      return cached;
    }
    const imported = await globalThis.crypto.subtle.importKey(
      "pkcs8",
      toBuf(pkcs8Bytes),
      { name: "RSA-OAEP", hash },
      false,
      ["decrypt"],
    );
    rsaKeyCache.set(hash, imported);
    return imported;
  };

  for (const org of pending) {
    const { hash, ciphertext } = parseRsaCipherString(org.key as string);
    const rsaKey = await getPrivateKey(hash);
    const decryptedRaw = new Uint8Array(
      await globalThis.crypto.subtle.decrypt(
        { name: "RSA-OAEP" },
        rsaKey,
        toBuf(ciphertext),
      ),
    );
    orgKeys.set(org.id, symKeyFromBytes(decryptedRaw));
  }

  return orgKeys;
}
