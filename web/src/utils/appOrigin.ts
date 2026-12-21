export interface RelaySessionPayload {
  home_id: string;
  product_id: string;
  token: string;
  expires_in: number;
}

export type AppOriginProbeResult =
  | { status: "authenticated"; session: RelaySessionPayload }
  | {
      status: "unauthenticated";
      code: "NOT_SIGNED_IN";
      statusCode: 401;
      homeId: string | null;
      message: string;
    }
  | {
      status: "error";
      code: "HOME_STOPPED" | "INVALID_RESPONSE" | "HTTP_ERROR" | "NETWORK_ERROR";
      statusCode?: number;
      homeId: string | null;
      message: string;
    };

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isJsonContentType(headerValue: string | null): boolean {
  if (!headerValue) {
    return false;
  }
  const mime = headerValue.split(";")[0]?.trim().toLowerCase() ?? "";
  return mime === "application/json" || mime.endsWith("+json");
}

function readOptionalNonEmptyString(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

export async function probeAppOriginSession(): Promise<AppOriginProbeResult> {
  let response: Response;
  try {
    response = await fetch("/__nomido/session", {
      method: "GET",
      credentials: "same-origin",
      cache: "no-store",
      headers: {
        Accept: "application/json",
      },
    });
  } catch (err) {
    return {
      status: "error",
      code: "NETWORK_ERROR",
      homeId: null,
      message:
        err instanceof Error && err.message
          ? err.message
          : "Network error probing /__nomido/session",
    };
  }

  if (!isJsonContentType(response.headers.get("content-type"))) {
    return {
      status: "error",
      code: "INVALID_RESPONSE",
      statusCode: response.status,
      homeId: null,
      message: "Expected application/json response from /__nomido/session",
    };
  }

  let body: unknown;
  try {
    body = await response.json();
  } catch {
    return {
      status: "error",
      code: "INVALID_RESPONSE",
      statusCode: response.status,
      homeId: null,
      message: "Invalid JSON payload from /__nomido/session",
    };
  }

  if (!isRecord(body)) {
    return {
      status: "error",
      code: "INVALID_RESPONSE",
      statusCode: response.status,
      homeId: null,
      message: "Expected JSON object from /__nomido/session",
    };
  }

  const homeId = readOptionalNonEmptyString(body.home_id);
  const message =
    readOptionalNonEmptyString(body.message) ??
    `Session probe returned HTTP ${response.status}`;

  if (response.status === 401 && body.error === "NOT_SIGNED_IN") {
    return {
      status: "unauthenticated",
      code: "NOT_SIGNED_IN",
      statusCode: 401,
      homeId,
      message,
    };
  }

  if (response.status === 503 && body.error === "HOME_STOPPED") {
    return {
      status: "error",
      code: "HOME_STOPPED",
      statusCode: 503,
      homeId,
      message,
    };
  }

  if (!response.ok) {
    return {
      status: "error",
      code: "HTTP_ERROR",
      statusCode: response.status,
      homeId,
      message,
    };
  }

  const productId = readOptionalNonEmptyString(body.product_id);
  const token = readOptionalNonEmptyString(body.token);
  const expiresIn = body.expires_in;

  if (
    homeId === null ||
    productId === null ||
    token === null ||
    typeof expiresIn !== "number" ||
    !Number.isFinite(expiresIn) ||
    expiresIn <= 0
  ) {
    return {
      status: "error",
      code: "INVALID_RESPONSE",
      statusCode: response.status,
      homeId,
      message: "Malformed session payload from /__nomido/session",
    };
  }

  return {
    status: "authenticated",
    session: {
      home_id: homeId,
      product_id: productId,
      token,
      expires_in: expiresIn,
    },
  };
}
