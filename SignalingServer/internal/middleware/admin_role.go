package middleware

import (
	"errors"
	"net/http"

	"quickdesk/signaling/internal/httpx"
	"quickdesk/signaling/internal/models"

	"github.com/gin-gonic/gin"
	"gorm.io/gorm"
)

// technicianRoutes is everything a technician may call. Anything not listed,
// including routes added later, is refused.
var technicianRoutes = map[string]bool{
	"/v1/admin/branding":           true,
	"/v1/admin/devices":            true,
	"/v1/admin/devices/:device_id": true,
	"/v1/admin/groups":             true, // names for the device filter
	"/v1/admin/stats":              true,
	"/v1/admin/connections":        true,
	"/v1/admin/activity":           true,
	"/v1/admin/trends":             true,

	"/v1/admin/monitoring/computers":     true,
	"/v1/admin/monitoring/computers/:id": true,
	"/v1/admin/monitoring/events":        true,
}

// AdminRole enforces the console role. It reads the account on every request,
// so disabling it or changing its role applies at once. Finer checks for super
// administrators stay in the handlers.
func AdminRole(db *gorm.DB) gin.HandlerFunc {
	return func(c *gin.Context) {
		var u models.AdminUser
		err := db.WithContext(c.Request.Context()).Select("id", "role", "status").First(&u, MustAdminID(c)).Error
		if err != nil && !errors.Is(err, gorm.ErrRecordNotFound) {
			httpx.Unavailable(c, httpx.CodeServiceUnavailable)
			return
		}
		allowed := false
		if err == nil && u.Status {
			switch u.Role {
			case models.RoleSuperAdmin, models.RoleAdmin:
				allowed = true
			case models.RoleTechnician:
				allowed = c.Request.Method == http.MethodGet && technicianRoutes[c.FullPath()]
			}
		}
		if !allowed {
			httpx.Forbidden(c, httpx.CodeForbidden, "Your role does not allow this action")
			return
		}
		c.Next()
	}
}
