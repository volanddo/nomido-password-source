export type TotpAlgorithm = "SHA-1" | "SHA-256" | "SHA-512";

export type TotpCode = {
  code: string;
  period: number;
  remaining: number;
};

type ParsedTotpConfig = {
  secret: Uint8Array;
  algorithm: TotpAlgorithm;
  digits: number;
  period: number;
};

const BASE32_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const DEFAULT_PERIOD = 30;
const DEFAULT_DIGITS = 6;

function decodeBase32(input: string): Uint8Array | null {
  const cleaned = input.replace(/[\s-]+/g, "").replace(/=+$/, "").toUpperCase();
  if (cleaned.length === 0) {
    return null;
  }

  let bits = 0;
  let value = 0;
  const bytes: number[] = [];

  for (let i = 0; i < cleaned.length; i += 1) {
    const idx = BASE32_ALPHABET.indexOf(cleaned[i]);
    if (idx === -1) {
      return null;
    }
    value = (value << 5) | idx;
    bits += 5;
    if (bits >= 8) {
      bytes.push((value >>> (bits - 8)) & 0xff);
      bits -= 8;
    }
  }

  if (bytes.length === 0) {
    return null;
  }
  return new Uint8Array(bytes);
}

function parseAlgorithm(raw: string | null): TotpAlgorithm | null {
  if (!raw) {
    return "SHA-1";
  }
  switch (raw.trim().toUpperCase()) {
    case "SHA1":
    case "SHA-1":
      return "SHA-1";
    case "SHA256":
    case "SHA-256":
      return "SHA-256";
    case "SHA512":
    case "SHA-512":
      return "SHA-512";
    default:
      return null;
  }
}

function parseTotpInput(secretOrUri: string): ParsedTotpConfig | null {
  const trimmed = secretOrUri.trim();
  if (!trimmed) {
    return null;
  }

  if (/^otpauth:\/\//i.test(trimmed)) {
    let parsed: URL;
    try {
      parsed = new URL(trimmed);
    } catch {
      return null;
    }
    if (parsed.hostname.toLowerCase() !== "totp") {
      return null;
    }
    const secretParam = parsed.searchParams.get("secret");
    if (!secretParam) {
      return null;
    }
    const secret = decodeBase32(secretParam);
    if (!secret) {
      return null;
    }

    const algorithm = parseAlgorithm(parsed.searchParams.get("algorithm"));
    if (!algorithm) {
      return null;
    }

    const digitsParam = parsed.searchParams.get("digits");
    const digits = digitsParam === null ? DEFAULT_DIGITS : Number(digitsParam);
    if (!Number.isInteger(digits) || digits < 5 || digits > 10) {
      return null;
    }

    const periodParam = parsed.searchParams.get("period");
    const period = periodParam === null ? DEFAULT_PERIOD : Number(periodParam);
    if (!Number.isInteger(period) || period < 1) {
      return null;
    }

    return { secret, algorithm, digits, period };
  }

  const secret = decodeBase32(trimmed);
  if (!secret) {
    return null;
  }
  return {
    secret,
    algorithm: "SHA-1",
    digits: DEFAULT_DIGITS,
    period: DEFAULT_PERIOD,
  };
}

function encodeCounter64BE(counter: number): Uint8Array<ArrayBuffer> {
  const buf = new ArrayBuffer(8);
  const view = new DataView(buf);
  const hi = Math.floor(counter / 0x100000000);
  const lo = counter >>> 0;
  view.setUint32(0, hi, false);
  view.setUint32(4, lo, false);
  return new Uint8Array(buf);
}

export async function generateTotp(
  secretOrUri: string,
  nowMs: number = Date.now(),
): Promise<TotpCode | null> {
  const config = parseTotpInput(secretOrUri);
  if (!config) {
    return null;
  }

  const nowSeconds = Math.floor(nowMs / 1000);
  const counter = Math.floor(nowSeconds / config.period);
  const elapsed = ((nowSeconds % config.period) + config.period) % config.period;
  const remaining = config.period - elapsed;

  const secretCopy = new Uint8Array(config.secret.byteLength);
  secretCopy.set(config.secret);

  const hmacKey = await globalThis.crypto.subtle.importKey(
    "raw",
    secretCopy,
    { name: "HMAC", hash: config.algorithm },
    false,
    ["sign"],
  );
  const digest = new Uint8Array(
    await globalThis.crypto.subtle.sign(
      "HMAC",
      hmacKey,
      encodeCounter64BE(counter),
    ),
  );

  const offset = digest[digest.length - 1] & 0x0f;
  const binary =
    ((digest[offset] & 0x7f) << 24) |
    ((digest[offset + 1] & 0xff) << 16) |
    ((digest[offset + 2] & 0xff) << 8) |
    (digest[offset + 3] & 0xff);

  const modulo = 10 ** config.digits;
  const code = String(binary % modulo).padStart(config.digits, "0");

  return {
    code,
    period: config.period,
    remaining,
  };
}
