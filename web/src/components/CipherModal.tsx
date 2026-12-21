import { useState, type FormEvent } from "react";
import {
  CIPHER_TYPE_CARD,
  CIPHER_TYPE_IDENTITY,
  CIPHER_TYPE_LOGIN,
  CIPHER_TYPE_SECURE_NOTE,
  FIELD_TYPE_HIDDEN,
  FIELD_TYPE_TEXT,
  type CipherDraft,
  type CipherType,
  type DecryptedCipher,
  type DecryptedField,
  type DecryptedFolder,
} from "../types/vault";

export interface CipherModalProps {
  initialCipher: DecryptedCipher | null;
  folders: DecryptedFolder[];
  defaultFolderId: string | null;
  busy: boolean;
  error: string | null;
  onClose: () => void;
  onSubmit: (draft: CipherDraft) => Promise<void>;
}

function createInitialDraft(
  cipher: DecryptedCipher | null,
  defaultFolderId: string | null,
): CipherDraft {
  return {
    id: cipher?.id,
    type: cipher?.type ?? CIPHER_TYPE_LOGIN,
    name: cipher?.name ?? "",
    notes: cipher?.notes ?? "",
    folderId: cipher ? cipher.folderId : defaultFolderId,
    organizationId: cipher?.organizationId ?? null,
    favorite: cipher?.favorite ?? false,
    login: {
      username: cipher?.login?.username ?? "",
      password: cipher?.login?.password ?? "",
      totp: cipher?.login?.totp ?? "",
      uris:
        cipher?.login?.uris && cipher.login.uris.length > 0
          ? cipher.login.uris
          : [{ uri: "", match: null }],
    },
    card: {
      cardholderName: cipher?.card?.cardholderName ?? "",
      brand: cipher?.card?.brand ?? "",
      number: cipher?.card?.number ?? "",
      expMonth: cipher?.card?.expMonth ?? "",
      expYear: cipher?.card?.expYear ?? "",
      code: cipher?.card?.code ?? "",
    },
    identity: {
      title: cipher?.identity?.title ?? "",
      firstName: cipher?.identity?.firstName ?? "",
      middleName: cipher?.identity?.middleName ?? "",
      lastName: cipher?.identity?.lastName ?? "",
      username: cipher?.identity?.username ?? "",
      company: cipher?.identity?.company ?? "",
      email: cipher?.identity?.email ?? "",
      phone: cipher?.identity?.phone ?? "",
      address1: cipher?.identity?.address1 ?? "",
      city: cipher?.identity?.city ?? "",
      state: cipher?.identity?.state ?? "",
      postalCode: cipher?.identity?.postalCode ?? "",
      country: cipher?.identity?.country ?? "",
    },
    fields: cipher?.fields ? cipher.fields.map((f) => ({ ...f })) : [],
  };
}

export function CipherModal({
  initialCipher,
  folders,
  defaultFolderId,
  busy,
  error,
  onClose,
  onSubmit,
}: CipherModalProps) {
  const [draft, setDraft] = useState<CipherDraft>(() =>
    createInitialDraft(initialCipher, defaultFolderId),
  );
  const isEditing = Boolean(initialCipher);

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    await onSubmit(draft);
  };

  const updateLogin = (patch: Partial<CipherDraft["login"]>) => {
    setDraft((prev) => ({ ...prev, login: { ...prev.login, ...patch } }));
  };

  const updateCard = (patch: Partial<CipherDraft["card"]>) => {
    setDraft((prev) => ({ ...prev, card: { ...prev.card, ...patch } }));
  };

  const updateIdentity = (patch: Partial<CipherDraft["identity"]>) => {
    setDraft((prev) => ({ ...prev, identity: { ...prev.identity, ...patch } }));
  };

  const addField = () => {
    setDraft((prev) => ({
      ...prev,
      fields: [...prev.fields, { type: FIELD_TYPE_TEXT, name: "", value: "" }],
    }));
  };

  const updateField = (idx: number, patch: Partial<DecryptedField>) => {
    setDraft((prev) => ({
      ...prev,
      fields: prev.fields.map((item, i) => (i === idx ? { ...item, ...patch } : item)),
    }));
  };

  const removeField = (idx: number) => {
    setDraft((prev) => ({
      ...prev,
      fields: prev.fields.filter((_, i) => i !== idx),
    }));
  };

  return (
    <div className="np-modal-backdrop" role="dialog" aria-modal="true" aria-label={isEditing ? "Edit vault item" : "New vault item"}>
      <div className="np-modal">
        <div className="np-detail-header">
          <h2 style={{ margin: 0 }}>{isEditing ? "Edit item" : "New item"}</h2>
          <button type="button" className="np-btn np-btn-ghost" onClick={onClose} disabled={busy}>
            Close
          </button>
        </div>

        {error && (
          <div className="np-alert np-alert-error" role="alert" style={{ marginTop: 12 }}>
            {error}
          </div>
        )}

        <form className="np-form" onSubmit={(e) => void handleSubmit(e)} style={{ marginTop: 14 }}>
          <div className="np-grid-2">
            <div className="np-field">
              <label className="np-label" htmlFor="cipher-type">
                Item type
              </label>
              <select
                id="cipher-type"
                className="np-select"
                value={draft.type}
                disabled={isEditing || busy}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    type: Number(e.target.value) as CipherType,
                  }))
                }
              >
                <option value={CIPHER_TYPE_LOGIN}>Login</option>
                <option value={CIPHER_TYPE_SECURE_NOTE}>Secure Note</option>
                <option value={CIPHER_TYPE_CARD}>Card</option>
                <option value={CIPHER_TYPE_IDENTITY}>Identity</option>
              </select>
            </div>

            <div className="np-field">
              <label className="np-label" htmlFor="cipher-folder">
                Folder
              </label>
              <select
                id="cipher-folder"
                className="np-select"
                value={draft.folderId ?? ""}
                disabled={busy}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    folderId: e.target.value ? e.target.value : null,
                  }))
                }
              >
                <option value="">No folder</option>
                {folders.map((folder) => (
                  <option key={folder.id} value={folder.id}>
                    {folder.name}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div className="np-field">
            <label className="np-label" htmlFor="cipher-name">
              Name
            </label>
            <input
              id="cipher-name"
              className="np-input"
              required
              value={draft.name}
              disabled={busy}
              onChange={(e) => setDraft((prev) => ({ ...prev, name: e.target.value }))}
              placeholder="e.g. GitHub, Home NAS"
            />
          </div>

          {draft.type === CIPHER_TYPE_LOGIN && (
            <>
              <div className="np-grid-2">
                <div className="np-field">
                  <label className="np-label" htmlFor="cipher-username">
                    Username
                  </label>
                  <input
                    id="cipher-username"
                    className="np-input"
                    value={draft.login.username}
                    disabled={busy}
                    onChange={(e) => updateLogin({ username: e.target.value })}
                  />
                </div>
                <div className="np-field">
                  <label className="np-label" htmlFor="cipher-password">
                    Password
                  </label>
                  <input
                    id="cipher-password"
                    type="password"
                    className="np-input np-mono"
                    value={draft.login.password}
                    disabled={busy}
                    onChange={(e) => updateLogin({ password: e.target.value })}
                  />
                </div>
              </div>
              <div className="np-grid-2">
                <div className="np-field">
                  <label className="np-label" htmlFor="cipher-uri">
                    Website URL
                  </label>
                  <input
                    id="cipher-uri"
                    className="np-input"
                    value={draft.login.uris[0]?.uri ?? ""}
                    disabled={busy}
                    onChange={(e) =>
                      updateLogin({
                        uris: [
                          { uri: e.target.value, match: draft.login.uris[0]?.match ?? null },
                          ...draft.login.uris.slice(1),
                        ],
                      })
                    }
                    placeholder="https://example.com"
                  />
                </div>
                <div className="np-field">
                  <label className="np-label" htmlFor="cipher-totp">
                    Authenticator key (TOTP)
                  </label>
                  <input
                    id="cipher-totp"
                    className="np-input np-mono"
                    value={draft.login.totp}
                    disabled={busy}
                    onChange={(e) => updateLogin({ totp: e.target.value })}
                    placeholder="Base32 secret or otpauth://totp/..."
                  />
                </div>
              </div>
            </>
          )}

          {draft.type === CIPHER_TYPE_CARD && (
            <>
              <div className="np-grid-2">
                <div className="np-field">
                  <label className="np-label" htmlFor="card-holder">
                    Cardholder name
                  </label>
                  <input
                    id="card-holder"
                    className="np-input"
                    value={draft.card.cardholderName}
                    disabled={busy}
                    onChange={(e) => updateCard({ cardholderName: e.target.value })}
                  />
                </div>
                <div className="np-field">
                  <label className="np-label" htmlFor="card-brand">
                    Brand
                  </label>
                  <input
                    id="card-brand"
                    className="np-input"
                    value={draft.card.brand}
                    disabled={busy}
                    onChange={(e) => updateCard({ brand: e.target.value })}
                    placeholder="Visa, Mastercard"
                  />
                </div>
              </div>
              <div className="np-field">
                <label className="np-label" htmlFor="card-number">
                  Card number
                </label>
                <input
                  id="card-number"
                  className="np-input np-mono"
                  value={draft.card.number}
                  disabled={busy}
                  onChange={(e) => updateCard({ number: e.target.value })}
                />
              </div>
              <div className="np-grid-2">
                <div className="np-field">
                  <label className="np-label" htmlFor="card-exp-month">
                    Expiration month
                  </label>
                  <input
                    id="card-exp-month"
                    className="np-input"
                    value={draft.card.expMonth}
                    disabled={busy}
                    onChange={(e) => updateCard({ expMonth: e.target.value })}
                    placeholder="MM"
                  />
                </div>
                <div className="np-field">
                  <label className="np-label" htmlFor="card-exp-year">
                    Expiration year
                  </label>
                  <input
                    id="card-exp-year"
                    className="np-input"
                    value={draft.card.expYear}
                    disabled={busy}
                    onChange={(e) => updateCard({ expYear: e.target.value })}
                    placeholder="YYYY"
                  />
                </div>
              </div>
              <div className="np-field">
                <label className="np-label" htmlFor="card-code">
                  Security code (CVV)
                </label>
                <input
                  id="card-code"
                  type="password"
                  className="np-input np-mono"
                  value={draft.card.code}
                  disabled={busy}
                  onChange={(e) => updateCard({ code: e.target.value })}
                />
              </div>
            </>
          )}

          {draft.type === CIPHER_TYPE_IDENTITY && (
            <>
              <div className="np-grid-2">
                <div className="np-field">
                  <label className="np-label" htmlFor="id-first">
                    First name
                  </label>
                  <input
                    id="id-first"
                    className="np-input"
                    value={draft.identity.firstName}
                    disabled={busy}
                    onChange={(e) => updateIdentity({ firstName: e.target.value })}
                  />
                </div>
                <div className="np-field">
                  <label className="np-label" htmlFor="id-last">
                    Last name
                  </label>
                  <input
                    id="id-last"
                    className="np-input"
                    value={draft.identity.lastName}
                    disabled={busy}
                    onChange={(e) => updateIdentity({ lastName: e.target.value })}
                  />
                </div>
              </div>
              <div className="np-grid-2">
                <div className="np-field">
                  <label className="np-label" htmlFor="id-email">
                    Email
                  </label>
                  <input
                    id="id-email"
                    className="np-input"
                    value={draft.identity.email}
                    disabled={busy}
                    onChange={(e) => updateIdentity({ email: e.target.value })}
                  />
                </div>
                <div className="np-field">
                  <label className="np-label" htmlFor="id-phone">
                    Phone
                  </label>
                  <input
                    id="id-phone"
                    className="np-input"
                    value={draft.identity.phone}
                    disabled={busy}
                    onChange={(e) => updateIdentity({ phone: e.target.value })}
                  />
                </div>
              </div>
              <div className="np-grid-2">
                <div className="np-field">
                  <label className="np-label" htmlFor="id-company">
                    Company
                  </label>
                  <input
                    id="id-company"
                    className="np-input"
                    value={draft.identity.company}
                    disabled={busy}
                    onChange={(e) => updateIdentity({ company: e.target.value })}
                  />
                </div>
                <div className="np-field">
                  <label className="np-label" htmlFor="id-country">
                    Country
                  </label>
                  <input
                    id="id-country"
                    className="np-input"
                    value={draft.identity.country}
                    disabled={busy}
                    onChange={(e) => updateIdentity({ country: e.target.value })}
                  />
                </div>
              </div>
            </>
          )}

          <div className="np-field">
            <label className="np-label" htmlFor="cipher-notes">
              Notes
            </label>
            <textarea
              id="cipher-notes"
              className="np-textarea"
              value={draft.notes}
              disabled={busy}
              onChange={(e) => setDraft((prev) => ({ ...prev, notes: e.target.value }))}
            />
          </div>

          <label className="np-row" style={{ fontSize: "0.9rem" }}>
            <input
              type="checkbox"
              checked={draft.favorite}
              disabled={busy}
              onChange={(e) =>
                setDraft((prev) => ({ ...prev, favorite: e.target.checked }))
              }
            />
            Mark as favorite
          </label>

          <div className="np-field">
            <div className="np-row" style={{ justifyContent: "space-between" }}>
              <span className="np-label">Custom fields</span>
              <button
                type="button"
                className="np-btn np-btn-secondary np-btn-sm"
                onClick={addField}
                disabled={busy}
              >
                Add field
              </button>
            </div>
            {draft.fields.map((field, idx) => (
              <div className="np-row" key={idx}>
                <input
                  aria-label={`Custom field ${idx + 1} name`}
                  className="np-input"
                  style={{ flex: 1 }}
                  placeholder="Field name"
                  value={field.name}
                  disabled={busy}
                  onChange={(e) => updateField(idx, { name: e.target.value })}
                />
                <input
                  aria-label={`Custom field ${idx + 1} value`}
                  type={field.type === FIELD_TYPE_HIDDEN ? "password" : "text"}
                  className="np-input"
                  style={{ flex: 1 }}
                  placeholder="Value"
                  value={field.value}
                  disabled={busy}
                  onChange={(e) => updateField(idx, { value: e.target.value })}
                />
                <select
                  aria-label={`Custom field ${idx + 1} visibility`}
                  className="np-select"
                  style={{ width: 110 }}
                  value={field.type}
                  disabled={busy}
                  onChange={(e) => updateField(idx, { type: Number(e.target.value) })}
                >
                  <option value={FIELD_TYPE_TEXT}>Text</option>
                  <option value={FIELD_TYPE_HIDDEN}>Hidden</option>
                </select>
                <button
                  type="button"
                  className="np-btn np-btn-ghost np-btn-sm"
                  onClick={() => removeField(idx)}
                  disabled={busy}
                >
                  Remove
                </button>
              </div>
            ))}
          </div>

          <div className="np-row" style={{ justifyContent: "flex-end", marginTop: 6 }}>
            <button type="button" className="np-btn np-btn-secondary" onClick={onClose} disabled={busy}>
              Cancel
            </button>
            <button type="submit" className="np-btn np-btn-primary" disabled={busy}>
              {busy ? "Saving..." : isEditing ? "Save changes" : "Create item"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
