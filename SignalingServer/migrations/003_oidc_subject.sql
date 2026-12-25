-- KURUM: Keycloak ile giriş yapan hesapların değişmez kimliği. Yerel hesaplarda NULL kalır.
ALTER TABLE users ADD COLUMN IF NOT EXISTS oidc_subject VARCHAR(255);
CREATE UNIQUE INDEX IF NOT EXISTS idx_users_oidc_subject ON users (oidc_subject);
