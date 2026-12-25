package main

import (
	"bytes"
	"compress/gzip"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

type sahteCH struct {
	sorgu, govde []string
	kod          int
}

func kur(t *testing.T) (*sunucu, *sahteCH, http.Handler) {
	t.Helper()
	ch := &sahteCH{kod: 200}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		b, _ := io.ReadAll(r.Body)
		ch.sorgu = append(ch.sorgu, r.URL.Query().Get("query")+"|"+r.URL.Query().Get("insert_deduplication_token"))
		ch.govde = append(ch.govde, string(b))
		w.WriteHeader(ch.kod)
	}))
	t.Cleanup(srv.Close)
	s, err := yeniSunucu(strings.Repeat("a", 32), strings.Repeat("k", 32), srv.URL, "x")
	if err != nil {
		t.Fatal(err)
	}
	return s, ch, s.yollar()
}

func gonder(h http.Handler, yol, govde string, baslik map[string]string) *httptest.ResponseRecorder {
	r := httptest.NewRequest("POST", yol, strings.NewReader(govde))
	for k, v := range baslik {
		r.Header.Set(k, v)
	}
	w := httptest.NewRecorder()
	h.ServeHTTP(w, r)
	return w
}

func jeton(s *sunucu, c string) map[string]string {
	return map[string]string{"Authorization": "Bearer " + c + "." + cihazAnahtari(s.ana, c)}
}

const c1 = "0123456789abcdef01234567"

func ornek(ek string) string {
	return fmt.Sprintf(`{"no":"%s","host_name":"PC1","desk_no":"","dakika":[{"zaman":%d,"cpu_yuzde":5}]%s}`,
		strings.Repeat("1", 32), time.Now().Unix(), ek)
}

func TestKayit(t *testing.T) {
	_, _, h := kur(t)
	if w := gonder(h, "/v1/kayit", "", map[string]string{"X-Kayit-Anahtari": "yanlis"}); w.Code != 401 {
		t.Fatal(w.Code)
	}
	w := gonder(h, "/v1/kayit", "", map[string]string{"X-Kayit-Anahtari": strings.Repeat("k", 32)})
	if w.Code != 200 || !strings.Contains(w.Body.String(), "anahtar") {
		t.Fatal(w.Code, w.Body)
	}
	for range 20 {
		w = gonder(h, "/v1/kayit", "", map[string]string{"X-Kayit-Anahtari": strings.Repeat("k", 32)})
	}
	if w.Code != 429 {
		t.Fatal("kayıt sınırı yok", w.Code)
	}
}

func TestKimlik(t *testing.T) {
	s, ch, h := kur(t)
	baska := "ffffffffffffffffffffffff"
	for ad, b := range map[string]map[string]string{
		"yok": {}, "bozuk": {"Authorization": "Bearer x"},
		"baskasinin anahtari": {"Authorization": "Bearer " + baska + "." + cihazAnahtari(s.ana, c1)},
	} {
		if w := gonder(h, "/v1/veri", ornek(""), b); w.Code != 401 {
			t.Errorf("%s: %d", ad, w.Code)
		}
	}
	s.engelli[c1] = true
	if w := gonder(h, "/v1/veri", ornek(""), jeton(s, c1)); w.Code != 401 {
		t.Error("engelli cihaz geçti")
	}
	if len(ch.sorgu) != 0 {
		t.Fatal("kimliksiz veri yazıldı")
	}
}

func TestYazma(t *testing.T) {
	s, ch, h := kur(t)
	var z bytes.Buffer
	g := gzip.NewWriter(&z)
	_, _ = g.Write([]byte(ornek(fmt.Sprintf(`,"olay":[{"zaman":%d,"tur":"yeni_program","program":"a.exe","yol":"C:\\Users\\ali veli\\a.exe"}]`, time.Now().Unix()))))
	g.Close()
	b := jeton(s, c1)
	b["Content-Encoding"] = "gzip"
	if w := gonder(h, "/v1/veri", z.String(), b); w.Code != 204 {
		t.Fatal(w.Code, w.Body)
	}
	if len(ch.sorgu) != 3 {
		t.Fatal(ch.sorgu)
	}
	if !strings.Contains(ch.sorgu[0], c1+":"+strings.Repeat("1", 32)+":bilgisayar_dakika") {
		t.Error("tekrar belirteci yok", ch.sorgu[0])
	}
	if !strings.HasPrefix(ch.govde[0], `{"cihaz":"`+c1+`","birim":"Belirsiz","zaman":`) {
		t.Error(ch.govde[0])
	}
	if strings.Contains(ch.govde[1], "ali") || !strings.Contains(ch.govde[1], "%USERPROFILE%") {
		t.Error("kullanıcı adı kaldı", ch.govde[1])
	}
	ch.kod = 500
	if w := gonder(h, "/v1/veri", ornek(""), jeton(s, c1)); w.Code != 503 {
		t.Error("veritabanı hatası gizlendi", w.Code)
	}
}

func TestGecersizPaket(t *testing.T) {
	s, ch, h := kur(t)
	for ad, g := range map[string]string{
		"cihaz istemciden": ornek(`,"cihaz":"x"`),
		"izinsiz alan":     ornek(`,"pencere_basligi":"x"`),
		"eski zaman":       strings.Replace(ornek(""), `"zaman":`, `"zaman":1,"cpu_yuzde":1},{"zaman":`, 1),
		"olay turu":        ornek(fmt.Sprintf(`,"olay":[{"zaman":%d,"tur":"x"}]`, time.Now().Unix())),
		"adres":            ornek(fmt.Sprintf(`,"hedef":[{"zaman":%d,"hedef":"x"}]`, time.Now().Unix())),
		"no":               `{"no":"1"}`,
		"bozuk":            `{`,
	} {
		if w := gonder(h, "/v1/veri", g, jeton(s, c1)); w.Code != 400 {
			t.Errorf("%s: %d", ad, w.Code)
		}
	}
	if len(ch.sorgu) != 0 {
		t.Fatal("geçersiz paket yazıldı")
	}
}

func TestSikistirmaBombasi(t *testing.T) {
	s, _, h := kur(t)
	var z bytes.Buffer
	g := gzip.NewWriter(&z)
	_, _ = g.Write(bytes.Repeat([]byte(" "), enCokAcik+10))
	g.Close()
	b := jeton(s, c1)
	b["Content-Encoding"] = "gzip"
	if w := gonder(h, "/v1/veri", z.String(), b); w.Code != 413 {
		t.Fatal(w.Code)
	}
}

func TestPanel(t *testing.T) {
	s, ch, h := kur(t)
	iste := func(yol, anahtar string) int {
		r := httptest.NewRequest("GET", yol, nil)
		r.Header.Set("X-Panel-Anahtari", anahtar)
		w := httptest.NewRecorder()
		h.ServeHTTP(w, r)
		return w.Code
	}
	if k := iste("/v1/panel/bilgisayarlar", ""); k != 401 {
		t.Fatal("anahtar yokken açık", k)
	}
	s.panelAnahtari = []byte(strings.Repeat("p", 32))
	dogru := string(s.panelAnahtari)
	for yol, beklenen := range map[string]int{
		"/v1/panel/bilgisayarlar/x?saat=24":             400,
		"/v1/panel/bilgisayarlar/" + c1 + "?saat=5":     400,
		"/v1/panel/olaylar?gun=0":                       400,
		"/v1/panel/bilgisayarlar/" + c1 + "%27?saat=24": 400,
	} {
		if k := iste(yol, dogru); k != beklenen {
			t.Errorf("%s: %d", yol, k)
		}
	}
	for _, a := range []string{"", "yanlis", strings.Repeat("k", 32)} {
		if k := iste("/v1/panel/olaylar?gun=7", a); k != 401 {
			t.Error("yanlış anahtar geçti", k)
		}
	}
	if len(ch.sorgu) != 0 {
		t.Fatal("geçersiz istek veritabanına gitti")
	}
}
