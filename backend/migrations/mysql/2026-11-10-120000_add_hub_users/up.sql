CREATE TABLE hub_users (
    user_uuid CHAR(36) NOT NULL PRIMARY KEY,
    hub_sub CHAR(36) NOT NULL UNIQUE,
    hub_role VARCHAR(32) NOT NULL,
    ent_pro BOOLEAN NOT NULL DEFAULT false,
    ent_trial_ends_at DATETIME,
    ent_refreshed_at TIMESTAMP NOT NULL DEFAULT now(),
    revoked_at DATETIME,
    created_at TIMESTAMP NOT NULL DEFAULT now(),
    FOREIGN KEY(user_uuid) REFERENCES users(uuid) ON DELETE CASCADE
);
