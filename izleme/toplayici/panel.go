package main

// Yönetim panelinin okuma uçları. Yalnızca Desk sunucusu çağırır; nginx bu yolları dışarı açmaz.
// Bağlanılan adresler (ag_hedef) buradan verilmez.

import (
	"context"
	"crypto/hmac"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"time"
)

// 2: hemen bakılmalı, 1: incelenmeli, 0: bilgi.
// Kullanıcı klasöründen başlayan kayıtlar çoğu zaman olağandır; rastgele büyük harfli
// klasör ise imzalı programa zararlı dosya yükletme yönteminde sık görülür.
const onemSQL = `multiIf(
	tur IN ('yayilma','supheli_baslatma','defender_tespit'), 2,
	tur IN ('baslangic_eklendi','gorev_eklendi','hizmet_eklendi') AND startsWith(yol, '%USERPROFILE%') AND match(yol, '\\\\[A-Z]{12,}\\\\'), 2,
	tur IN ('baslangic_eklendi','gorev_eklendi','hizmet_eklendi') AND startsWith(yol, '%USERPROFILE%'), 1,
	tur = 'defender_durum' AND (JSONExtractBool(ayrinti,'calisiyor') = 0 OR JSONExtractBool(ayrinti,'gercek_zamanli') = 0), 1,
	0)`

const bilgisayarlarSQL = `
SELECT c.cihaz AS cihaz, c.host_name AS host_name, c.isletim AS isletim, c.surum AS surum, c.son AS son_gorulme,
       d.dakika AS dakika, d.zorlanan AS zorlanan, d.cpu AS cpu, d.ram AS ram, d.ram_boy AS ram_toplam, d.disk AS disk,
       o.uyari AS uyari, o.incele AS incele, o.defender AS defender
FROM (SELECT cihaz, argMax(host_name, son_gorulme) AS host_name, argMax(isletim, son_gorulme) AS isletim,
             argMax(surum, son_gorulme) AS surum, toUnixTimestamp(max(son_gorulme)) AS son FROM cihaz GROUP BY cihaz) AS c
LEFT JOIN (SELECT cihaz, count() AS dakika, sum(zorlandi) AS zorlanan, round(argMax(cpu_yuzde, zaman), 1) AS cpu,
             round(argMax(if(ram_toplam = 0, 0, ram_kullanilan / ram_toplam * 100), zaman), 1) AS ram,
             max(bilgisayar_dakika.ram_toplam) AS ram_boy, round(argMax(disk_dolu_yuzde, zaman), 1) AS disk
           FROM bilgisayar_dakika WHERE zaman > now() - 86400 GROUP BY cihaz) AS d ON d.cihaz = c.cihaz
LEFT JOIN (SELECT cihaz, uniqExactIf((tur, yol), zaman > now() - 7 * 86400 AND onem = 2) AS uyari,
             uniqExactIf((tur, yol), zaman > now() - 7 * 86400 AND onem = 1) AS incele,
             argMaxIf(ayrinti, zaman, tur = 'defender_durum') AS defender
           FROM (SELECT *, ` + onemSQL + ` AS onem FROM olay) GROUP BY cihaz) AS o ON o.cihaz = c.cihaz
ORDER BY uyari DESC, zorlanan DESC, host_name LIMIT 5000`

const seriSQL = `
SELECT toUnixTimestamp(toStartOfInterval(zaman, toIntervalSecond({adim:UInt32}))) AS t,
       round(avg(cpu_yuzde), 1) AS cpu, round(avg(if(ram_toplam = 0, 0, ram_kullanilan / ram_toplam * 100)), 1) AS ram,
       round(max(disk_bekleme_ms), 1) AS disk_bekleme, sum(ag_alinan) AS alinan, sum(ag_gonderilen) AS gonderilen,
       round(avg(gecit_ms), 1) AS gecit, round(avg(dns_ms), 1) AS dns, round(avg(sunucu_ms), 1) AS sunucu,
       sum(zorlandi) AS zorlanan, count() AS dakika
FROM bilgisayar_dakika WHERE cihaz = {cihaz:String} AND zaman > now() - {sure:UInt32} GROUP BY t ORDER BY t`

// Aynı programın süreçleri önce dakika içinde toplanır; ortalama bütün süreye bölünür.
const programSQL = `
WITH (SELECT count() FROM bilgisayar_dakika WHERE cihaz = {cihaz:String} AND zaman > now() - {sure:UInt32}) AS toplam
SELECT program, round(sum(c) / greatest(toplam, 1), 2) AS cpu_ort, round(max(c), 1) AS cpu_enb, max(r) AS ram_enb,
       sum(d) AS disk, sum(n) AS internet, sum(i) AS kurum_ici, count() AS dakika
FROM (SELECT zaman, program, sum(cpu_yuzde) AS c, sum(ram) AS r, sum(disk_okuma + disk_yazma) AS d,
             sum(net_gonderilen + net_alinan) AS n, sum(ic_gonderilen + ic_alinan) AS i
      FROM program_dakika WHERE cihaz = {cihaz:String} AND zaman > now() - {sure:UInt32} GROUP BY zaman, program)
GROUP BY program ORDER BY cpu_ort DESC LIMIT 300`

const olaySQL = `
SELECT toUnixTimestamp(zaman) AS zaman, toString(tur) AS tur, program, yol, imzalayan, imza_gecerli, ust_program, ayrinti, onem
FROM (SELECT *, ` + onemSQL + ` AS onem FROM olay WHERE cihaz = {cihaz:String}) AS x
WHERE onem > 0 OR (JSONExtractBool(ayrinti, 'ilk_kayit') = 0 AND NOT (tur = 'yeni_program' AND (imza_gecerli = 1 OR JSONExtractBool(ayrinti, 'magaza_paketi'))))
ORDER BY onem DESC, x.zaman DESC LIMIT 200`

const eklentiSQL = `
SELECT tarayici, ad, eklenti_id, surum, izinler, tum_siteler, magazadan FROM eklenti FINAL
WHERE cihaz = {cihaz:String} AND kaldirildi = 0 ORDER BY magazadan, tum_siteler DESC, tarayici, ad LIMIT 500`

const cihazSQL = `
SELECT cihaz, host_name, isletim, surum, toUnixTimestamp(son_gorulme) AS son_gorulme
FROM cihaz FINAL WHERE cihaz = {cihaz:String}`

const olaylarSQL = `
SELECT toString(tur) AS tur, program, yol, any(x.imzalayan) AS imzalayan, max(x.onem) AS onem, uniqExact(cihaz) AS bilgisayar,
       toUnixTimestamp(max(olay_zamani)) AS zaman, groupUniqArray(10)((cihaz, ad)) AS ornek
FROM (SELECT o.*, o.zaman AS olay_zamani, c.host_name AS ad, ` + onemSQL + ` AS onem FROM olay AS o
      LEFT JOIN (SELECT cihaz, argMax(host_name, son_gorulme) AS host_name FROM cihaz GROUP BY cihaz) AS c ON c.cihaz = o.cihaz
      WHERE o.zaman > now() - {sure:UInt32}) AS x
WHERE x.onem > 0 GROUP BY tur, program, yol ORDER BY onem DESC, zaman DESC LIMIT 300`

// Bakılan süre (saat) → grafikteki nokta aralığı (sn)
var araliklar = map[int]int{1: 60, 24: 600, 168: 3600, 720: 14400}

var errOkuma = errors.New("okunamadı")

func (s *sunucu) oku(ctx context.Context, sorgu string, par map[string]string) (json.RawMessage, error) {
	q := url.Values{"database": {"izleme"}}
	for k, v := range par {
		q.Set("param_"+k, v)
	}
	r, err := http.NewRequestWithContext(ctx, http.MethodPost, s.chURL+"/?"+q.Encode(), strings.NewReader(sorgu+" FORMAT JSON"))
	if err != nil {
		return nil, err
	}
	r.Header.Set("X-ClickHouse-User", "okuyucu")
	r.Header.Set("X-ClickHouse-Key", s.okuSifre)
	y, err := s.istemci.Do(r)
	if err != nil {
		return nil, err
	}
	defer y.Body.Close()
	b, err := io.ReadAll(io.LimitReader(y.Body, 32<<20))
	if err != nil {
		return nil, err
	}
	var z struct {
		Data json.RawMessage `json:"data"`
	}
	if y.StatusCode != http.StatusOK || json.Unmarshal(b, &z) != nil || z.Data == nil {
		return nil, fmt.Errorf("%w: %d %.300s", errOkuma, y.StatusCode, b)
	}
	return z.Data, nil
}

func (s *sunucu) panel(f func(context.Context, *http.Request) (any, int, error)) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if len(s.panelAnahtari) == 0 || !hmac.Equal([]byte(r.Header.Get("X-Panel-Anahtari")), s.panelAnahtari) {
			hata(w, http.StatusUnauthorized, "panel anahtarı geçersiz")
			return
		}
		ctx, iptal := context.WithTimeout(r.Context(), 30*time.Second)
		defer iptal()
		v, kod, err := f(ctx, r)
		if err != nil {
			log.Printf("panel %s: %v", r.URL.Path, err)
			hata(w, http.StatusServiceUnavailable, "veritabanı okunamadı")
			return
		}
		if kod != 0 {
			hata(w, kod, http.StatusText(kod))
			return
		}
		w.Header().Set("Content-Type", "application/json; charset=utf-8")
		_ = json.NewEncoder(w).Encode(v)
	}
}

func (s *sunucu) bilgisayarlar(ctx context.Context, _ *http.Request) (any, int, error) {
	d, err := s.oku(ctx, bilgisayarlarSQL, nil)
	return map[string]any{"items": d}, 0, err
}

func (s *sunucu) bilgisayar(ctx context.Context, r *http.Request) (any, int, error) {
	cihaz := r.PathValue("cihaz")
	saat, _ := strconv.Atoi(r.URL.Query().Get("saat"))
	adim, ok := araliklar[saat]
	if !ok || !cihazBicimi.MatchString(cihaz) {
		return nil, http.StatusBadRequest, nil
	}
	par := map[string]string{"cihaz": cihaz, "adim": strconv.Itoa(adim), "sure": strconv.Itoa(saat * 3600)}
	k, err := s.oku(ctx, cihazSQL, par)
	if err != nil {
		return nil, 0, err
	}
	var satir []json.RawMessage
	if json.Unmarshal(k, &satir) != nil || len(satir) == 0 {
		return nil, http.StatusNotFound, nil
	}
	c := map[string]any{"bilgisayar": satir[0], "adim": adim}
	for ad, q := range map[string]string{"seri": seriSQL, "programlar": programSQL, "olaylar": olaySQL, "eklentiler": eklentiSQL} {
		if c[ad], err = s.oku(ctx, q, par); err != nil {
			return nil, 0, fmt.Errorf("%s: %w", ad, err)
		}
	}
	return c, 0, nil
}

func (s *sunucu) olaylar(ctx context.Context, r *http.Request) (any, int, error) {
	gun, _ := strconv.Atoi(r.URL.Query().Get("gun"))
	if gun < 1 || gun > 90 {
		return nil, http.StatusBadRequest, nil
	}
	d, err := s.oku(ctx, olaylarSQL, map[string]string{"sure": strconv.Itoa(gun * 86400)})
	return map[string]any{"items": d}, 0, err
}
