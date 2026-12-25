package main

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"regexp"
	"strings"
)

// Kimlik kaydı tutulmaz: cihazın anahtarı, sunucudaki ana anahtarla cihaz
// numarasından hesaplanır. Çalınan bir anahtar yalnızca o cihaz adına veri
// ekleyebilir; hiçbir veriyi okuyamaz.
var cihazBicimi = regexp.MustCompile(`^[0-9a-f]{24}$`)

func yeniCihaz() string {
	b := make([]byte, 12)
	if _, err := rand.Read(b); err != nil {
		panic(err)
	}
	return hex.EncodeToString(b)
}

func cihazAnahtari(ana []byte, cihaz string) string {
	m := hmac.New(sha256.New, ana)
	m.Write([]byte("izleme-cihaz-v1:" + cihaz))
	return hex.EncodeToString(m.Sum(nil))
}

// "Bearer <cihaz>.<anahtar>" doğruysa cihaz numarasını verir.
func cihazDogrula(ana []byte, baslik string) (string, bool) {
	jeton, ok := strings.CutPrefix(baslik, "Bearer ")
	if !ok {
		return "", false
	}
	cihaz, anahtar, ok := strings.Cut(jeton, ".")
	if !ok || !cihazBicimi.MatchString(cihaz) {
		return "", false
	}
	return cihaz, hmac.Equal([]byte(anahtar), []byte(cihazAnahtari(ana, cihaz)))
}
