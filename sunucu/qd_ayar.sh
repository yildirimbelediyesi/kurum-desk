#!/bin/bash
# Sunucuda root olarak calisir: .env, sertifika, nginx ve coturn ayarlari.
# Sifreler burada uretilir ve yalnizca sunucuda kalir.
set -euo pipefail
umask 077
D=/srv/quickdesk
# Ayarlar ayar.env dosyasindan gelir (ornek: ayar.env.ornek)
AYAR=${QD_AYAR:-/etc/quickdesk/ayar.env}
[ -r "$AYAR" ] || { echo "Ayar dosyasi yok: $AYAR"; exit 1; }
. "$AYAR"
: "${ALAN:?}" "${DIS_IP:?}" "${IC_IP:?}" "${YONETIM_AG:?}" "${ISTEMCI_ILK:?}" "${ISTEMCI_SON:?}"
mkdir -p $D/data $D/tls

rnd(){ openssl rand -hex "$1"; }

if [ ! -f $D/.env ]; then
  DBP=$(rnd 24); ADMP=$(rnd 12); TURNS=$(rnd 32); RECS=$(rnd 32)
  cat > $D/.env <<EOF
SERVER_HOST=0.0.0.0
SERVER_PORT=8000
TRUSTED_PROXIES=172.17.0.1
RUN_AUTO_MIGRATE=true
PPROF_ADDR=
LOG_DIR=/data/logs
LOG_MAX_SIZE_MB=50
LOG_MAX_BACKUPS=5
DB_HOST=localhost
DB_PORT=5432
DB_USER=quickdesk
DB_PASSWORD=$DBP
DB_NAME=quickdesk_signaling
REDIS_HOST=localhost
REDIS_PORT=6379
REDIS_PASSWORD=
TURN_URLS=turn:$DIS_IP:3478?transport=udp,turn:$DIS_IP:3478?transport=tcp
TURN_AUTH_SECRET=$TURNS
TURN_CREDENTIAL_TTL=86400
STUN_URLS=stun:$DIS_IP:3478
ADMIN_USER=admin
ADMIN_PASSWORD=$ADMP
API_KEY=
ALLOWED_ORIGINS=
RECORDING_URL_SECRET=$RECS
WEBHOOK_PRIVATE_CIDRS=
ALIYUN_SMS_ACCESS_KEY_ID=
ALIYUN_SMS_ACCESS_KEY_SECRET=
ALIYUN_SMS_SIGN_NAME=
ALIYUN_SMS_TEMPLATE_CODE=
EOF
  printf 'Yonetim paneli: https://%s/admin  (veya https://%s/admin)\nkullanici: admin\nsifre: %s\n' "$ALAN" "$DIS_IP" "$ADMP" > /root/quickdesk-giris.txt
fi
chmod 600 $D/.env /root/quickdesk-giris.txt

# Gecici, kendinden imzali sertifika (Cloudflare DNS dogrulamasiyla gercek sertifika gelene kadar)
if [ ! -f $D/tls/fullchain.pem ]; then
  openssl req -x509 -newkey rsa:3072 -sha256 -days 365 -nodes \
    -keyout $D/tls/privkey.pem -out $D/tls/fullchain.pem \
    -subj "/CN=$ALAN" \
    -addext "subjectAltName=DNS:$ALAN,IP:$DIS_IP" 2>/dev/null
fi
chmod 644 $D/tls/fullchain.pem; chmod 640 $D/tls/privkey.pem; chgrp turnserver $D/tls/privkey.pem
chmod 755 $D $D/tls

# nginx
cat > /etc/nginx/sites-available/quickdesk <<EOF
map \$http_upgrade \$connection_upgrade { default upgrade; '' close; }
upstream quickdesk_signaling { server 127.0.0.1:8000; keepalive 32; }
server {
    listen 443 ssl default_server;
    server_name $ALAN $DIS_IP;
    ssl_certificate     $D/tls/fullchain.pem;
    ssl_certificate_key $D/tls/privkey.pem;
    ssl_protocols TLSv1.2 TLSv1.3;
    server_tokens off;
    client_max_body_size 100M;
    access_log /var/log/nginx/quickdesk.access.log;

    location /v1/realtime/ {
        proxy_pass http://quickdesk_signaling;
        proxy_http_version 1.1;
        proxy_set_header Upgrade \$http_upgrade;
        proxy_set_header Connection \$connection_upgrade;
        proxy_set_header Host \$host;
        proxy_set_header X-Real-IP \$remote_addr;
        proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto \$scheme;
        proxy_read_timeout 300s;
        proxy_send_timeout 300s;
        proxy_buffering off;
    }
    # Yonetim paneli ve yonetim API'si yalnizca YONETIM_AG agindan
    location ~ ^/(v1/)?admin(/|\$) {
        allow $YONETIM_AG;
        deny all;
        proxy_pass http://quickdesk_signaling;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header Host \$host;
        proxy_set_header X-Real-IP \$remote_addr;
        proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto \$scheme;
        proxy_read_timeout 30s;
    }
    location / {
        proxy_pass http://quickdesk_signaling;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header Host \$host;
        proxy_set_header X-Real-IP \$remote_addr;
        proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto \$scheme;
        proxy_read_timeout 30s;
    }
}
EOF
rm -f /etc/nginx/sites-enabled/default
ln -sf /etc/nginx/sites-available/quickdesk /etc/nginx/sites-enabled/quickdesk
# 80 portu disari acik degil; nginx yalnizca 443'te dinlesin
nginx -t

# coturn
TURNS=$(grep '^TURN_AUTH_SECRET=' $D/.env | cut -d= -f2)
cat > /etc/turnserver.conf <<EOF
listening-port=3478
tls-listening-port=5349
listening-ip=$IC_IP
relay-ip=$IC_IP
external-ip=$DIS_IP/$IC_IP
min-port=49152
max-port=49999
realm=$ALAN
server-name=$ALAN
use-auth-secret
static-auth-secret=$TURNS
fingerprint
cert=$D/tls/fullchain.pem
pkey=$D/tls/privkey.pem
no-tlsv1
no-tlsv1_1
no-cli
no-multicast-peers
no-software-attribute
total-quota=300
user-quota=20
# Aktarim yalnizca istemci agina: ozel araliklari kapat, istemcileri ac
denied-peer-ip=0.0.0.0-0.255.255.255
denied-peer-ip=10.0.0.0-10.255.255.255
denied-peer-ip=100.64.0.0-100.127.255.255
denied-peer-ip=127.0.0.0-127.255.255.255
denied-peer-ip=169.254.0.0-169.254.255.255
denied-peer-ip=172.16.0.0-172.31.255.255
denied-peer-ip=192.168.0.0-192.168.255.255
allowed-peer-ip=$ISTEMCI_ILK-$ISTEMCI_SON
log-file=/var/log/turnserver/turnserver.log
simple-log
EOF
chmod 640 /etc/turnserver.conf; chgrp turnserver /etc/turnserver.conf
mkdir -p /var/log/turnserver; chown turnserver:turnserver /var/log/turnserver
echo AYARLAR_TAMAM
