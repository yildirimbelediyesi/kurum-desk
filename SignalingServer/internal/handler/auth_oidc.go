package handler

import (
	"errors"

	"quickdesk/signaling/internal/observability"
	"quickdesk/signaling/internal/service"

	"github.com/gin-gonic/gin"
)

// KURUM: Keycloak sign-in. See service/oidc_service.go.

type authSessionOIDCReq struct {
	Code         string `json:"code"          binding:"required,max=4096"`
	CodeVerifier string `json:"code_verifier" binding:"required,min=43,max=128"`
	RedirectURI  string `json:"redirect_uri"  binding:"required,max=256"`
}

func (h *AuthHandler) CreateSessionOIDC(c *gin.Context) {
	if !h.oidc.Enabled() {
		ProblemNotFound(c, "SSO_DISABLED", "Single sign-on is not configured")
		return
	}
	var req authSessionOIDCReq
	if err := c.ShouldBindJSON(&req); err != nil {
		ProblemBadRequest(c, ProblemCodeInvalidRequest, "code, code_verifier and redirect_uri are required")
		return
	}
	id, err := h.oidc.Exchange(c.Request.Context(), req.Code, req.CodeVerifier, req.RedirectURI)
	if err != nil {
		h.oidcRefused(c, "login", err)
		writeOIDCProblem(c, err, ProblemCodeInvalidCredentials)
		return
	}
	user, err := h.users.LoginByOIDC(c.Request.Context(), id)
	if err != nil {
		h.oidcRefused(c, "login", err)
		if errors.Is(err, service.ErrAccountDisabled) {
			writeUserErrorProblem(c, err)
		} else {
			ProblemUnavailable(c, ProblemCodeServiceUnavailable)
		}
		return
	}
	h.issueSession(c, user, "oidc_login", id)
}

// recheckOIDC runs before a refresh token is consumed. For Keycloak accounts
// it confirms the person is still enabled and still in the group; a denial
// ends the session. When Keycloak cannot be reached the token stays valid so
// the client can retry, but no new access token is issued meanwhile.
func (h *AuthHandler) recheckOIDC(c *gin.Context, refresh string) bool {
	ctx := c.Request.Context()
	family, userID, err := h.tokens.PeekRefreshToken(ctx, service.ScopeUser, refresh)
	if errors.Is(err, service.ErrRefreshInvalid) {
		return true // rotation reports it and detects token reuse
	}
	if err != nil {
		ProblemUnavailable(c, ProblemCodeServiceUnavailable)
		return false
	}
	user, err := h.users.GetByID(ctx, userID)
	if err != nil && !errors.Is(err, service.ErrUserNotFound) {
		ProblemUnavailable(c, ProblemCodeServiceUnavailable)
		return false
	}
	if err == nil {
		if user.OIDCSubject == nil {
			return true
		}
		if user.Status {
			_, err = h.oidc.Recheck(ctx, family, *user.OIDCSubject)
		} else {
			err = service.ErrAccountDisabled
		}
		if err == nil {
			return true
		}
	}
	h.oidcRefused(c, "refresh", err)
	if errors.Is(err, service.ErrOIDCUnavailable) {
		ProblemUnavailable(c, ProblemCodeServiceUnavailable)
		return false
	}
	h.oidc.Unbind(ctx, family)
	_ = h.tokens.RevokeFamilyForSubject(ctx, service.ScopeUser, userID, family)
	h.bus.Publish(ctx, service.Event{
		Type:   service.EventSessionRevoked,
		UserID: userID,
		Data:   map[string]interface{}{"family_id": family, "reason": "sso_revoked"},
	})
	ProblemUnauthorized(c, ProblemCodeRefreshInvalid, "Sign in again")
	return false
}

func (h *AuthHandler) oidcRefused(c *gin.Context, stage string, err error) {
	observability.Event("auth", "oidc_refused", map[string]interface{}{
		"stage":      stage,
		"reason":     err.Error(),
		"ip":         c.ClientIP(),
		"request_id": c.GetString("request_id"),
	})
}

func writeOIDCProblem(c *gin.Context, err error, deniedCode string) {
	switch {
	case errors.Is(err, service.ErrOIDCNotAllowed):
		ProblemForbidden(c, "SSO_NOT_ALLOWED", "This account is not allowed to use this application")
	case errors.Is(err, service.ErrOIDCDenied):
		ProblemUnauthorized(c, deniedCode, "Sign-in was rejected")
	default:
		ProblemUnavailable(c, ProblemCodeServiceUnavailable)
	}
}
