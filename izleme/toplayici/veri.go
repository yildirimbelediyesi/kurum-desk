package main

import (
	"errors"
	"fmt"
	"net/netip"
	"regexp"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"
)

// Hizmetin gönderdiği paket. Bilinmeyen alanlar reddedilir: hizmete yanlışlıkla
// yeni bir veri eklenirse sessizce kaydedilmesin.
type paket struct {
	No       string    `json:"no"`
	HostName string    `json:"host_name"`
	DeskNo   string    `json:"desk_no"`
	Isletim  string    `json:"isletim"`
	Surum    string    `json:"surum"`
	Dakika   []dakika  `json:"dakika"`
	Program  []program `json:"program"`
	Hedef    []hedef   `json:"hedef"`
	Olay     []olay    `json:"olay"`
	Eklenti  []eklenti `json:"eklenti"`
}

// Cihaz ve Birim istemciden alınmaz, sunucu doldurur.
type sahip struct {
	Cihaz string `json:"cihaz"`
	Birim string `json:"birim,omitempty"`
}

type dakika struct {
	Zaman         int64    `json:"zaman"`
	CPU           float32  `json:"cpu_yuzde"`
	RamKullanilan uint64   `json:"ram_kullanilan"`
	RamToplam     uint64   `json:"ram_toplam"`
	Takas         float32  `json:"takas_sayfa_sn"`
	DiskOkuma     uint64   `json:"disk_okuma"`
	DiskYazma     uint64   `json:"disk_yazma"`
	DiskBekleme   float32  `json:"disk_bekleme_ms"`
	DiskDolu      float32  `json:"disk_dolu_yuzde"`
	AgGonderilen  uint64   `json:"ag_gonderilen"`
	AgAlinan      uint64   `json:"ag_alinan"`
	Gecit         *float32 `json:"gecit_ms"`
	DNS           *float32 `json:"dns_ms"`
	Sunucu        *float32 `json:"sunucu_ms"`
}

type program struct {
	Zaman         int64   `json:"zaman"`
	Program       string  `json:"program"`
	PID           uint32  `json:"pid"`
	Baslama       int64   `json:"baslama"`
	CPU           float32 `json:"cpu_yuzde"`
	Ram           uint64  `json:"ram"`
	DiskOkuma     uint64  `json:"disk_okuma"`
	DiskYazma     uint64  `json:"disk_yazma"`
	IcGonderilen  uint64  `json:"ic_gonderilen"`
	IcAlinan      uint64  `json:"ic_alinan"`
	NetGonderilen uint64  `json:"net_gonderilen"`
	NetAlinan     uint64  `json:"net_alinan"`
}

type hedef struct {
	Zaman      int64  `json:"zaman"`
	Program    string `json:"program"`
	Hedef      string `json:"hedef"`
	Port       uint16 `json:"port"`
	Deneme     uint32 `json:"deneme"`
	Basarisiz  uint32 `json:"basarisiz"`
	Gonderilen uint64 `json:"gonderilen"`
	Alinan     uint64 `json:"alinan"`
}

type olay struct {
	Zaman       int64  `json:"zaman"`
	Tur         string `json:"tur"`
	Program     string `json:"program"`
	Yol         string `json:"yol"`
	Ozet        string `json:"ozet"`
	Imzalayan   string `json:"imzalayan"`
	ImzaGecerli uint8  `json:"imza_gecerli"`
	UstProgram  string `json:"ust_program"`
	Ayrinti     string `json:"ayrinti"`
}

type eklenti struct {
	Guncelleme int64    `json:"guncelleme"`
	Tarayici   string   `json:"tarayici"`
	ID         string   `json:"eklenti_id"`
	Ad         string   `json:"ad"`
	Surum      string   `json:"surum"`
	Izinler    []string `json:"izinler"`
	TumSiteler uint8    `json:"tum_siteler"`
	Magazadan  uint8    `json:"magazadan"`
	Kaldirildi uint8    `json:"kaldirildi"`
}

const (
	enCokDakika  = 1500 // bir günden biraz fazla
	enCokProgram = 60000
	enCokHedef   = 20000
	enCokOlay    = 5000
	enCokEklenti = 2000
)

var (
	paketNo    = regexp.MustCompile(`^[0-9a-f]{32}$`)
	deskNo     = regexp.MustCompile(`^([0-9]{9})?$`)
	ozetBicimi = regexp.MustCompile(`^([0-9a-f]{64})?$`)
	// Hizmet kullanıcı klasörünü kısaltır; yine de geçerse sunucu da kısaltır.
	kullaniciYolu = regexp.MustCompile(`(?i)[a-z]:\\users\\[^\\"]+`)
	olayTurleri   = map[string]bool{
		"yeni_program": true, "supheli_baslatma": true, "baslangic_eklendi": true, "baslangic_kalkti": true,
		"hizmet_eklendi": true, "hizmet_kalkti": true, "gorev_eklendi": true, "gorev_kalkti": true,
		"eklenti_eklendi": true, "eklenti_kalkti": true, "yayilma": true, "duzenli_baglanti": true,
		"defender_durum": true, "defender_tespit": true,
	}
)

func metin(s string, enCok int) string {
	s = strings.Map(func(r rune) rune {
		if r == utf8.RuneError || !unicode.IsPrint(r) {
			return -1
		}
		return r
	}, s)
	s = kullaniciYolu.ReplaceAllString(s, "%USERPROFILE%")
	if r := []rune(s); len(r) > enCok {
		return string(r[:enCok])
	}
	return s
}

func (p *paket) denetle(simdi time.Time) error {
	if !paketNo.MatchString(p.No) {
		return errors.New("paket numarası geçersiz")
	}
	if !deskNo.MatchString(p.DeskNo) {
		return errors.New("Desk numarası geçersiz")
	}
	if len(p.Dakika) > enCokDakika || len(p.Program) > enCokProgram || len(p.Hedef) > enCokHedef ||
		len(p.Olay) > enCokOlay || len(p.Eklenti) > enCokEklenti {
		return errors.New("pakette çok fazla satır var")
	}
	enEski, enYeni := simdi.Add(-8*24*time.Hour).Unix(), simdi.Add(10*time.Minute).Unix()
	zaman := func(z int64) error {
		if z < enEski || z > enYeni {
			return fmt.Errorf("zaman aralık dışında: %d", z)
		}
		return nil
	}
	p.HostName, p.Isletim, p.Surum = metin(p.HostName, 64), metin(p.Isletim, 64), metin(p.Surum, 32)
	for i := range p.Dakika {
		if err := zaman(p.Dakika[i].Zaman); err != nil {
			return err
		}
	}
	for i := range p.Program {
		x := &p.Program[i]
		if err := zaman(x.Zaman); err != nil {
			return err
		}
		x.Program = metin(x.Program, 128)
		x.Baslama = max(0, min(x.Baslama, enYeni))
	}
	for i := range p.Hedef {
		x := &p.Hedef[i]
		if err := zaman(x.Zaman); err != nil {
			return err
		}
		if _, err := netip.ParseAddr(x.Hedef); err != nil {
			return errors.New("hedef adres geçersiz")
		}
		x.Program = metin(x.Program, 128)
	}
	for i := range p.Olay {
		x := &p.Olay[i]
		if err := zaman(x.Zaman); err != nil {
			return err
		}
		if !olayTurleri[x.Tur] || !ozetBicimi.MatchString(x.Ozet) || x.ImzaGecerli > 1 {
			return errors.New("olay geçersiz")
		}
		x.Program, x.Yol = metin(x.Program, 128), metin(x.Yol, 512)
		x.Imzalayan, x.UstProgram, x.Ayrinti = metin(x.Imzalayan, 128), metin(x.UstProgram, 128), metin(x.Ayrinti, 2000)
	}
	for i := range p.Eklenti {
		x := &p.Eklenti[i]
		if err := zaman(x.Guncelleme); err != nil {
			return err
		}
		if len(x.Izinler) > 100 || x.TumSiteler > 1 || x.Magazadan > 1 || x.Kaldirildi > 1 {
			return errors.New("eklenti geçersiz")
		}
		if x.Izinler == nil {
			x.Izinler = []string{}
		}
		for j := range x.Izinler {
			x.Izinler[j] = metin(x.Izinler[j], 200)
		}
		x.Tarayici, x.ID, x.Ad, x.Surum = metin(x.Tarayici, 32), metin(x.ID, 128), metin(x.Ad, 200), metin(x.Surum, 64)
	}
	return nil
}
