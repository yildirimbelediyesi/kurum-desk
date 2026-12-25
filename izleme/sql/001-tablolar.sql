-- Desk izleme tabloları. Veritabanı adı komut satırından verilir: --database=izleme
-- Süreler öneridir; kesin değerleri hukuk birimi onaylayacak (ALTER TABLE ... MODIFY TTL ile değişir).
-- Özet görünümleri DEFINER ile çalışır: "yazici" hesabı tabloları okuyamadan ekleyebilsin.
-- TOPLANMAZ: gezilen sayfa, pencere başlığı, komut satırı, kullanıcı adı, dosya içeriği.

-- ===== Ayrıntı: 30 gün =====
CREATE TABLE IF NOT EXISTS bilgisayar_dakika
(
    zaman            DateTime CODEC(DoubleDelta, ZSTD(1)),
    cihaz            LowCardinality(String),
    birim            LowCardinality(String) DEFAULT 'Belirsiz',
    cpu_yuzde        Float32 CODEC(ZSTD(1)),
    ram_kullanilan   UInt64 CODEC(T64, ZSTD(1)),
    ram_toplam       UInt64 CODEC(T64, ZSTD(1)),
    takas_sayfa_sn   Float32 CODEC(ZSTD(1)),
    disk_okuma       UInt64 CODEC(T64, ZSTD(1)),
    disk_yazma       UInt64 CODEC(T64, ZSTD(1)),
    disk_bekleme_ms  Float32 CODEC(ZSTD(1)),
    disk_dolu_yuzde  Float32 CODEC(ZSTD(1)),
    ag_gonderilen    UInt64 CODEC(T64, ZSTD(1)),
    ag_alinan        UInt64 CODEC(T64, ZSTD(1)),
    -- 5 dakikada bir ölçülür, ölçüm yoksa NULL
    gecit_ms         Nullable(Float32),
    dns_ms           Nullable(Float32),
    sunucu_ms        Nullable(Float32),
    -- Kullanıcının yavaşlık hissedeceği dakika
    zorlandi         UInt8 MATERIALIZED cpu_yuzde >= 90
                        OR (ram_toplam > 0 AND ram_kullanilan >= ram_toplam * 0.95)
                        OR disk_bekleme_ms >= 100
)
ENGINE = MergeTree
PARTITION BY toYYYYMMDD(zaman)
ORDER BY (cihaz, zaman)
TTL zaman + INTERVAL 30 DAY DELETE
SETTINGS ttl_only_drop_parts = 1, non_replicated_deduplication_window = 10000;

-- CPU, bellek, disk ve ağda ilk 10'ar program (zorlanma anında tamamı)
CREATE TABLE IF NOT EXISTS program_dakika
(
    zaman           DateTime CODEC(DoubleDelta, ZSTD(1)),
    cihaz           LowCardinality(String),
    birim           LowCardinality(String) DEFAULT 'Belirsiz',
    program         LowCardinality(String),
    pid             UInt32 CODEC(ZSTD(1)),
    -- PID yeniden kullanılır; süreci başlama zamanı ayırır
    baslama         DateTime CODEC(ZSTD(1)),
    cpu_yuzde       Float32 CODEC(ZSTD(1)),
    ram             UInt64 CODEC(T64, ZSTD(1)),
    disk_okuma      UInt64 CODEC(T64, ZSTD(1)),
    disk_yazma      UInt64 CODEC(T64, ZSTD(1)),
    ic_gonderilen   UInt64 CODEC(T64, ZSTD(1)),
    ic_alinan       UInt64 CODEC(T64, ZSTD(1)),
    net_gonderilen  UInt64 CODEC(T64, ZSTD(1)),
    net_alinan      UInt64 CODEC(T64, ZSTD(1))
)
ENGINE = MergeTree
PARTITION BY toYYYYMMDD(zaman)
ORDER BY (cihaz, program, zaman)
TTL zaman + INTERVAL 30 DAY DELETE
SETTINGS ttl_only_drop_parts = 1, non_replicated_deduplication_window = 10000;

-- ===== Bağlanılan adresler: 7 gün, yalnızca güvenlik incelemesi =====
CREATE TABLE IF NOT EXISTS ag_hedef
(
    zaman         DateTime CODEC(DoubleDelta, ZSTD(1)),
    cihaz         LowCardinality(String),
    program       LowCardinality(String),
    hedef         IPv6,
    port          UInt16,
    deneme        UInt32,
    basarisiz     UInt32,
    gonderilen    UInt64 CODEC(T64, ZSTD(1)),
    alinan        UInt64 CODEC(T64, ZSTD(1))
)
ENGINE = MergeTree
PARTITION BY toYYYYMMDD(zaman)
ORDER BY (cihaz, program, zaman)
TTL zaman + INTERVAL 7 DAY DELETE
SETTINGS ttl_only_drop_parts = 1, non_replicated_deduplication_window = 10000;

-- ===== Güvenlik olayları: 1 yıl. Kaynak kullanımından bağımsızdır, "ilk 10" sınırı uygulanmaz =====
CREATE TABLE IF NOT EXISTS olay
(
    zaman         DateTime CODEC(DoubleDelta, ZSTD(1)),
    cihaz         LowCardinality(String),
    birim         LowCardinality(String) DEFAULT 'Belirsiz',
    tur           Enum8(
                      'yeni_program' = 1, 'supheli_baslatma' = 2,
                      'baslangic_eklendi' = 3, 'baslangic_kalkti' = 4,
                      'hizmet_eklendi' = 5, 'hizmet_kalkti' = 6,
                      'gorev_eklendi' = 7, 'gorev_kalkti' = 8,
                      'eklenti_eklendi' = 9, 'eklenti_kalkti' = 10,
                      'yayilma' = 11, 'duzenli_baglanti' = 12,
                      'defender_durum' = 13, 'defender_tespit' = 14),
    program       LowCardinality(String),
    -- Kullanıcı klasörü hizmette %USERPROFILE% olarak kısaltılır
    yol           String CODEC(ZSTD(3)),
    ozet          FixedString(64) DEFAULT '',
    imzalayan     LowCardinality(String),
    imza_gecerli  UInt8,
    ust_program   LowCardinality(String),
    ayrinti       String CODEC(ZSTD(3))
)
ENGINE = MergeTree
PARTITION BY toYYYYMM(zaman)
ORDER BY (tur, cihaz, zaman)
TTL zaman + INTERVAL 1 YEAR DELETE
SETTINGS non_replicated_deduplication_window = 10000;

-- Kurumda görülen her program: ilk ne zaman, kaç bilgisayarda?
CREATE TABLE IF NOT EXISTS program_envanteri
(
    ozet          FixedString(64),
    ilk_gorulme   SimpleAggregateFunction(min, DateTime),
    son_gorulme   SimpleAggregateFunction(max, DateTime),
    program       SimpleAggregateFunction(any, String),
    imzalayan     SimpleAggregateFunction(any, String),
    imza_gecerli  SimpleAggregateFunction(max, UInt8),
    cihazlar      AggregateFunction(uniqExact, String)
)
ENGINE = AggregatingMergeTree
ORDER BY ozet
TTL son_gorulme + INTERVAL 2 YEAR DELETE
SETTINGS non_replicated_deduplication_window = 10000;

CREATE MATERIALIZED VIEW IF NOT EXISTS program_envanteri_mv TO program_envanteri
DEFINER = default SQL SECURITY DEFINER AS
SELECT ozet, min(zaman) AS ilk_gorulme, max(zaman) AS son_gorulme,
       any(toString(olay.program)) AS program, any(toString(olay.imzalayan)) AS imzalayan,
       max(olay.imza_gecerli) AS imza_gecerli, uniqExactState(toString(cihaz)) AS cihazlar
FROM olay WHERE tur = 'yeni_program' GROUP BY ozet;

-- Tarayıcı eklentilerinin son durumu
CREATE TABLE IF NOT EXISTS eklenti
(
    guncelleme     DateTime,
    cihaz          LowCardinality(String),
    tarayici       LowCardinality(String),
    eklenti_id     String,
    ad             String,
    surum          String,
    izinler        Array(LowCardinality(String)),
    tum_siteler    UInt8,
    magazadan      UInt8,
    etkin          UInt8,
    kaldirildi     UInt8 DEFAULT 0
)
ENGINE = ReplacingMergeTree(guncelleme)
ORDER BY (cihaz, tarayici, eklenti_id)
TTL guncelleme + INTERVAL 1 YEAR DELETE
SETTINGS non_replicated_deduplication_window = 10000;

-- ===== Saatlik: 6 ay =====
CREATE TABLE IF NOT EXISTS bilgisayar_saat
(
    saat           DateTime,
    cihaz          LowCardinality(String),
    birim          LowCardinality(String),
    dakika         SimpleAggregateFunction(sum, UInt64),
    zorlanan       SimpleAggregateFunction(sum, UInt64),
    cpu_ort        AggregateFunction(avg, Float32),
    cpu_enb        SimpleAggregateFunction(max, Float32),
    ram_yuzde_ort  AggregateFunction(avg, Float32),
    ram_yuzde_enb  SimpleAggregateFunction(max, Float32),
    disk_bek_enb   SimpleAggregateFunction(max, Float32),
    ag_gonderilen  SimpleAggregateFunction(sum, UInt64),
    ag_alinan      SimpleAggregateFunction(sum, UInt64),
    gecit_ms       AggregateFunction(quantiles(0.5, 0.95), Nullable(Float32)),
    dns_ms         AggregateFunction(quantiles(0.5, 0.95), Nullable(Float32)),
    sunucu_ms      AggregateFunction(quantiles(0.5, 0.95), Nullable(Float32))
)
ENGINE = AggregatingMergeTree
PARTITION BY toYYYYMM(saat)
ORDER BY (cihaz, saat, birim)
TTL saat + INTERVAL 6 MONTH DELETE
SETTINGS non_replicated_deduplication_window = 10000;

CREATE MATERIALIZED VIEW IF NOT EXISTS bilgisayar_saat_mv TO bilgisayar_saat
DEFINER = default SQL SECURITY DEFINER AS
SELECT toStartOfHour(zaman) AS saat, cihaz, birim,
       count() AS dakika, sum(zorlandi) AS zorlanan,
       avgState(cpu_yuzde) AS cpu_ort, max(cpu_yuzde) AS cpu_enb,
       avgState(toFloat32(if(ram_toplam = 0, 0, ram_kullanilan / ram_toplam * 100))) AS ram_yuzde_ort,
       max(toFloat32(if(ram_toplam = 0, 0, ram_kullanilan / ram_toplam * 100))) AS ram_yuzde_enb,
       max(disk_bekleme_ms) AS disk_bek_enb,
       sum(bilgisayar_dakika.ag_gonderilen) AS ag_gonderilen, sum(bilgisayar_dakika.ag_alinan) AS ag_alinan,
       quantilesState(0.5, 0.95)(bilgisayar_dakika.gecit_ms) AS gecit_ms,
       quantilesState(0.5, 0.95)(bilgisayar_dakika.dns_ms) AS dns_ms,
       quantilesState(0.5, 0.95)(bilgisayar_dakika.sunucu_ms) AS sunucu_ms
FROM bilgisayar_dakika GROUP BY saat, cihaz, birim;

-- ===== Günlük: 2 yıl =====
CREATE TABLE IF NOT EXISTS bilgisayar_gun
(
    gun             Date,
    cihaz           LowCardinality(String),
    birim           LowCardinality(String),
    dakika          SimpleAggregateFunction(sum, UInt64),
    zorlanan        SimpleAggregateFunction(sum, UInt64),
    cpu_ort         AggregateFunction(avg, Float32),
    cpu_enb         SimpleAggregateFunction(max, Float32),
    ram_yuzde_enb   SimpleAggregateFunction(max, Float32),
    disk_dolu_yuzde SimpleAggregateFunction(max, Float32),
    ag_gonderilen   SimpleAggregateFunction(sum, UInt64),
    ag_alinan       SimpleAggregateFunction(sum, UInt64)
)
ENGINE = AggregatingMergeTree
PARTITION BY toYYYYMM(gun)
ORDER BY (cihaz, gun, birim)
TTL gun + INTERVAL 2 YEAR DELETE
SETTINGS non_replicated_deduplication_window = 10000;

CREATE MATERIALIZED VIEW IF NOT EXISTS bilgisayar_gun_mv TO bilgisayar_gun
DEFINER = default SQL SECURITY DEFINER AS
SELECT toDate(zaman) AS gun, cihaz, birim, count() AS dakika, sum(zorlandi) AS zorlanan,
       avgState(cpu_yuzde) AS cpu_ort, max(cpu_yuzde) AS cpu_enb,
       max(toFloat32(if(ram_toplam = 0, 0, ram_kullanilan / ram_toplam * 100))) AS ram_yuzde_enb,
       max(bilgisayar_dakika.disk_dolu_yuzde) AS disk_dolu_yuzde,
       sum(bilgisayar_dakika.ag_gonderilen) AS ag_gonderilen, sum(bilgisayar_dakika.ag_alinan) AS ag_alinan
FROM bilgisayar_dakika GROUP BY gun, cihaz, birim;

CREATE TABLE IF NOT EXISTS program_gun
(
    gun             Date,
    cihaz           LowCardinality(String),
    birim           LowCardinality(String),
    program         LowCardinality(String),
    -- İlk 10'a girdiği dakika sayısı; çalışma süresi değildir
    listede_dakika  SimpleAggregateFunction(sum, UInt64),
    cpu_toplam      SimpleAggregateFunction(sum, Float64),
    ram_enb         SimpleAggregateFunction(max, UInt64),
    disk_toplam     SimpleAggregateFunction(sum, UInt64),
    ic_trafik       SimpleAggregateFunction(sum, UInt64),
    net_gonderilen  SimpleAggregateFunction(sum, UInt64),
    net_alinan      SimpleAggregateFunction(sum, UInt64)
)
ENGINE = AggregatingMergeTree
PARTITION BY toYYYYMM(gun)
ORDER BY (cihaz, gun, program, birim)
TTL gun + INTERVAL 2 YEAR DELETE
SETTINGS non_replicated_deduplication_window = 10000;

CREATE MATERIALIZED VIEW IF NOT EXISTS program_gun_mv TO program_gun
DEFINER = default SQL SECURITY DEFINER AS
SELECT toDate(zaman) AS gun, cihaz, birim, program, count() AS listede_dakika,
       sum(toFloat64(cpu_yuzde)) AS cpu_toplam, max(ram) AS ram_enb,
       sum(disk_okuma + disk_yazma) AS disk_toplam, sum(ic_gonderilen + ic_alinan) AS ic_trafik,
       sum(program_dakika.net_gonderilen) AS net_gonderilen, sum(program_dakika.net_alinan) AS net_alinan
FROM program_dakika GROUP BY gun, cihaz, birim, program;

-- ===== Aylık: süresiz, bilgisayar ve kişi bilgisi yok. Yıllık rapor buradan toplanır =====
CREATE TABLE IF NOT EXISTS birim_ay
(
    ay             Date,
    birim          LowCardinality(String),
    dakika         SimpleAggregateFunction(sum, UInt64),
    zorlanan       SimpleAggregateFunction(sum, UInt64),
    cpu_ort        AggregateFunction(avg, Float32),
    ag_gonderilen  SimpleAggregateFunction(sum, UInt64),
    ag_alinan      SimpleAggregateFunction(sum, UInt64)
)
ENGINE = AggregatingMergeTree
ORDER BY (birim, ay)
SETTINGS non_replicated_deduplication_window = 10000;

CREATE MATERIALIZED VIEW IF NOT EXISTS birim_ay_mv TO birim_ay
DEFINER = default SQL SECURITY DEFINER AS
SELECT toStartOfMonth(zaman) AS ay, birim, count() AS dakika, sum(zorlandi) AS zorlanan,
       avgState(cpu_yuzde) AS cpu_ort,
       sum(bilgisayar_dakika.ag_gonderilen) AS ag_gonderilen, sum(bilgisayar_dakika.ag_alinan) AS ag_alinan
FROM bilgisayar_dakika GROUP BY ay, birim;
