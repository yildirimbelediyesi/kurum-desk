# Kendi markanızı uygulama

1. `marka/ornek` klasörünü kopyalayın, örneğin `marka/kurumum`. Git bu klasörü görmez, yanlışlıkla paylaşılmaz.
2. `marka.yaml` dosyasını ve logoları değiştirin:

   | Dosya | Ne için |
   |---|---|
   | `logo.svg` | Yönetim paneli ve tarayıcı sekmesi. Betik ve dış bağlantı içeremez |
   | `logo.png` | Uygulama içi, 512×512, saydam zemin |
   | `simge.ico` | `.exe`, görev çubuğu ve kurulum; 16-256 piksel boyutlarını içermeli |

3. Uygulayın, sonra her zamanki gibi derleyin:
   ```
   python marka/uygula.py kurumum
   ```
   Marka klasörü deponun dışında da durabilir: `python marka/uygula.py D:\ozel\kurumum`

Ayarlar **derlenirken** uygulamaya gömülür. Ad, renk ya da sunucu değişince yeni paket üretilir; yönetim paneli için sunucu imajı da
yeniden derlenir. Panelde görünen ad ilk kurulumda buradan gelir, sonra Ayarlar sayfasından değiştirilebilir.

## Renkler

Yalnızca `ana` ve `vurgu` yazmak yeter; diğer tonlar ve koyu tema hesaplanır. Yazıyı okunmaz yapan renkte uyarı çıkar.
Hesaplanan bir tonu beğenmezseniz yalnızca onu ezebilirsiniz:

```yaml
ince_ayar_acik:
  background: "#F2F5FA"
ince_ayar_koyu:
  primary: "#6A9BF2"
ince_ayar_panel:
  nav: "#17305F"
```

Kullanılabilecek adlar `uygula.py` içindeki `acik_palet`, `koyu_palet` ve `panel_paleti` işlevlerindedir.

## Dikkat

- `dosya_adi`, izleme hizmetinin adını ve veri klasörünü de belirler. Bilgisayarlara kurduktan sonra değiştirmeyin.
- `marka.yaml` içine anahtar ya da parola yazmayın.
- `uygula.py` kaynak ağacındaki dosyaları değiştirir. Açık depoya göndermeden önce `python marka/uygula.py ornek` ile geri alın;
  `--denetle` seçeneği yalnızca karşılaştırır.
- QuickDesk'in lisans bilgisi Hakkında sayfasında kalmalıdır.
