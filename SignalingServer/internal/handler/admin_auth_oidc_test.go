package handler

import (
	"encoding/json"
	"net/http/httptest"
	"os"
	"strings"
	"testing"
	"time"

	"quickdesk/signaling/internal/middleware"
	"quickdesk/signaling/internal/models"
	"quickdesk/signaling/internal/repository"
	"quickdesk/signaling/internal/service"

	"github.com/alicebob/miniredis/v2"
	"github.com/gin-gonic/gin"
	"github.com/redis/go-redis/v9"
	"gorm.io/driver/postgres"
	"gorm.io/gorm"
)

type consoleFixture struct {
	t      *testing.T
	kc     *fakeKeycloak
	db     *gorm.DB
	router *gin.Engine
}

func newConsoleFixture(t *testing.T) *consoleFixture {
	t.Helper()
	dsn := os.Getenv("TEST_POSTGRES_DSN")
	if dsn == "" {
		t.Skip("TEST_POSTGRES_DSN not set")
	}
	db, err := gorm.Open(postgres.Open(dsn), &gorm.Config{})
	if err != nil {
		t.Fatal(err)
	}
	sqlDB, _ := db.DB()
	t.Cleanup(func() { sqlDB.Close() })
	tables := []any{&models.AdminUser{}, &models.AuditLog{}}
	if err := db.Migrator().DropTable(tables...); err != nil {
		t.Fatal(err)
	}
	if err := db.AutoMigrate(tables...); err != nil {
		t.Fatal(err)
	}
	rdb := redis.NewClient(&redis.Options{Addr: miniredis.RunT(t).Addr()})
	t.Cleanup(func() { rdb.Close() })
	hash, _ := service.HashPassword("local-password")
	if err := db.Create(&models.AdminUser{Username: "admin", Password: hash, Role: models.RoleSuperAdmin, Status: true}).Error; err != nil {
		t.Fatal(err)
	}
	kc := newFakeKeycloak(t)
	oidc := service.NewOIDCService(service.OIDCConfig{Issuer: kc.URL + "/realms/t", ClientID: "desk", Scope: service.ScopeAdmin,
		Roles: []service.OIDCRole{{Group: "/desk-yonetici", Role: models.RoleSuperAdmin}, {Group: "/desk-sorumlu", Role: models.RoleAdmin},
			{Group: "/teknik-servis", Role: models.RoleTechnician}}}, rdb, kc.Client())
	tokens := service.NewTokenService(rdb)
	admins := service.NewAdminUserService(repository.NewAdminUserRepository(db))
	audit := service.NewAuditService(db)
	auth := NewAdminAuthHandler(admins, tokens, audit, oidc)
	accounts := NewAdminAdminsHandler(admins, tokens, audit)
	factor := NewAdminTOTPHandler(admins, db)
	gin.SetMode(gin.TestMode)
	r := gin.New()
	r.POST("/login", auth.CreateSession)
	r.POST("/oidc", auth.CreateSessionOIDC)
	r.POST("/refresh", auth.RefreshToken)
	need := middleware.NewAdminAuth(tokens).Required()
	r.DELETE("/logout", need, auth.DeleteCurrentSession)
	r.POST("/2fa", need, factor.Setup)
	ok := func(c *gin.Context) { c.JSON(200, gin.H{}) }
	g := r.Group("/v1/admin", need, middleware.AdminRole(db))
	for _, p := range []string{"/devices", "/devices/:device_id", "/activity", "/settings", "/users", "/audit-logs", "/webhooks", "/recordings", "/future"} {
		g.GET(p, ok)
	}
	g.GET("/admins", accounts.List)
	g.PATCH("/admins/:id", accounts.Patch)
	g.DELETE("/admins/:id", accounts.Delete)
	g.DELETE("/devices/:device_id", ok)
	g.POST("/devices:batch", ok)
	return &consoleFixture{t, kc, db, r}
}

func (f *consoleFixture) call(method, path, token, body string) (int, map[string]any, string) {
	req := httptest.NewRequest(method, path, strings.NewReader(body))
	req.Header.Set("Content-Type", "application/json")
	if token != "" {
		req.Header.Set("Authorization", "Bearer "+token)
	}
	w := httptest.NewRecorder()
	f.router.ServeHTTP(w, req)
	out := map[string]any{}
	_ = json.Unmarshal(w.Body.Bytes(), &out)
	return w.Code, out, w.Body.String()
}

func (f *consoleFixture) sso() (int, map[string]any, string) {
	return f.call("POST", "/oidc", "", `{"code":"c","code_verifier":"`+strings.Repeat("v", 43)+`","redirect_uri":"https://desk.example/admin/"}`)
}

func (f *consoleFixture) want(token, method, path, body string, status int) {
	f.t.Helper()
	if code, _, raw := f.call(method, path, token, body); code != status {
		f.t.Errorf("%s %s: got %d want %d: %s", method, path, code, status, raw)
	}
}

func TestConsoleRoleFollowsGroup(t *testing.T) {
	for name, tc := range map[string]struct {
		groups []string
		role   string
	}{
		"technician":        {[]string{"/teknik-servis"}, "technician"},
		"admin":             {[]string{"/desk-sorumlu"}, "admin"},
		"strongest wins":    {[]string{"/teknik-servis", "/desk-yonetici"}, "super_admin"},
		"citizen":           {[]string{"/vatandas"}, ""},
		"no group":          {nil, ""},
		"similar name only": {[]string{"/x/desk-yonetici", "desk-yonetici"}, ""},
	} {
		t.Run(name, func(t *testing.T) {
			f := newConsoleFixture(t)
			f.kc.person("p1", "Ayşe Örnek", tc.groups...)
			code, out, raw := f.sso()
			if tc.role == "" {
				var n int64
				f.db.Model(&models.AdminUser{}).Count(&n)
				if code != 403 || out["code"] != "SSO_NOT_ALLOWED" || n != 1 {
					t.Fatalf("%d %s accounts=%d", code, raw, n)
				}
				return
			}
			admin, _ := out["admin"].(map[string]any)
			if code != 200 || admin["role"] != tc.role || admin["sso"] != true || strings.Contains(raw, nationalID) {
				t.Fatalf("%d %s", code, raw)
			}
			var u models.AdminUser
			f.db.Where("oidc_subject IS NOT NULL").First(&u)
			if u.Password != "" || u.Username != "Ayşe Örnek" {
				t.Fatalf("stored %+v", u)
			}
			for _, password := range []string{"", "x"} {
				if code, _, _ := f.call("POST", "/login", "", `{"username":"Ayşe Örnek","password":"`+password+`"}`); code == 200 {
					t.Fatal("local sign-in to a Keycloak account")
				}
			}
		})
	}
}

func TestTechnicianIsReadOnly(t *testing.T) {
	f := newConsoleFixture(t)
	_, out, _ := f.sso()
	tech := out["access_token"].(string)
	for _, p := range []string{"/devices", "/devices/123", "/activity"} {
		f.want(tech, "GET", "/v1/admin"+p, "", 200)
	}
	for _, p := range []string{"/settings", "/users", "/audit-logs", "/webhooks", "/recordings", "/admins", "/future"} {
		f.want(tech, "GET", "/v1/admin"+p, "", 403)
	}
	f.want(tech, "DELETE", "/v1/admin/devices/123", "", 403)
	f.want(tech, "POST", "/v1/admin/devices:batch", "", 403)
	f.want(tech, "PATCH", "/v1/admin/admins/2", `{"role":"super_admin"}`, 403)
	f.want(tech, "POST", "/2fa", "", 409)

	// Disabled or unknown roles lose access with a token that is still valid.
	f.db.Model(&models.AdminUser{}).Where("id = 2").Update("role", "admin")
	f.want(tech, "DELETE", "/v1/admin/devices/123", "", 200)
	f.db.Model(&models.AdminUser{}).Where("id = 2").Update("role", "operator")
	f.want(tech, "GET", "/v1/admin/devices", "", 403)
	f.db.Model(&models.AdminUser{}).Where("id = 2").Updates(map[string]any{"role": "admin", "status": false})
	f.want(tech, "GET", "/v1/admin/devices", "", 403)
	if code, _, _ := f.sso(); code != 403 {
		t.Fatalf("disabled account signed in: %d", code)
	}
}

func TestLocalSuperAdministratorSurvives(t *testing.T) {
	f := newConsoleFixture(t)
	f.kc.person("p1", "Ayşe Örnek", "/desk-yonetici")
	_, out, _ := f.sso()
	super := out["access_token"].(string)
	f.want(super, "DELETE", "/v1/admin/admins/1", "", 409)
	f.want(super, "PATCH", "/v1/admin/admins/1", `{"status":false}`, 409)
	f.want(super, "PATCH", "/v1/admin/admins/2", `{"password":"another-password"}`, 409)
	f.want(super, "PATCH", "/v1/admin/admins/2", `{"role":"admin"}`, 409)
	_, local, _ := f.call("POST", "/login", "", `{"username":"admin","password":"local-password"}`)
	f.want(local["access_token"].(string), "PATCH", "/v1/admin/admins/2", `{"status":false}`, 200)
	f.want(super, "GET", "/v1/admin/devices", "", 401)
}

func TestConsoleRefreshFollowsKeycloak(t *testing.T) {
	for name, tc := range map[string]struct {
		change func(*consoleFixture)
		status int
		role   string
	}{
		"unchanged":     {func(*consoleFixture) {}, 200, "admin"},
		"demoted":       {func(f *consoleFixture) { f.kc.claims["groups"] = []string{"/teknik-servis"} }, 200, "technician"},
		"left":          {func(f *consoleFixture) { f.kc.claims["groups"] = []string{"/personel"} }, 401, "admin"},
		"disabled":      {func(f *consoleFixture) { f.kc.status, f.kc.errCode = 400, "invalid_grant" }, 401, "admin"},
		"keycloak down": {func(f *consoleFixture) { f.kc.status = 502 }, 503, "admin"},
	} {
		t.Run(name, func(t *testing.T) {
			f := newConsoleFixture(t)
			f.kc.person("p1", "Ayşe Örnek", "/desk-sorumlu")
			_, out, _ := f.sso()
			access, body := out["access_token"].(string), `{"refresh_token":"`+out["refresh_token"].(string)+`"}`
			tc.change(f)
			f.want("", "POST", "/refresh", body, tc.status)
			var u models.AdminUser
			f.db.First(&u, 2)
			if u.Role != tc.role {
				t.Fatalf("role %s", u.Role)
			}
			alive := 200
			if tc.status == 401 {
				alive = 401
			}
			f.want(access, "GET", "/v1/admin/devices", "", alive)
			if tc.status == 503 {
				f.kc.status = 200
				f.want("", "POST", "/refresh", body, 200)
			}
		})
	}
}

func TestConsoleLogoutEndsKeycloakSession(t *testing.T) {
	f := newConsoleFixture(t)
	_, out, _ := f.sso()
	f.want(out["access_token"].(string), "DELETE", "/logout", "", 200)
	select {
	case token := <-f.kc.revoked:
		if token != "kc-refresh-1" {
			t.Fatalf("revoked %q", token)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("Keycloak session left open")
	}
	f.want("", "POST", "/refresh", `{"refresh_token":"`+out["refresh_token"].(string)+`"}`, 401)
}

func TestHostNameIsCleaned(t *testing.T) {
	for raw, want := range map[string]string{" BIM-PC12 ": "BIM-PC12", "a\r\nb\x00": "ab", "\t": "", strings.Repeat("ş", 80): strings.Repeat("ş", 64)} {
		if got := cleanHostName(raw); got != want {
			t.Errorf("%q -> %q", raw, got)
		}
	}
	d := models.Device{HostName: "BIM-PC12"}
	if d.DisplayName() != "BIM-PC12" {
		t.Fatal("computer name not used")
	}
	if d.DeviceName = "Danışma"; d.DisplayName() != "Danışma" {
		t.Fatal("chosen name must win")
	}
}
