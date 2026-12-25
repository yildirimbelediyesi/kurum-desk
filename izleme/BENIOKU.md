# Bilgisayar sağlığı (isteğe bağlı)

Windows bilgisayarlardan yük ve güvenlik bilgisi toplar, yönetim panelindeki "Bilgisayar sağlığı" sayfasında gösterir.

```
Windows hizmeti ──5 dakikada bir──> nginx ──> toplayici ──> ClickHouse
                                                  ^
                        yönetim paneli ──> Desk sunucusu
```

> **Kurmadan önce:** Bu bölüm çalışanların bilgisayarlarından veri toplar. Ülkenizin kişisel veri mevzuatına (Türkiye'de KVKK)
> göre bilgilendirme yapmak ve saklama sürelerini belirlemek kurulumu yapan kurumun sorumluluğundadır.

**Toplanır:** işlemci, bellek, disk ve ağ kullanımı; en çok kaynak kullanan programlar; programların bağlandığı ağ adresleri (7 gün);
yeni programlar, başlangıç kayıtları, hizmetler, zamanlanmış görevler; tarayıcı eklentileri; Windows Defender durumu.
**Toplanmaz:** ekran görüntüsü, tuş vuruşu, gezilen sayfalar, pencere başlıkları, dosya içeriği, komut satırları, kullanıcı adı.
Hizmet yalnızca okur; hiçbir programı durdurmaz ya da silmez.

## Kurulum

1. Docker olan bir Linux sunucuda, bu klasörde root olarak `./kur.sh`. Şifreleri ve anahtarları üretip `.env` dosyasına yazar.
   Tekrar çalıştırmak güvenlidir. İsterseniz `.env` içine şunları ekleyin:

   | Ayar | Varsayılan | Açıklama |
   |---|---|---|
   | `IZLEME_DINLE` | `127.0.0.1` | Toplama servisinin dinlediği iç adres. Desk sunucusu aynı makinede Docker içindeyse `172.17.0.1`. Herkese açık bir adres yazmayın |
   | `IZLEME_CPU`, `IZLEME_BELLEK` | `4`, `8g` | ClickHouse sınırları |
   | `IZLEME_IC_AG`, `IZLEME_GIRIS_AGI` | `172.30.251.0/24`, `172.30.252.0/24` | Ağınızla çakışırsa değiştirin |

2. nginx'e `nginx-izleme.conf.ornek` eklenir. Yalnızca bu iki yol açılır.
3. Desk sunucusunun `.env` dosyasına `MONITORING_URL` ve `MONITORING_KEY` (= `IZLEME_PANEL_ANAHTARI`) yazılır.
4. Hizmet derlenir: `cd hizmet && cargo build --release`.
5. Paketi üreten bilgisayarda `izleme/paket-ayar.json` oluşturulur, sonra `scripts\package_qd_win.bat` çalıştırılır:
   ```json
   {"sunucu": "https://desk.example.com/izleme", "kayit_anahtari": "<IZLEME_KAYIT_ANAHTARI>"}
   ```
   Bu dosya yoksa paket izleme hizmeti olmadan üretilir. Varsa **kurulum paketi kayıt anahtarını içerir: herkese açık yerde paylaşmayın.**

## Bilgi

- `.env`, `paket-ayar.json` ve `users/kullanicilar.xml` depoya girmez.
- `sql/` içindeki tabloları `kur.sh` oluşturur, var olanı değiştirmez. Değişiklik için yeni numaralı bir SQL dosyası eklenir.
- Özet tablolar sorguda `sum()`, `max()`, `avgMerge()` ile toplanmalıdır.
- `IZLEME_ANA_ANAHTAR` değişirse bütün bilgisayarların yeniden kaydolması gerekir.
- Sorgu ekranı: `docker exec -it izleme-clickhouse clickhouse-client --database=izleme`
- Sınama: `toplayici` içinde `go vet ./... && go test ./...`, `hizmet` içinde `cargo test`.
- Elle deneme: içinde `ayar.json` olan bir klasörle `desk-izleme.exe konsol --klasor <klasör> --sure 600`.
  Düz `http` yalnızca aynı bilgisayar için kabul edilir. Program başına ağ kullanımı yönetici yetkisi ister.
