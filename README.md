# Kurumlar için uzaktan destek

Kurumların kendi sunucusunda çalıştırabileceği, kendi adı, logosu ve renkleriyle dağıtabileceği uzaktan destek uygulaması.

**[QuickDesk](https://github.com/barry-ran/QuickDesk) v4.5.0.3 tabanlıdır.** Uzak masaüstü altyapısı QuickDesk'e aittir;
özgün belge: [README_QuickDesk.md](README_QuickDesk.md). Bu depo QuickDesk'in resmî sürümü değildir.

*English: a self-hosted remote support app based on QuickDesk, with Turkish UI, Keycloak sign-in, role-based admin console,
per-organisation branding and optional Windows health monitoring.*

## QuickDesk'e eklenenler

- **Kurum markası:** ad, logo, renkler ve sunucu adresi tek bir [`marka.yaml`](marka/ornek/marka.yaml) dosyasından gelir
- **Türkçe** uygulama, yönetim paneli ve kurulum programı
- **Keycloak (OpenID Connect) ile giriş**; yalnızca seçilen grup girebilir, herkese açık kayıt kapatılabilir
- Yönetim panelinde **üç rol:** süper yönetici, yönetici, teknisyen
- **Bilgisayar sağlığı** (isteğe bağlı): yavaşlık, disk, ağ ve şüpheli davranış takibi. Bkz. [izleme](izleme/BENIOKU.md)
- Yerel API ve MCP portları yalnızca bu bilgisayara açık ve anahtar ister

## Başlangıç

1. **Sunucu:** [sunucu/BENIOKU.md](sunucu/BENIOKU.md)
2. **Marka:** [marka/BENIOKU.md](marka/BENIOKU.md)
3. **Windows paketi:** Visual Studio 2022 (C++), Qt 6.8.3 (Multimedia, WebSockets), Rust, Inno Setup 6 ve Python 3.9+ gerekir.
   ```bat
   set "ENV_QT_PATH=C:\Qt\6.8.3"
   python marka\uygula.py ornek
   call scripts\lrelease.bat %ENV_QT_PATH%\msvc2022_64\bin
   call scripts\build_qd_win.bat Release
   call scripts\build_mcp_win.bat Release
   call scripts\build_skill_host_win.bat Release
   call scripts\publish_qd_win.bat Release
   call scripts\package_qd_win.bat Release
   ```
   Çıktı: `publish\OrnekDesk-win-x64-setup.exe`

Marka şu an Windows uygulamasını, yönetim panelini ve kurulum programını kapsar. macOS, Android ve tarayıcı istemcisi QuickDesk adıyla
derlenir. `.github/workflows-kapali` içindeki otomatik derlemeler bilerek kapalıdır..

## Güvenlik ve kullanım

- Bir bilgisayara bağlanmadan önce kullanıcısının ya da sorumlusunun iznini alın.
- Anahtar ve parolalar yalnızca `.env` ve `izleme/paket-ayar.json` içinde durur; ikisi de depoya girmez.
- İzleme hizmeti içeren kurulum paketi kayıt anahtarını taşır, herkese açık yerde paylaşılmamalıdır.
- Güvenlik açığı bildirmek için bu deponun **Security** sekmesini kullanın, herkese açık kayıt açmayın.

## Lisans

[MIT](LICENSE). QuickDesk © Barry ve katkıda bulunanlar. `quickdesk-remoting` bileşeni Chromium Remoting tabanlıdır (BSD 3-Clause).
Diğer bileşenler: [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES). Bu dosyalar dağıtımda korunmalıdır.
