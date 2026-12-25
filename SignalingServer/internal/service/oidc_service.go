package service

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"strings"
	"time"

	"github.com/redis/go-redis/v9"
)

// KURUM: Keycloak (OIDC) sign-in for technicians.
//
// The desktop app runs the browser part of the flow (authorization code +
// PKCE, loopback redirect) and hands us the one-time code. We redeem it, so
// Keycloak tokens never reach the desktop and a client cannot present a token
// issued for another application.
//
// In this realm `preferred_username` is the national ID number. It is never
// read, stored or logged here.

var (
	// ErrOIDCDenied: Keycloak no longer vouches for this person (bad or used
	// code, disabled account, expired session).
	ErrOIDCDenied = errors.New("identity provider rejected the sign-in")
	// ErrOIDCNotAllowed: a valid person who is not in the required group.
	ErrOIDCNotAllowed = errors.New("account is not a member of the required group")
	// ErrOIDCUnavailable: no usable answer; says nothing about the person.
	ErrOIDCUnavailable = errors.New("identity provider unavailable")
)

type OIDCConfig struct {
	Issuer        string
	ClientID      string
	RequiredGroup string // full group path, e.g. /teknik-servis

	// Roles replaces RequiredGroup for the admin console: the first group the
	// person belongs to decides the role, and no match means no entry.
	Roles []OIDCRole
	// Scope keeps console and desktop session bindings apart; empty = user.
	Scope TokenScope
}

type OIDCRole struct {
	Group string
	Role  string
}

func (c OIDCConfig) Enabled() bool { return c.Issuer != "" }

// Validate refuses settings that would admit the whole realm, which also
// contains citizen accounts, or would send codes over plain HTTP.
func (c OIDCConfig) Validate() error {
	if !c.Enabled() {
		return nil
	}
	u, err := url.Parse(c.Issuer)
	if err != nil || u.Scheme != "https" || u.Host == "" || u.RawQuery != "" || u.Fragment != "" {
		return errors.New("OIDC_ISSUER must be an https URL")
	}
	if c.ClientID == "" {
		return errors.New("OIDC_CLIENT_ID is required when OIDC_ISSUER is set")
	}
	groups := []string{c.RequiredGroup}
	if c.Scope == ScopeAdmin {
		groups = nil
		for _, r := range c.Roles {
			groups = append(groups, r.Group)
		}
	}
	if len(groups) == 0 {
		return errors.New("at least one console group is required")
	}
	seen := map[string]bool{}
	for _, g := range groups {
		if !strings.HasPrefix(g, "/") || len(g) < 2 {
			return fmt.Errorf("%q must be a full group path such as /teknik-servis", g)
		}
		if seen[g] {
			return fmt.Errorf("group %s is mapped to two roles", g)
		}
		seen[g] = true
	}
	return nil
}

// OIDCIdentity is a person Keycloak has just vouched for.
type OIDCIdentity struct {
	Subject      string // issuer-qualified, stable
	Name         string // display name, may be empty
	Role         string // console role; empty for desktop sign-in
	refreshToken string
}

type OIDCService struct {
	cfg    OIDCConfig
	rdb    *redis.Client
	client *http.Client
}

func NewOIDCService(cfg OIDCConfig, rdb *redis.Client, client *http.Client) *OIDCService {
	cfg.Issuer = strings.TrimRight(cfg.Issuer, "/")
	if client == nil {
		client = &http.Client{}
	}
	scoped := *client
	scoped.Timeout = 10 * time.Second
	// The token endpoint never redirects; following one would leak the code.
	scoped.CheckRedirect = func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }
	return &OIDCService{cfg: cfg, rdb: rdb, client: &scoped}
}

func (s *OIDCService) Enabled() bool { return s != nil && s.cfg.Enabled() }

// PublicConfig is what the desktop needs to open the sign-in page.
func (s *OIDCService) PublicConfig() map[string]string {
	return map[string]string{
		"authorization_endpoint": s.cfg.Issuer + "/protocol/openid-connect/auth",
		"client_id":              s.cfg.ClientID,
		// offline_access keeps the Keycloak side alive between our own
		// refreshes; without it a session would end after an idle half hour.
		"scope": "openid offline_access",
	}
}

func (s *OIDCService) Exchange(ctx context.Context, code, verifier, redirectURI string) (*OIDCIdentity, error) {
	return s.token(ctx, url.Values{
		"grant_type":    {"authorization_code"},
		"code":          {code},
		"code_verifier": {verifier},
		"redirect_uri":  {redirectURI},
	})
}

func (s *OIDCService) token(ctx context.Context, form url.Values) (*OIDCIdentity, error) {
	form.Set("client_id", s.cfg.ClientID)
	req, err := http.NewRequestWithContext(ctx, http.MethodPost,
		s.cfg.Issuer+"/protocol/openid-connect/token", strings.NewReader(form.Encode()))
	if err != nil {
		return nil, err
	}
	req.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	req.Header.Set("Accept", "application/json")
	res, err := s.client.Do(req)
	if err != nil {
		return nil, fmt.Errorf("%w: request failed", ErrOIDCUnavailable)
	}
	defer res.Body.Close()
	var body struct {
		Error        string `json:"error"`
		IDToken      string `json:"id_token"`
		RefreshToken string `json:"refresh_token"`
	}
	decodeErr := json.NewDecoder(io.LimitReader(res.Body, 1<<20)).Decode(&body)
	if res.StatusCode != http.StatusOK {
		if res.StatusCode == http.StatusBadRequest && decodeErr == nil && body.Error == "invalid_grant" {
			return nil, ErrOIDCDenied
		}
		// Includes misconfiguration such as invalid_client: do not sign
		// people out for a server-side mistake.
		return nil, fmt.Errorf("%w: token endpoint returned %d", ErrOIDCUnavailable, res.StatusCode)
	}
	if decodeErr != nil {
		return nil, fmt.Errorf("%w: unreadable token response", ErrOIDCUnavailable)
	}
	id, err := s.identity(body.IDToken, time.Now())
	if err != nil {
		return nil, err
	}
	id.refreshToken = body.RefreshToken
	if id.refreshToken == "" {
		id.refreshToken = form.Get("refresh_token")
	}
	return id, nil
}

// identity checks the claims of an ID token received directly from the token
// endpoint. OpenID Connect Core 3.1.3.7 (6) allows the TLS server validation
// to stand in for the signature check on exactly this path; never call it with
// a token that came from a client.
func (s *OIDCService) identity(raw string, now time.Time) (*OIDCIdentity, error) {
	invalid := func(what string) error { return fmt.Errorf("%w: id_token %s", ErrOIDCDenied, what) }
	parts := strings.Split(raw, ".")
	if len(parts) != 3 {
		return nil, invalid("malformed")
	}
	payload, err := base64.RawURLEncoding.DecodeString(parts[1])
	if err != nil {
		return nil, invalid("malformed")
	}
	var claims struct {
		Issuer   string          `json:"iss"`
		Subject  string          `json:"sub"`
		Audience json.RawMessage `json:"aud"`
		Party    string          `json:"azp"`
		Expires  float64         `json:"exp"`
		Name     string          `json:"name"`
		Groups   []string        `json:"groups"`
	}
	if err := json.Unmarshal(payload, &claims); err != nil {
		return nil, invalid("malformed")
	}
	var audience []string
	if json.Unmarshal(claims.Audience, &audience) != nil {
		var one string
		if json.Unmarshal(claims.Audience, &one) == nil {
			audience = []string{one}
		}
	}
	switch {
	case claims.Issuer != s.cfg.Issuer:
		return nil, invalid("issuer")
	case !contains(audience, s.cfg.ClientID), claims.Party != "" && claims.Party != s.cfg.ClientID:
		return nil, invalid("audience")
	case int64(claims.Expires) <= now.Unix():
		return nil, invalid("expired")
	case claims.Subject == "":
		return nil, invalid("subject")
	}
	role, allowed := s.authorize(claims.Groups)
	if !allowed {
		return nil, ErrOIDCNotAllowed
	}
	return &OIDCIdentity{Subject: s.cfg.Issuer + "|" + claims.Subject, Name: strings.TrimSpace(claims.Name), Role: role}, nil
}

func (s *OIDCService) authorize(groups []string) (string, bool) {
	if s.cfg.Scope != ScopeAdmin {
		return "", contains(groups, s.cfg.RequiredGroup)
	}
	for _, r := range s.cfg.Roles {
		if contains(groups, r.Group) {
			return r.Role, true
		}
	}
	return "", false
}

func contains(list []string, want string) bool {
	for _, item := range list {
		if item == want {
			return true
		}
	}
	return false
}

// ---------------------------------------------------------------------
// Session binding: which Keycloak session stands behind one of our families
// ---------------------------------------------------------------------

type oidcBinding struct {
	Subject      string `json:"subject"`
	RefreshToken string `json:"refresh_token"`
}

func (s *OIDCService) bindingKey(family string) string {
	scope := s.cfg.Scope
	if scope == "" {
		scope = ScopeUser
	}
	return "qd:session:" + string(scope) + ":oidc:" + family
}

// Bind remembers the Keycloak session for a freshly issued family.
func (s *OIDCService) Bind(ctx context.Context, family string, id *OIDCIdentity) error {
	if id.refreshToken == "" {
		return errors.New("identity provider returned no refresh token")
	}
	raw, err := json.Marshal(oidcBinding{Subject: id.Subject, RefreshToken: id.refreshToken})
	if err != nil {
		return err
	}
	ttl := UserRefreshTokenTTL
	if s.cfg.Scope == ScopeAdmin {
		ttl = AdminRefreshTokenTTL
	}
	return s.rdb.Set(ctx, s.bindingKey(family), raw, ttl).Err()
}

func (s *OIDCService) Unbind(ctx context.Context, family string) {
	s.rdb.Del(ctx, s.bindingKey(family))
}

// SignOut also ends the Keycloak session behind family. Best effort: our own
// session is revoked by the caller whether or not Keycloak answers.
func (s *OIDCService) SignOut(ctx context.Context, family string) {
	if !s.Enabled() || family == "" {
		return
	}
	raw, err := s.rdb.GetDel(ctx, s.bindingKey(family)).Bytes()
	var bound oidcBinding
	if err != nil || json.Unmarshal(raw, &bound) != nil {
		return
	}
	form := url.Values{"client_id": {s.cfg.ClientID}, "token": {bound.RefreshToken}, "token_type_hint": {"refresh_token"}}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost,
		s.cfg.Issuer+"/protocol/openid-connect/revoke", strings.NewReader(form.Encode()))
	if err != nil {
		return
	}
	req.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	if res, err := s.client.Do(req); err == nil {
		res.Body.Close()
	}
}

// Recheck asks Keycloak again whether the person behind family is still
// enabled and still in the required group. A missing binding is a denial.
func (s *OIDCService) Recheck(ctx context.Context, family, subject string) (*OIDCIdentity, error) {
	if !s.Enabled() {
		return nil, ErrOIDCDenied
	}
	raw, err := s.rdb.Get(ctx, s.bindingKey(family)).Bytes()
	if err == redis.Nil {
		return nil, ErrOIDCDenied
	}
	if err != nil {
		return nil, fmt.Errorf("%w: session store", ErrOIDCUnavailable)
	}
	var bound oidcBinding
	if json.Unmarshal(raw, &bound) != nil || bound.Subject != subject {
		return nil, ErrOIDCDenied
	}
	id, err := s.token(ctx, url.Values{"grant_type": {"refresh_token"}, "refresh_token": {bound.RefreshToken}})
	if err != nil {
		return nil, err
	}
	if id.Subject != subject {
		return nil, ErrOIDCDenied
	}
	if err := s.Bind(ctx, family, id); err != nil {
		return nil, fmt.Errorf("%w: session store", ErrOIDCUnavailable)
	}
	return id, nil
}
