# Kendi sunucunuza kurulum

Örnek düzen: Ubuntu 24.04 üzerinde sinyal sunucusu (Docker), önünde nginx, yanında coturn.
İnternete açmak gerekmez; kurum içi ağda da çalışır.

| Bileşen | Nerede |
|---|---|
| Sinyal sunucusu, PostgreSQL, Redis | Docker konteyneri, yalnızca `127.0.0.1:8000` |
| Veri / ayarlar ve şifreler | `/srv/quickdesk/data` / `/srv/quickdesk/.env` (root, 600) |
| TLS | nginx 443, `/srv/quickdesk/tls` |
| TURN | coturn 3478 / 5349, aktarım 49152-49999/udp |

## Adımlar

1. `apt install docker.io nginx coturn openssl`
2. `ayar.env.ornek` dosyasını `/etc/quickdesk/ayar.env` olarak kopyalayıp kendi adreslerinizi yazın.
3. `bash qd_ayar.sh` çalıştırın: `.env`, geçici sertifika, nginx ve coturn ayarlarını yazar. Var olan `.env` dosyasına dokunmaz.
   Panelin ilk parolası `/root/quickdesk-giris.txt` dosyasındadır; ilk girişten sonra değiştirin.
4. Sunucuyu derleyip başlatın:
   ```
   docker build -t quickdesk-signaling ../SignalingServer
   docker run -d --name quickdesk-signaling --restart unless-stopped \
     --log-driver json-file --log-opt max-size=50m --log-opt max-file=3 \
     -p 127.0.0.1:8000:8000 --env-file /srv/quickdesk/.env -v /srv/quickdesk/data:/data quickdesk-signaling
   ```
   `/srv/quickdesk/data` izni 755 olmalı; yoksa PostgreSQL başlamaz.
5. Güvenlik duvarında yalnızca 443, 3478, 5349 ve 49152-49999/udp açın.

## Sertifika

`qd_ayar.sh` kendinden imzalı geçici bir sertifika üretir. Sunucuyu dışarı açmadan Let's Encrypt sertifikası almak için
Cloudflare DNS doğrulaması kullanılabilir: `apt install certbot python3-certbot-dns-cloudflare`,
`qd-sertifika` dosyasını `/usr/local/sbin/`, `qd-sertifika-kur` dosyasını `/etc/letsencrypt/renewal-hooks/deploy/quickdesk` olarak kopyalayın
ve `qd-sertifika` çalıştırın. Yalnızca ilgili bölge için "Edit zone DNS" yetkili bir API Token kullanın; Global API Key bütün hesaba yetkilidir.

## Keycloak ile giriş

`/srv/quickdesk/.env` içindeki `OIDC_*` ayarları: bkz. `SignalingServer/.env.example`.
Sunucu, Keycloak'ın adını iç adrese çözemiyorsa `docker run` komutuna `--add-host sso.example.com:<iç adres>` ekleyin;
eksikse giriş "hizmete ulaşılamıyor" hatası verir.

## SSL denetimi yapan güvenlik duvarı arkasında

npm ve Go indirmeleri sertifika hatası veriyorsa kurum kök sertifikasını derlemeye ekleyin, doğrulamayı kapatmayın:
```
cp <kök sertifika>.crt SignalingServer/kurum-ca.crt && cd SignalingServer
EK="COPY kurum-ca.crt /usr/local/share/ca-certificates/kurum-ca.crt\nRUN cat /usr/local/share/ca-certificates/kurum-ca.crt >> /etc/ssl/certs/ca-certificates.crt\nENV NODE_EXTRA_CA_CERTS=/usr/local/share/ca-certificates/kurum-ca.crt"
sed -E "/^FROM (node|golang):.*-alpine/a $EK" Dockerfile > Dockerfile.kurum
docker build -f Dockerfile.kurum -t quickdesk-signaling .
```
