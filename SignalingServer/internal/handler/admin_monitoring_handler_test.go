package handler

import (
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/gin-gonic/gin"
)

func TestMonitoringGuards(t *testing.T) {
	gin.SetMode(gin.TestMode)
	var calls []string
	reply := http.StatusOK
	up := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		calls = append(calls, r.URL.RequestURI()+" "+r.Header.Get("X-Panel-Anahtari"))
		w.WriteHeader(reply)
		_, _ = w.Write([]byte(`{"items":[{"tur":"yayilma"}]}`))
	}))
	defer up.Close()
	ask := func(h *AdminMonitoringHandler, path string) *httptest.ResponseRecorder {
		r := gin.New()
		r.GET("/computers/:id", h.Get)
		r.GET("/events", h.Events)
		w := httptest.NewRecorder()
		r.ServeHTTP(w, httptest.NewRequest("GET", path, nil))
		return w
	}
	h := NewAdminMonitoringHandler(up.URL+"/", "secret-key", nil, nil)
	id := strings.Repeat("a", 24)
	for _, path := range []string{"/computers/x", "/computers/" + id + "?hours=5", "/computers/" + id + "?hours=24%26x=1", "/events?days=0"} {
		if w := ask(h, path); w.Code != http.StatusBadRequest {
			t.Errorf("%s: %d", path, w.Code)
		}
	}
	if len(calls) != 0 {
		t.Fatal("an invalid request reached the collector", calls)
	}
	if w := ask(h, "/events"); w.Code != http.StatusOK || !strings.Contains(w.Body.String(), "yayilma") {
		t.Fatal(w.Code, w.Body)
	}
	if calls[0] != "/v1/panel/olaylar?gun=7 secret-key" {
		t.Fatal(calls)
	}
	reply = http.StatusNotFound
	if w := ask(h, "/computers/"+id); w.Code != http.StatusNotFound {
		t.Fatal(w.Code)
	}
	reply = http.StatusUnauthorized
	if w := ask(h, "/events"); w.Code != http.StatusServiceUnavailable || strings.Contains(w.Body.String(), "secret-key") {
		t.Fatal(w.Code, w.Body)
	}
	if w := ask(NewAdminMonitoringHandler("", "", nil, nil), "/events"); w.Code != http.StatusServiceUnavailable || !strings.Contains(w.Body.String(), "MONITORING_DISABLED") {
		t.Fatal(w.Code, w.Body)
	}
}
