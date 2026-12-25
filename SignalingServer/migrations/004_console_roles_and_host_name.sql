-- KURUM: Panel yöneticilerinin Keycloak kimliği ve bilgisayarın kendi adı.
ALTER TABLE admin_users ADD COLUMN IF NOT EXISTS oidc_subject VARCHAR(255);
CREATE UNIQUE INDEX IF NOT EXISTS idx_admin_users_oidc_subject ON admin_users (oidc_subject);
ALTER TABLE devices ADD COLUMN IF NOT EXISTS host_name VARCHAR(64) NOT NULL DEFAULT '';
