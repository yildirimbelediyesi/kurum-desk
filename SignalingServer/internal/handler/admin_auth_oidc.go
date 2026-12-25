package handler

import (
	"context"
	"errors"
	"net/http"
	"time"

	"quickdesk/signaling/internal/models"
	"quickdesk/signaling/internal/observability"
	"quickdesk/signaling/internal/service"

	"github.com/gin-gonic/gin"
	"gorm.io/gorm"
)

// KURUM: Keycloak sign-in for the admin console. Local accounts keep working
// so the console stays reachable when Keycloak is down.

// SSOConfig handles GET /v1/admin/auth/sso: what the sign-in page needs.
func (h *AdminAuthHandler) SSOConfig(c *gin.Context) {
	c.Header("Cache-Control", "no-store")
	if !h.oidc.Enabled() {
		c.JSON(http.StatusOK, gin.H{"enabled": false})
		return
	}
	c.JSON(http.StatusOK, gin.H{"enabled": true, "sso": h.oidc.PublicConfig()})
}

// CreateSessionOIDC handles POST /v1/admin/auth/oidc/sessions.
func (h *AdminAuthHandler) CreateSessionOIDC(c *gin.Context) {
	if !h.oidc.Enabled() {
		ProblemNotFound(c, "SSO_DISABLED", "Single sign-on is not configured")
		return
	}
	var req authSessionOIDCReq
	if err := c.ShouldBindJSON(&req); err != nil {
		ProblemBadRequest(c, ProblemCodeInvalidRequest, "code, code_verifier and redirect_uri are required")
		return
	}
	ctx := c.Request.Context()
	id, err := h.oidc.Exchange(ctx, req.Code, req.CodeVerifier, req.RedirectURI)
	if err != nil {
		h.oidcRefused(c, "login", err)
		writeOIDCProblem(c, err, ProblemCodeInvalidCredentials)
		return
	}
	u, err := h.admins.LoginByOIDC(ctx, id)
	if err != nil {
		h.oidcRefused(c, "login", err)
		if errors.Is(err, service.ErrAccountDisabled) {
			ProblemForbidden(c, ProblemCodeAccountDisabled, "Account disabled")
		} else {
			ProblemUnavailable(c, ProblemCodeServiceUnavailable)
		}
		return
	}
	if !h.writeAdminSession(c, u, id) {
		return
	}
	h.audit.Log(ctx, u.ID, u.Username, "admin.login.sso", "admin_user", formatUint(u.ID), "", c.ClientIP())
}

// recheckOIDC runs before an admin refresh token is consumed. A Keycloak
// account must still be enabled and in a console group; its role is updated.
// During a Keycloak outage nothing is issued and nothing is lost.
func (h *AdminAuthHandler) recheckOIDC(c *gin.Context, refresh string) (*models.AdminUser, bool) {
	ctx := c.Request.Context()
	family, adminID, err := h.tokens.PeekRefreshToken(ctx, service.ScopeAdmin, refresh)
	if errors.Is(err, service.ErrRefreshInvalid) {
		return nil, true // rotation reports it and detects token reuse
	}
	if err != nil {
		ProblemUnavailable(c, ProblemCodeServiceUnavailable)
		return nil, false
	}
	u, err := h.admins.GetAdminUserByID(ctx, adminID)
	if err != nil && !errors.Is(err, gorm.ErrRecordNotFound) {
		ProblemUnavailable(c, ProblemCodeServiceUnavailable)
		return nil, false
	}
	if err == nil {
		if u.OIDCSubject == nil {
			return u, true
		}
		if !u.Status {
			err = service.ErrAccountDisabled
		} else {
			var id *service.OIDCIdentity
			if id, err = h.oidc.Recheck(ctx, family, *u.OIDCSubject); err == nil {
				if err = h.admins.SyncSSORole(ctx, u, id.Role); err != nil {
					ProblemUnavailable(c, ProblemCodeServiceUnavailable)
					return nil, false
				}
				return u, true
			}
		}
	}
	h.oidcRefused(c, "refresh", err)
	if errors.Is(err, service.ErrOIDCUnavailable) {
		ProblemUnavailable(c, ProblemCodeServiceUnavailable)
		return nil, false
	}
	h.oidc.Unbind(ctx, family)
	_ = h.tokens.RevokeFamilyForSubject(ctx, service.ScopeAdmin, adminID, family)
	ProblemUnauthorized(c, ProblemCodeRefreshInvalid, "Sign in again")
	return nil, false
}

// signOutOIDC ends the Keycloak side without delaying the console's logout.
func (h *AdminAuthHandler) signOutOIDC(family string) {
	if !h.oidc.Enabled() {
		return
	}
	go func() {
		ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
		defer cancel()
		h.oidc.SignOut(ctx, family)
	}()
}

func (h *AdminAuthHandler) oidcRefused(c *gin.Context, stage string, err error) {
	observability.Event("auth", "admin_oidc_refused", map[string]interface{}{
		"stage":      stage,
		"reason":     err.Error(),
		"ip":         c.ClientIP(),
		"request_id": c.GetString("request_id"),
	})
}
