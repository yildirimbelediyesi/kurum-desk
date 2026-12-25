// Desk izleme: toplama servisi.
// Bilgisayarlardan gelen paketleri doğrular ve ClickHouse'a ekler; yönetim paneline okuma uçları sunar (panel.go).
package main

import (
	"bytes"
	"compress/gzip"
	"context"
	"crypto/hmac"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"net/url"
	"os"
	"os/signal"
	"strings"
	"sync"
	"syscall"
	"time"
)

const (
	enCokSikisik = 4 << 20  // 4 MB
	enCokAcik    = 32 << 20 // 32 MB
)

type sunucu struct {
	ana, kayitAnahtari []byte
	chURL, chSifre     string
	panelAnahtari      []byte // boşsa okuma uçları kapalıdır
	okuSifre           string
	istemci            *http.Client
	simdi              func() time.Time
	kayitSinir         sinir
	veriSinir          sinir
	mesgul             chan struct{}
	engelli            map[string]bool
}

// Anahtar başına sabit pencereli sayaç.
type sinir struct {
	mu      sync.Mutex
	sayac   map[string]int
	bitis   time.Time
	enCok   int
	pencere time.Duration
}

func (s *sinir) izin(k string, simdi time.Time) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.sayac == nil || simdi.After(s.bitis) {
		s.sayac, s.bitis = map[string]int{}, simdi.Add(s.pencere)
	}
	s.sayac[k]++
	return s.sayac[k] <= s.enCok
}

func hata(w http.ResponseWriter, kod int, mesaj string) {
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.WriteHeader(kod)
	_ = json.NewEncoder(w).Encode(map[string]string{"hata": mesaj})
}

// Servise yalnızca nginx ulaşır; istemci adresini X-Real-IP başlığında o yazar.
func adres(r *http.Request) string {
	if ip := r.Header.Get("X-Real-IP"); net.ParseIP(ip) != nil {
		return ip
	}
	ip, _, _ := net.SplitHostPort(r.RemoteAddr)
	return ip
}

func (s *sunucu) kayit(w http.ResponseWriter, r *http.Request) {
	if !s.kayitSinir.izin(adres(r), s.simdi()) {
		hata(w, http.StatusTooManyRequests, "çok fazla kayıt isteği")
		return
	}
	if !hmac.Equal([]byte(r.Header.Get("X-Kayit-Anahtari")), s.kayitAnahtari) {
		hata(w, http.StatusUnauthorized, "kayıt anahtarı geçersiz")
		return
	}
	cihaz := yeniCihaz()
	log.Printf("yeni cihaz=%s adres=%s", cihaz, adres(r))
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]string{"cihaz": cihaz, "anahtar": cihazAnahtari(s.ana, cihaz)})
}

func (s *sunucu) veri(w http.ResponseWriter, r *http.Request) {
	cihaz, ok := cihazDogrula(s.ana, r.Header.Get("Authorization"))
	if !ok || s.engelli[cihaz] {
		hata(w, http.StatusUnauthorized, "cihaz kimliği geçersiz")
		return
	}
	if !s.veriSinir.izin(cihaz, s.simdi()) {
		w.Header().Set("Retry-After", "60")
		hata(w, http.StatusTooManyRequests, "çok sık gönderim")
		return
	}
	select {
	case s.mesgul <- struct{}{}:
		defer func() { <-s.mesgul }()
	default:
		w.Header().Set("Retry-After", "30")
		hata(w, http.StatusServiceUnavailable, "servis meşgul")
		return
	}
	var govde io.Reader = http.MaxBytesReader(w, r.Body, enCokSikisik)
	if r.Header.Get("Content-Encoding") == "gzip" {
		z, err := gzip.NewReader(govde)
		if err != nil {
			hata(w, http.StatusBadRequest, "sıkıştırma bozuk")
			return
		}
		defer z.Close()
		govde = z
	}
	ham, err := io.ReadAll(io.LimitReader(govde, enCokAcik+1))
	if err != nil {
		hata(w, http.StatusBadRequest, "gövde okunamadı")
		return
	}
	if len(ham) > enCokAcik {
		hata(w, http.StatusRequestEntityTooLarge, "paket çok büyük")
		return
	}
	var p paket
	d := json.NewDecoder(bytes.NewReader(ham))
	d.DisallowUnknownFields()
	if err := d.Decode(&p); err != nil {
		hata(w, http.StatusBadRequest, "paket okunamadı: "+err.Error())
		return
	}
	if err := p.denetle(s.simdi()); err != nil {
		hata(w, http.StatusBadRequest, err.Error())
		return
	}
	if err := s.yaz(r.Context(), cihaz, &p); err != nil {
		log.Printf("yazılamadı cihaz=%s: %v", cihaz, err)
		w.Header().Set("Retry-After", "60")
		hata(w, http.StatusServiceUnavailable, "veritabanına yazılamadı")
		return
	}
	w.WriteHeader(http.StatusNoContent)
}

func (s *sunucu) yaz(ctx context.Context, cihaz string, p *paket) error {
	ctx, iptal := context.WithTimeout(ctx, 30*time.Second)
	defer iptal()
	// Birimi Desk'teki cihaz grupları belirleyecek; o bağlanana kadar "Belirsiz".
	a := sahip{Cihaz: cihaz, Birim: "Belirsiz"}
	b := sahip{Cihaz: cihaz}
	type isim struct {
		HostName   string `json:"host_name"`
		DeskNo     string `json:"desk_no"`
		Isletim    string `json:"isletim"`
		Surum      string `json:"surum"`
		SonGorulme int64  `json:"son_gorulme"`
	}
	// son_gorulme paket içinden gelir: tekrar gönderimde satır aynı kalmalı.
	var son int64
	for _, x := range p.Dakika {
		son = max(son, x.Zaman)
	}
	for _, x := range p.Olay {
		son = max(son, x.Zaman)
	}
	if err := ekle(ctx, s, "bilgisayar_dakika", p.No, a, p.Dakika); err != nil {
		return err
	}
	if err := ekle(ctx, s, "program_dakika", p.No, a, p.Program); err != nil {
		return err
	}
	if err := ekle(ctx, s, "ag_hedef", p.No, b, p.Hedef); err != nil {
		return err
	}
	if err := ekle(ctx, s, "olay", p.No, a, p.Olay); err != nil {
		return err
	}
	if err := ekle(ctx, s, "eklenti", p.No, b, p.Eklenti); err != nil {
		return err
	}
	if son == 0 {
		return nil
	}
	return ekle(ctx, s, "cihaz", p.No, b, []isim{{p.HostName, p.DeskNo, p.Isletim, p.Surum, son}})
}

// Bir tablonun satırlarını tek blokta ekler. Aynı paket yeniden gelirse
// ClickHouse aynı belirteci ikinci kez saymaz; yarım kalan paket güvenle tekrarlanır.
func ekle[T any](ctx context.Context, s *sunucu, tablo, no string, kim sahip, satirlar []T) error {
	if len(satirlar) == 0 {
		return nil
	}
	var g bytes.Buffer
	bas, err := json.Marshal(kim)
	if err != nil {
		return err
	}
	for i := range satirlar {
		satir, err := json.Marshal(satirlar[i])
		if err != nil {
			return err
		}
		// {"cihaz":..} ile {"zaman":..} nesnelerini birleştir
		g.Write(bas[:len(bas)-1])
		g.WriteByte(',')
		g.Write(satir[1:])
		g.WriteByte('\n')
	}
	q := url.Values{
		"database":                   {"izleme"},
		"query":                      {"INSERT INTO " + tablo + " FORMAT JSONEachRow"},
		"insert_deduplication_token": {kim.Cihaz + ":" + no + ":" + tablo},
		"max_insert_block_size":      {"1000000"},
	}
	r, err := http.NewRequestWithContext(ctx, http.MethodPost, s.chURL+"/?"+q.Encode(), &g)
	if err != nil {
		return err
	}
	r.Header.Set("X-ClickHouse-User", "yazici")
	r.Header.Set("X-ClickHouse-Key", s.chSifre)
	y, err := s.istemci.Do(r)
	if err != nil {
		return err
	}
	defer y.Body.Close()
	ileti, _ := io.ReadAll(io.LimitReader(y.Body, 500))
	if y.StatusCode != http.StatusOK {
		return fmt.Errorf("%s: %d %s", tablo, y.StatusCode, strings.TrimSpace(string(ileti)))
	}
	return nil
}

func (s *sunucu) saglik(w http.ResponseWriter, r *http.Request) {
	ctx, iptal := context.WithTimeout(r.Context(), 3*time.Second)
	defer iptal()
	i, _ := http.NewRequestWithContext(ctx, http.MethodGet, s.chURL+"/ping", nil)
	y, err := s.istemci.Do(i)
	if err != nil {
		hata(w, http.StatusServiceUnavailable, "veritabanı yok")
		return
	}
	y.Body.Close()
	_, _ = io.WriteString(w, "ok\n")
}

func (s *sunucu) yollar() http.Handler {
	m := http.NewServeMux()
	m.HandleFunc("POST /v1/kayit", s.kayit)
	m.HandleFunc("POST /v1/veri", s.veri)
	m.HandleFunc("GET /saglik", s.saglik)
	m.HandleFunc("GET /v1/panel/bilgisayarlar", s.panel(s.bilgisayarlar))
	m.HandleFunc("GET /v1/panel/bilgisayarlar/{cihaz}", s.panel(s.bilgisayar))
	m.HandleFunc("GET /v1/panel/olaylar", s.panel(s.olaylar))
	return m
}

func yeniSunucu(ana, kayit, chURL, chSifre string) (*sunucu, error) {
	if len(ana) < 32 || len(kayit) < 32 || chSifre == "" {
		return nil, errors.New("IZLEME_ANA_ANAHTAR ve IZLEME_KAYIT_ANAHTARI en az 32 karakter olmalı, IZLEME_YAZICI_SIFRE boş olamaz")
	}
	return &sunucu{
		ana: []byte(ana), kayitAnahtari: []byte(kayit), chURL: strings.TrimRight(chURL, "/"), chSifre: chSifre,
		istemci:    &http.Client{Timeout: 40 * time.Second, Transport: &http.Transport{MaxIdleConnsPerHost: 32}},
		simdi:      time.Now,
		kayitSinir: sinir{enCok: 10, pencere: time.Hour},
		veriSinir:  sinir{enCok: 60, pencere: 5 * time.Minute},
		mesgul:     make(chan struct{}, 32),
		engelli:    map[string]bool{},
	}, nil
}

func main() {
	if len(os.Args) > 1 && os.Args[1] == "saglik" {
		y, err := http.Get("http://127.0.0.1:8130/saglik")
		if err != nil || y.StatusCode != http.StatusOK {
			os.Exit(1)
		}
		return
	}
	s, err := yeniSunucu(os.Getenv("IZLEME_ANA_ANAHTAR"), os.Getenv("IZLEME_KAYIT_ANAHTARI"),
		os.Getenv("IZLEME_CLICKHOUSE"), os.Getenv("IZLEME_YAZICI_SIFRE"))
	if err != nil {
		log.Fatal(err)
	}
	if k := os.Getenv("IZLEME_PANEL_ANAHTARI"); k != "" {
		if len(k) < 32 || os.Getenv("IZLEME_OKUYUCU_SIFRE") == "" {
			log.Fatal("IZLEME_PANEL_ANAHTARI en az 32 karakter olmalı, IZLEME_OKUYUCU_SIFRE boş olamaz")
		}
		s.panelAnahtari, s.okuSifre = []byte(k), os.Getenv("IZLEME_OKUYUCU_SIFRE")
	}
	for _, c := range strings.Fields(strings.ReplaceAll(os.Getenv("IZLEME_ENGELLI_CIHAZLAR"), ",", " ")) {
		s.engelli[c] = true
	}
	h := &http.Server{Addr: ":8130", Handler: s.yollar(), ReadHeaderTimeout: 10 * time.Second,
		ReadTimeout: 60 * time.Second, WriteTimeout: 90 * time.Second, IdleTimeout: 60 * time.Second}
	ctx, dur := signal.NotifyContext(context.Background(), syscall.SIGTERM, os.Interrupt)
	defer dur()
	go func() {
		<-ctx.Done()
		k, i := context.WithTimeout(context.Background(), 20*time.Second)
		defer i()
		_ = h.Shutdown(k)
	}()
	log.Print("toplama servisi :8130")
	if err := h.ListenAndServe(); !errors.Is(err, http.ErrServerClosed) {
		log.Fatal(err)
	}
}
