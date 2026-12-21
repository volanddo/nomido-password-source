CREATE TABLE hub_users (
    user_uuid CHAR(36) NOT NULL PRIMARY KEY,
    hub_sub CHAR(36) NOT NULL UNIQUE,
    hub_role TEXT NOT NULL,
    ent_pro BOOLEAN NOT NULL DEFAULT 0,
    ent_trial_ends_at TIMESTAMP,
    ent_refreshed_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    revoked_at TIMESTAMP,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(user_uuid) REFERENCES users(uuid) ON DELETE CASCADE
);
