-- Bilgisayar listesi. Kimlik toplama servisinin verdiği rastgele numaradır; Desk numarası yalnızca eşleştirme içindir.
CREATE TABLE IF NOT EXISTS cihaz
(
    cihaz        String,
    host_name    String,
    desk_no      String,
    isletim      LowCardinality(String),
    surum        LowCardinality(String),
    son_gorulme  DateTime
)
ENGINE = ReplacingMergeTree(son_gorulme)
ORDER BY cihaz
TTL son_gorulme + INTERVAL 2 YEAR DELETE
SETTINGS non_replicated_deduplication_window = 10000;

-- Eklentinin açık/kapalı bilgisi yalnızca hesap ayarlarını da içeren dosyada durduğu için okunmuyor.
ALTER TABLE eklenti DROP COLUMN IF EXISTS etkin;
