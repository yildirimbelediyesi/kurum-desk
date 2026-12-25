package service

import "testing"

func TestConsoleOIDCConfigFailsClosed(t *testing.T) {
	good := func() OIDCConfig {
		return OIDCConfig{Issuer: "https://sso.example/realms/t", ClientID: "panel", Scope: ScopeAdmin,
			Roles: []OIDCRole{{"/desk-yonetici", "super_admin"}, {"/teknik-servis", "technician"}}}
	}
	if err := good().Validate(); err != nil {
		t.Fatal(err)
	}
	for name, change := range map[string]func(*OIDCConfig){
		"no groups":      func(c *OIDCConfig) { c.Roles = nil },
		"relative":       func(c *OIDCConfig) { c.Roles[0].Group = "desk-yonetici" },
		"same group":     func(c *OIDCConfig) { c.Roles[0].Group = "/teknik-servis" },
		"required group": func(c *OIDCConfig) { c.Roles, c.RequiredGroup = nil, "/teknik-servis" },
	} {
		c := good()
		change(&c)
		if c.Validate() == nil {
			t.Errorf("%s accepted", name)
		}
	}
}

func TestOIDCConfigFailsClosed(t *testing.T) {
	good := OIDCConfig{Issuer: "https://sso.example/realms/t", ClientID: "desk", RequiredGroup: "/teknik-servis"}
	if err := good.Validate(); err != nil {
		t.Fatal(err)
	}
	if err := (OIDCConfig{}).Validate(); err != nil {
		t.Fatal("disabled configuration must be accepted")
	}
	for name, change := range map[string]func(*OIDCConfig){
		"plain http":    func(c *OIDCConfig) { c.Issuer = "http://sso.example/realms/t" },
		"no client":     func(c *OIDCConfig) { c.ClientID = "" },
		"no group":      func(c *OIDCConfig) { c.RequiredGroup = "" },
		"relative name": func(c *OIDCConfig) { c.RequiredGroup = "teknik-servis" },
		"root":          func(c *OIDCConfig) { c.RequiredGroup = "/" },
	} {
		c := good
		change(&c)
		if c.Validate() == nil {
			t.Errorf("%s accepted", name)
		}
	}
}
