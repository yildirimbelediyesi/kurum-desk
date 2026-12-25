#!/bin/bash
# Linux sunucuda, bu klasörün içinde root olarak çalıştırılır. Tekrar çalıştırmak güvenlidir: şifreler ve veri korunur.
set -euo pipefail
cd "$(dirname "$0")"
umask 077
if [ ! -f .env ]; then
  printf 'IZLEME_YAZICI_SIFRE=%s\nIZLEME_OKUYUCU_SIFRE=%s\n' "$(openssl rand -hex 24)" "$(openssl rand -hex 24)" > .env
  echo "Şifreler oluşturuldu: $(pwd)/.env"
fi
# Sonradan eklenen anahtarlar. Ana anahtar değişirse bütün bilgisayarların yeniden kaydolması gerekir.
for a in IZLEME_ANA_ANAHTAR IZLEME_KAYIT_ANAHTARI IZLEME_PANEL_ANAHTARI; do
  grep -q "^$a=" .env || printf '%s=%s\n' "$a" "$(openssl rand -hex 32)" >> .env
done
. ./.env
ozet() { printf '%s' "$1" | sha256sum | cut -d' ' -f1; }
sed -e "s/@YAZICI@/$(ozet "$IZLEME_YAZICI_SIFRE")/" -e "s/@OKUYUCU@/$(ozet "$IZLEME_OKUYUCU_SIFRE")/" \
  -e "s#@IC_AG@#${IZLEME_IC_AG:-172.30.251.0/24}#" users/kullanicilar.xml.ornek > users/kullanicilar.xml
mkdir -p veri
chmod 711 . config users sql
chmod 644 config/izleme.xml sql/*.sql
# ClickHouse kapsayıcıda 101 numaralı kullanıcıyla çalışır
chown 101:101 veri users/kullanicilar.xml
docker compose up -d --wait clickhouse
docker exec izleme-clickhouse clickhouse-client --query "CREATE DATABASE IF NOT EXISTS izleme"
for f in sql/*.sql; do
  docker exec izleme-clickhouse clickhouse-client --database=izleme --queries-file "/$f"
done
docker compose up -d --build --wait
echo "Hazır: $(docker exec izleme-clickhouse clickhouse-client --query "SELECT count() FROM system.tables WHERE database='izleme'") tablo ve görünüm"
