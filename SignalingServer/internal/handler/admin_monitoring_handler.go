package handler

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"net/url"
	"regexp"
	"strings"
	"time"

	"quickdesk/signaling/internal/httpx"
	"quickdesk/signaling/internal/middleware"
	"quickdesk/signaling/internal/models"
	"quickdesk/signaling/internal/service"

	"github.com/gin-gonic/gin"
	"gorm.io/gorm"
)

// AdminMonitoringHandler shows the console what the computer health service
// collected (KURUM). The data lives in the collector; the browser never talks
// to it and never sees its key.
type AdminMonitoringHandler struct {
	url, key string
	client   *http.Client
	audit    *service.AuditService
	db       *gorm.DB
}

func NewAdminMonitoringHandler(url, key string, audit *service.AuditService, db *gorm.DB) *AdminMonitoringHandler {
	return &AdminMonitoringHandler{
		url: strings.TrimRight(url, "/"), key: key, audit: audit, db: db,
		client: &http.Client{
			Timeout: 35 * time.Second,
			// The key must not follow a redirect to another host.
			CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse },
		},
	}
}

var (
	monitoringID     = regexp.MustCompile(`^[0-9a-f]{24}$`)
	monitoringHours  = map[string]bool{"1": true, "24": true, "168": true, "720": true}
	monitoringDays   = map[string]bool{"1": true, "7": true, "30": true, "90": true}
	errMonitoringMsg = errors.New("collector refused")
)

func (h *AdminMonitoringHandler) fetch(ctx context.Context, path string) (map[string]any, int, error) {
	r, err := http.NewRequestWithContext(ctx, http.MethodGet, h.url+"/v1/panel/"+path, nil)
	if err != nil {
		return nil, 0, err
	}
	r.Header.Set("X-Panel-Anahtari", h.key)
	res, err := h.client.Do(r)
	if err != nil {
		return nil, 0, err
	}
	defer res.Body.Close()
	if res.StatusCode == http.StatusNotFound {
		return nil, http.StatusNotFound, nil
	}
	if res.StatusCode != http.StatusOK {
		return nil, 0, fmt.Errorf("%w: %d", errMonitoringMsg, res.StatusCode)
	}
	d := json.NewDecoder(io.LimitReader(res.Body, 64<<20))
	d.UseNumber()
	var out map[string]any
	return out, http.StatusOK, d.Decode(&out)
}

// get writes the error response itself and returns nil when there is no data.
func (h *AdminMonitoringHandler) get(c *gin.Context, path string) map[string]any {
	if h.url == "" || h.key == "" {
		httpx.WriteProblem(c, http.StatusServiceUnavailable, "MONITORING_DISABLED", "Service unavailable", "Computer health is not configured on this server")
		return nil
	}
	data, status, err := h.fetch(c.Request.Context(), path)
	if err != nil {
		slog.Error("computer health data unavailable", "error", err)
		httpx.Unavailable(c, httpx.CodeServiceUnavailable)
		return nil
	}
	if status == http.StatusNotFound {
		httpx.NotFound(c, httpx.CodeNotFound, "Computer not found")
		return nil
	}
	return data
}

// List handles GET /v1/admin/monitoring/computers.
func (h *AdminMonitoringHandler) List(c *gin.Context) {
	data := h.get(c, "bilgisayarlar")
	if data == nil {
		return
	}
	items, _ := data["items"].([]any)
	h.linkDevices(c.Request.Context(), items)
	c.JSON(http.StatusOK, gin.H{"items": items})
}

// Get handles GET /v1/admin/monitoring/computers/:id. Looking at one computer
// can say something about the person using it, so each view is audited.
func (h *AdminMonitoringHandler) Get(c *gin.Context) {
	id, hours := c.Param("id"), c.DefaultQuery("hours", "24")
	if !monitoringID.MatchString(id) || !monitoringHours[hours] {
		httpx.BadRequest(c, httpx.CodeInvalidRequest, "Invalid computer or time range")
		return
	}
	data := h.get(c, "bilgisayarlar/"+id+"?saat="+url.QueryEscape(hours))
	if data == nil {
		return
	}
	var name string
	if pc, ok := data["bilgisayar"].(map[string]any); ok {
		h.linkDevices(c.Request.Context(), []any{pc})
		name, _ = pc["host_name"].(string)
	}
	h.audit.Log(c.Request.Context(), middleware.MustAdminID(c), "", "monitoring.view", "computer", id, name, c.ClientIP())
	c.JSON(http.StatusOK, data)
}

// Events handles GET /v1/admin/monitoring/events.
func (h *AdminMonitoringHandler) Events(c *gin.Context) {
	days := c.DefaultQuery("days", "7")
	if !monitoringDays[days] {
		httpx.BadRequest(c, httpx.CodeInvalidRequest, "Invalid time range")
		return
	}
	if data := h.get(c, "olaylar?gun="+url.QueryEscape(days)); data != nil {
		c.JSON(http.StatusOK, data)
	}
}

// linkDevices adds the Desk number of the computer with the same name. The
// health data stays usable when the lookup fails or two devices share a name.
func (h *AdminMonitoringHandler) linkDevices(ctx context.Context, items []any) {
	var rows []models.Device
	if err := h.db.WithContext(ctx).Select("device_id", "host_name").Where("host_name <> ''").Find(&rows).Error; err != nil {
		slog.Warn("device names unavailable for computer health", "error", err)
		return
	}
	ids := make(map[string]string, len(rows))
	for _, d := range rows {
		k := strings.ToLower(d.HostName)
		if _, twice := ids[k]; twice {
			ids[k] = ""
			continue
		}
		ids[k] = d.DeviceID
	}
	for _, it := range items {
		if pc, ok := it.(map[string]any); ok {
			name, _ := pc["host_name"].(string)
			pc["device_id"] = ids[strings.ToLower(name)]
		}
	}
}
