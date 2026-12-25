package handler

import (
	"encoding/base64"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"strings"
	"testing"
	"time"

	"quickdesk/signaling/internal/models"
	"quickdesk/signaling/internal/service"

	"github.com/alicebob/miniredis/v2"
	"github.com/gin-gonic/gin"
	"github.com/redis/go-redis/v9"
	"gorm.io/driver/postgres"
	"gorm.io/gorm"
)

const nationalID = "10000000146" // synthetic; stands in for preferred_username

// fakeKeycloak answers the token endpoint with whatever the test configures.
type fakeKeycloak struct {
	*httptest.Server
	status  int
	errCode string
	claims  map[string]any
	forms   []map[string]string
	revoked chan string
	n       int
}

func newFakeKeycloak(t *testing.T) *fakeKeycloak {
	k := &fakeKeycloak{status: 200, revoked: make(chan string, 4)}
	k.Server = httptest.NewTLSServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path == "/realms/t/protocol/openid-connect/revoke" {
			k.revoked <- r.FormValue("token")
			return
		}
		if r.URL.Path != "/realms/t/protocol/openid-connect/token" {
			t.Errorf("unexpected path %s", r.URL.Path)
		}
		_ = r.ParseForm()
		form := map[string]string{}
		for key := range r.PostForm {
			form[key] = r.PostForm.Get(key)
		}
		k.forms = append(k.forms, form)
		w.WriteHeader(k.status)
		if k.status != 200 {
			_ = json.NewEncoder(w).Encode(map[string]string{"error": k.errCode})
			return
		}
		k.n++
		payload, _ := json.Marshal(k.claims)
		_ = json.NewEncoder(w).Encode(map[string]string{
			"id_token":      "e30." + base64.RawURLEncoding.EncodeToString(payload) + ".sig",
			"refresh_token": fmt.Sprintf("kc-refresh-%d", k.n),
		})
	}))
	t.Cleanup(k.Close)
	k.person("person-1", "Ayşe Örnek", "/teknik-servis")
	return k
}

func (k *fakeKeycloak) person(sub, name string, groups ...string) {
	k.claims = map[string]any{"iss": k.URL + "/realms/t", "sub": sub, "aud": "desk", "azp": "desk",
		"exp": time.Now().Add(time.Minute).Unix(), "name": name, "groups": groups, "preferred_username": nationalID}
}

type oidcFixture struct {
	kc     *fakeKeycloak
	db     *gorm.DB
	rdb    *redis.Client
	cache  *miniredis.Miniredis
	tokens *service.TokenService
	router *gin.Engine
}

// Needs a disposable PostgreSQL: TEST_POSTGRES_DSN. The users table in it is
// recreated by every test.
func newOIDCFixture(t *testing.T, enabled bool) *oidcFixture {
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
	if err := db.Migrator().DropTable(&models.User{}); err != nil {
		t.Fatal(err)
	}
	if err := db.AutoMigrate(&models.User{}); err != nil {
		t.Fatal(err)
	}
	cache := miniredis.RunT(t)
	rdb := redis.NewClient(&redis.Options{Addr: cache.Addr()})
	t.Cleanup(func() { rdb.Close() })
	kc := newFakeKeycloak(t)
	cfg := service.OIDCConfig{}
	if enabled {
		cfg = service.OIDCConfig{Issuer: kc.URL + "/realms/t", ClientID: "desk", RequiredGroup: "/teknik-servis"}
	}
	oidc := service.NewOIDCService(cfg, rdb, kc.Client())
	tokens := service.NewTokenService(rdb)
	h := NewAuthHandler(service.NewUserService(db, service.UserServiceDeps{}), tokens, nil, service.NewEventBus(rdb), oidc, false)
	gin.SetMode(gin.TestMode)
	r := gin.New()
	r.POST("/register", h.Register)
	r.POST("/sessions", h.CreateSession)
	r.POST("/oidc", h.CreateSessionOIDC)
	r.POST("/refresh", h.RefreshToken)
	return &oidcFixture{kc, db, rdb, cache, tokens, r}
}

func (f *oidcFixture) post(path string, body map[string]string) (int, map[string]any, string) {
	raw, _ := json.Marshal(body)
	req := httptest.NewRequest("POST", path, strings.NewReader(string(raw)))
	req.Header.Set("Content-Type", "application/json")
	w := httptest.NewRecorder()
	f.router.ServeHTTP(w, req)
	out := map[string]any{}
	_ = json.Unmarshal(w.Body.Bytes(), &out)
	return w.Code, out, w.Body.String()
}

func (f *oidcFixture) login() (int, map[string]any, string) {
	return f.post("/oidc", map[string]string{"code": "c", "code_verifier": strings.Repeat("v", 43),
		"redirect_uri": "http://127.0.0.1:5000/callback"})
}

func (f *oidcFixture) users(t *testing.T) (n int64) {
	if err := f.db.Model(&models.User{}).Count(&n).Error; err != nil {
		t.Fatal(err)
	}
	return
}

func TestOIDCLoginCreatesOneAccountWithoutNationalID(t *testing.T) {
	f := newOIDCFixture(t, true)
	var ids []any
	for i := 0; i < 2; i++ {
		code, out, body := f.login()
		if code != 200 || out["access_token"] == "" {
			t.Fatalf("login %d %s", code, body)
		}
		if strings.Contains(body, nationalID) || strings.Contains(body, "kc-refresh") {
			t.Fatal("response leaks the national ID or a Keycloak token")
		}
		ids = append(ids, out["user"].(map[string]any)["id"])
	}
	if ids[0] != ids[1] || f.users(t) != 1 {
		t.Fatalf("expected one account, ids=%v", ids)
	}
	var u models.User
	f.db.First(&u)
	if u.Username != "Ayşe Örnek" || strings.Contains(fmt.Sprintf("%+v %s", u, *u.OIDCSubject), nationalID) {
		t.Fatalf("stored account %+v", u)
	}
	form := f.kc.forms[0]
	if form["client_id"] != "desk" || form["code_verifier"] != strings.Repeat("v", 43) || form["grant_type"] != "authorization_code" {
		t.Fatalf("token request %v", form)
	}
}

func TestOIDCLoginRejectsEveryUntrustedAnswer(t *testing.T) {
	f := newOIDCFixture(t, true)
	set := func(key string, v any) func() { return func() { f.kc.claims[key] = v } }
	for name, tc := range map[string]struct {
		change func()
		status int
	}{
		"citizen":          {set("groups", []string{"/vatandas"}), 403},
		"no groups":        {func() { delete(f.kc.claims, "groups") }, 403},
		"nested same name": {set("groups", []string{"/vatandas/teknik-servis"}), 403},
		"other issuer":     {set("iss", "https://elsewhere/realms/t"), 401},
		"other audience":   {set("aud", []string{"isg-web"}), 401},
		"other party":      {set("azp", "isg-web"), 401},
		"expired":          {set("exp", time.Now().Add(-time.Second).Unix()), 401},
		"no expiry":        {func() { delete(f.kc.claims, "exp") }, 401},
		"no subject":       {set("sub", ""), 401},
		"bad code":         {func() { f.kc.status, f.kc.errCode = 400, "invalid_grant" }, 401},
		"misconfigured":    {func() { f.kc.status, f.kc.errCode = 401, "invalid_client" }, 503},
		"redirect":         {func() { f.kc.status = 302 }, 503},
	} {
		t.Run(name, func(t *testing.T) {
			f.kc.status = 200
			f.kc.person("p", "X", "/teknik-servis")
			tc.change()
			if code, _, body := f.login(); code != tc.status {
				t.Fatalf("got %d want %d: %s", code, tc.status, body)
			}
		})
	}
	if f.users(t) != 0 {
		t.Fatal("a rejected sign-in created an account")
	}
	f.kc.Close()
	if code, _, _ := f.login(); code != 503 {
		t.Fatalf("unreachable provider: %d", code)
	}
}

func TestOIDCNeverLinksToAnotherAccount(t *testing.T) {
	f := newOIDCFixture(t, true)
	if err := f.db.Create(&models.User{Username: "Ayşe Örnek", Password: "x", Status: true}).Error; err != nil {
		t.Fatal(err)
	}
	_, first, _ := f.login()
	f.kc.person("person-2", "Ayşe Örnek", "/teknik-servis")
	_, second, _ := f.login()
	a, b := first["user"].(map[string]any)["username"], second["user"].(map[string]any)["username"]
	if a != "Ayşe Örnek (2)" || b != "Ayşe Örnek (3)" || f.users(t) != 3 {
		t.Fatalf("names %v %v", a, b)
	}
}

func TestOIDCRefreshFollowsKeycloak(t *testing.T) {
	for name, tc := range map[string]struct {
		change func(f *oidcFixture)
		status int
		alive  bool // refresh token still usable afterwards
	}{
		"still a member":   {func(*oidcFixture) {}, 200, false},
		"disabled there":   {func(f *oidcFixture) { f.kc.status, f.kc.errCode = 400, "invalid_grant" }, 401, false},
		"left the group":   {func(f *oidcFixture) { f.kc.claims["groups"] = []string{"/personel"} }, 401, false},
		"another person":   {func(f *oidcFixture) { f.kc.claims["sub"] = "someone-else" }, 401, false},
		"disabled here":    {func(f *oidcFixture) { f.db.Model(&models.User{}).Where("true").Update("status", false) }, 401, false},
		"binding lost":     {func(f *oidcFixture) { f.cache.Del(f.bindingKey()) }, 401, false},
		"keycloak is down": {func(f *oidcFixture) { f.kc.status = 502 }, 503, true},
	} {
		t.Run(name, func(t *testing.T) {
			f := newOIDCFixture(t, true)
			_, out, _ := f.login()
			access, refresh := out["access_token"].(string), out["refresh_token"].(string)
			tc.change(f)
			code, next, body := f.post("/refresh", map[string]string{"refresh_token": refresh})
			if code != tc.status {
				t.Fatalf("got %d want %d: %s", code, tc.status, body)
			}
			_, err := f.tokens.VerifyAccessToken(t.Context(), service.ScopeUser, access)
			if (err == nil) != (code != 401) {
				t.Fatalf("access token state after %d: %v", code, err)
			}
			if tc.alive {
				f.kc.status = 200
				if code, _, body := f.post("/refresh", map[string]string{"refresh_token": refresh}); code != 200 {
					t.Fatalf("session lost during an outage: %d %s", code, body)
				}
			}
			if code == 200 {
				// The next round must present the newest Keycloak token.
				f.post("/refresh", map[string]string{"refresh_token": next["refresh_token"].(string)})
				if got := f.kc.forms[2]["refresh_token"]; got != "kc-refresh-2" {
					t.Fatalf("presented %s", got)
				}
			}
		})
	}
}

func (f *oidcFixture) bindingKey() string {
	for _, key := range f.cache.Keys() {
		if strings.Contains(key, ":oidc:") {
			return key
		}
	}
	return ""
}

func TestLocalAccountsAndClosedRegistration(t *testing.T) {
	f := newOIDCFixture(t, true)
	if code, out, _ := f.post("/register", map[string]string{"username": "x", "password": "abcd12345"}); code != 403 || out["code"] != "REGISTRATION_DISABLED" {
		t.Fatalf("register %d %v", code, out)
	}
	if f.users(t) != 0 {
		t.Fatal("registration created an account")
	}
	hash := hashPassword("abcd12345")
	f.db.Create(&models.User{Username: "yerel", Password: hash, Status: true})
	creds := map[string]string{"identifier": "yerel", "password": "abcd12345"}
	code, out, _ := f.post("/sessions", creds)
	if code != 200 {
		t.Fatalf("local login %d", code)
	}
	if code, _, _ := f.post("/refresh", map[string]string{"refresh_token": out["refresh_token"].(string)}); code != 200 || len(f.kc.forms) != 0 {
		t.Fatalf("local refresh %d, asked Keycloak %d times", code, len(f.kc.forms))
	}
	// A password set later on a Keycloak account opens no local way in.
	f.login()
	f.db.Model(&models.User{}).Where("oidc_subject IS NOT NULL").Update("password", hash)
	if code, _, _ := f.post("/sessions", map[string]string{"identifier": "Ayşe Örnek", "password": "abcd12345"}); code != 401 {
		t.Fatalf("local login to a Keycloak account: %d", code)
	}
}

func TestOIDCDisabled(t *testing.T) {
	f := newOIDCFixture(t, false)
	if code, _, _ := f.login(); code != 404 || len(f.kc.forms) != 0 {
		t.Fatalf("got %d", code)
	}
}
