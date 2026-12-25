//! Başlangıç kayıtları, hizmetler, zamanlanmış görevler, tarayıcı eklentileri ve Defender.
//! Yalnızca değişenler gönderilir. Komut satırı gönderilmez: içinde şifre bulunabilir.
use crate::tip::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::EventLog::*;
use winreg::enums::*;
use winreg::RegKey;

/// ad → çalışan dosyanın yolu
pub type Liste = BTreeMap<String, String>;

fn ortam(s: &str) -> String {
    let mut s = s.to_string();
    for (k, ad) in [("%systemroot%", "SystemRoot"), ("%windir%", "SystemRoot"), ("%programfiles%", "ProgramFiles"),
        ("%programfiles(x86)%", "ProgramFiles(x86)"), ("%programdata%", "ProgramData"), ("%systemdrive%", "SystemDrive")]
    {
        while let Some(i) = s.to_ascii_lowercase().find(k) {
            s.replace_range(i..i + k.len(), &std::env::var(ad).unwrap_or_default());
        }
    }
    s
}

/// Komuttan yalnızca çalıştırılan dosyayı ayırır, parametreleri atar
pub fn dosya(komut: &str) -> String {
    let k = ortam(komut.trim().trim_start_matches(r"\??\"));
    let k = if k.to_ascii_lowercase().starts_with(r"\systemroot\") { ortam(&format!("%SystemRoot%{}", &k[11..])) } else { k };
    if let Some(s) = k.strip_prefix('"') {
        return s.split('"').next().unwrap_or("").to_string();
    }
    let kucuk = k.to_ascii_lowercase();
    for u in [".exe", ".com", ".bat", ".cmd", ".vbs", ".js", ".ps1", ".scr", ".dll", ".lnk"] {
        if let Some(i) = kucuk.find(u) {
            let son = i + u.len();
            if kucuk[son..].chars().next().map_or(true, |c| c.is_whitespace() || c == ',') {
                return k[..son].to_string();
            }
        }
    }
    k.split_whitespace().next().unwrap_or("").to_string()
}

/// .lnk dosyasındaki hedef yol (parametreler okunmaz)
fn kisayol(b: &[u8]) -> Option<String> {
    let d = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    if d(0)? != 0x4C {
        return None;
    }
    let bayrak = d(20)?;
    let mut i = 76;
    if bayrak & 1 != 0 {
        i += 2 + u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize;
    }
    // Yerel hedef yoksa (ağ yolu, mağaza uygulaması) kısayolun kendisi yazılır
    if bayrak & 2 == 0 || d(i + 8)? & 1 == 0 {
        return None;
    }
    if d(i + 4)? >= 0x24 {
        let w: Vec<u16> = b.get(i + d(i + 28)?..)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        return Some(String::from_utf16_lossy(&w));
    }
    let a: Vec<u8> = b.get(i + d(i + 16)?..)?.iter().copied().take_while(|c| *c != 0).collect();
    // Eski biçim Windows kod sayfasındadır; Türkçe harf varsa yanlış yol yazmaktansa kısayolu yaz
    a.is_ascii().then(|| String::from_utf8_lossy(&a).into_owned())
}

fn kullanici_klasorleri() -> Vec<PathBuf> {
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList") else { return vec![] };
    k.enum_keys().flatten().filter(|s| s.starts_with("S-1-5-21-") || s.starts_with("S-1-12-"))
        .filter_map(|s| k.open_subkey(s).ok()?.get_value::<String, _>("ProfileImagePath").ok())
        .map(|p| PathBuf::from(ortam(&p))).collect()
}

/// Görev ve kısayol adlarında Windows kullanıcı adı geçebilir ("Autorun for ALI")
pub fn adlari_temizle(l: Liste) -> Liste {
    let adlar: Vec<String> = kullanici_klasorleri().iter().filter_map(|k| Some(k.file_name()?.to_string_lossy().into_owned())).collect();
    l.into_iter().map(|(a, y)| (ad_temizle(&a, &adlar), y)).collect()
}

fn ad_temizle(ad: &str, adlar: &[String]) -> String {
    let mut s = ad.to_string();
    for k in adlar.iter().filter(|k| k.chars().count() >= 3) {
        let parca = k.to_lowercase();
        while let Some(i) = s.to_lowercase().find(&parca) {
            // Küçük harfe çevirmek bayt sayısını değiştirirse (İ gibi) adın tamamı gizlenir
            if s.to_lowercase().len() != s.len() || !s.is_char_boundary(i) || !s.is_char_boundary(i + parca.len()) {
                return "***".into();
            }
            s.replace_range(i..i + parca.len(), "***");
        }
    }
    s
}

pub fn baslangic() -> Liste {
    let mut l = Liste::new();
    let mut run = |kok: &RegKey, on: &str, etiket: &str| {
        for alt in [r"Microsoft\Windows\CurrentVersion\Run", r"Microsoft\Windows\CurrentVersion\RunOnce", r"WOW6432Node\Microsoft\Windows\CurrentVersion\Run"] {
            if let Ok(k) = kok.open_subkey(format!("{on}SOFTWARE\\{alt}")) {
                for (ad, v) in k.enum_values().flatten() {
                    if matches!(v.vtype, REG_SZ | REG_EXPAND_SZ) {
                        let w: Vec<u16> = v.bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
                        l.insert(format!("{etiket}: {ad}"), dosya(&String::from_utf16_lossy(&w)));
                    }
                }
            }
        }
    };
    run(&RegKey::predef(HKEY_LOCAL_MACHINE), "", "Bilgisayar");
    let hku = RegKey::predef(HKEY_USERS);
    for s in hku.enum_keys().flatten().filter(|s| (s.starts_with("S-1-5-21-") || s.starts_with("S-1-12-")) && !s.ends_with("_Classes")) {
        run(&hku, &format!("{s}\\"), "Kullanıcı");
    }
    let mut klasorler = vec![PathBuf::from(ortam(r"%ProgramData%\Microsoft\Windows\Start Menu\Programs\StartUp"))];
    klasorler.extend(kullanici_klasorleri().iter().map(|k| k.join(r"AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup")));
    for d in klasorler {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let ad = f.file_name().to_string_lossy().into_owned();
            if !ad.eq_ignore_ascii_case("desktop.ini") {
                let p = f.path();
                let hedef = if ad.to_ascii_lowercase().ends_with(".lnk") { std::fs::read(&p).ok().and_then(|b| kisayol(&b)) } else { None };
                l.insert(format!("Başlangıç klasörü: {ad}"), hedef.unwrap_or_else(|| p.to_string_lossy().into_owned()));
            }
        }
    }
    l
}

pub fn hizmetler() -> Liste {
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SYSTEM\CurrentControlSet\Services") else { return Liste::new() };
    k.enum_keys().flatten().filter_map(|ad| {
        let h = k.open_subkey_with_flags(&ad, KEY_READ).ok()?;
        let tur: u32 = h.get_value("Type").ok()?;
        // 0x30: normal hizmetler. 0x80: her oturumda adı değişen kopyalar
        if tur & 0x30 == 0 || tur & 0x80 != 0 {
            return None;
        }
        let mut yol = dosya(&h.get_value::<String, _>("ImagePath").ok()?);
        // svchost içinde çalışanlarda asıl kod DLL'dedir
        if yol.to_ascii_lowercase().ends_with("svchost.exe") {
            if let Ok(d) = h.open_subkey("Parameters").and_then(|p| p.get_value::<String, _>("ServiceDll")) {
                yol = ortam(&d);
            }
        }
        Some((ad, yol))
    }).collect()
}

fn xml_deger(x: &str, etiket: &str) -> Option<String> {
    let i = x.find(&format!("<{etiket}>"))? + etiket.len() + 2;
    let j = x[i..].find(&format!("</{etiket}>"))? + i;
    Some(x[i..j].replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
}

fn metin_oku(p: &Path, en_cok: u64) -> Option<String> {
    if std::fs::metadata(p).ok()?.len() > en_cok {
        return None;
    }
    let b = std::fs::read(p).ok()?;
    Some(if b.starts_with(&[0xFF, 0xFE]) {
        String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b)).into_owned()
    })
}

pub fn gorevler() -> Liste {
    let kok = PathBuf::from(ortam(r"%SystemRoot%\System32\Tasks"));
    let mut l = Liste::new();
    let mut sira = vec![kok.clone()];
    while let Some(d) = sira.pop() {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = f.path();
            if p.is_dir() {
                sira.push(p);
            } else if let Some(x) = metin_oku(&p, 1 << 20) {
                if let Some(k) = xml_deger(&x, "Command") {
                    // Bazı görev adları kullanıcının SID'sini içerir; o her bilgisayarda farklıdır
                    let ad = p.strip_prefix(&kok).unwrap_or(&p).to_string_lossy();
                    let ad = ad.split("S-1-5-21-").next().unwrap_or("").trim_end_matches(['-', '_', ' ', '{']).to_string();
                    l.insert(ad, dosya(&k));
                }
            }
        }
    }
    l
}

fn chrome_metni(kok: &Path, m: &Value, alan: &str) -> String {
    let s = m[alan].as_str().unwrap_or("").to_string();
    let Some(a) = s.strip_prefix("__MSG_").and_then(|x| x.strip_suffix("__")) else { return s };
    let dil = m["default_locale"].as_str().unwrap_or("en");
    for d in ["tr", dil, "en", "en_US"] {
        let Some(v) = metin_oku(&kok.join("_locales").join(d).join("messages.json"), 4 << 20).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
        if let Some((_, x)) = v.as_object().and_then(|o| o.iter().find(|(k, _)| k.eq_ignore_ascii_case(a))) {
            return x["message"].as_str().unwrap_or(&s).to_string();
        }
    }
    s
}

fn tum_siteler(izin: &[String]) -> u8 {
    izin.iter().any(|i| matches!(i.as_str(), "<all_urls>" | "*://*/*" | "http://*/*" | "https://*/*" | "file:///*")) as u8
}

fn dizi(v: &Value) -> impl Iterator<Item = String> + '_ {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string))
}

fn manifest(kok: &Path, tarayici: &str, id: &str) -> Option<Eklenti> {
    let m: Value = serde_json::from_str(&metin_oku(&kok.join("manifest.json"), 1 << 20)?).ok()?;
    if m.get("theme").is_some() {
        return None;
    }
    let mut izinler: Vec<String> = dizi(&m["permissions"]).chain(dizi(&m["host_permissions"])).collect();
    // Sayfalara eklenen kod da "bu siteleri okuyabilir" demektir
    for c in m["content_scripts"].as_array().into_iter().flatten() {
        izinler.extend(dizi(&c["matches"]));
    }
    izinler.sort();
    izinler.dedup();
    let tum = tum_siteler(&izinler);
    izinler.truncate(100);
    let kaynak = m["update_url"].as_str().unwrap_or("");
    Some(Eklenti {
        guncelleme: 0,
        tarayici: tarayici.into(),
        eklenti_id: id.into(),
        ad: chrome_metni(kok, &m, "name"),
        surum: m["version"].as_str().unwrap_or("").into(),
        tum_siteler: tum,
        magazadan: ["https://clients2.google.com/", "https://edge.microsoft.com/", "https://extension-updates.opera.com/"].iter().any(|k| kaynak.starts_with(k)) as u8,
        izinler,
        kaldirildi: 0,
    })
}

/// Yalnızca Extensions klasörü (Firefox'ta extensions.json) okunur. Geçmiş, çerez,
/// şifre ve hesap ayarı dosyaları açılmaz.
pub fn eklentiler() -> BTreeMap<String, Eklenti> {
    let mut l = BTreeMap::new();
    for ev in kullanici_klasorleri() {
        for (ad, yol) in [("Chrome", r"AppData\Local\Google\Chrome\User Data"), ("Edge", r"AppData\Local\Microsoft\Edge\User Data"),
            ("Brave", r"AppData\Local\BraveSoftware\Brave-Browser\User Data"), ("Vivaldi", r"AppData\Local\Vivaldi\User Data"),
            ("Opera", r"AppData\Roaming\Opera Software\Opera Stable"), ("Opera GX", r"AppData\Roaming\Opera Software\Opera GX Stable")]
        {
            let kok = ev.join(yol);
            let mut profiller = vec![kok.clone()];
            profiller.extend(std::fs::read_dir(&kok).into_iter().flatten().flatten().map(|f| f.path()));
            for p in profiller {
                for e in std::fs::read_dir(p.join("Extensions")).into_iter().flatten().flatten() {
                    let id = e.file_name().to_string_lossy().into_owned();
                    if id.len() != 32 {
                        continue;
                    }
                    let surumler = std::fs::read_dir(e.path()).into_iter().flatten().flatten();
                    if let Some(s) = surumler.filter(|s| s.path().join("manifest.json").exists())
                        .max_by_key(|s| s.metadata().and_then(|m| m.modified()).ok())
                    {
                        if let Some(x) = manifest(&s.path(), ad, &id) {
                            l.insert(format!("{ad}/{id}"), x);
                        }
                    }
                }
            }
        }
        for p in std::fs::read_dir(ev.join(r"AppData\Roaming\Mozilla\Firefox\Profiles")).into_iter().flatten().flatten() {
            let Some(v) = metin_oku(&p.path().join("extensions.json"), 32 << 20).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
            for a in v["addons"].as_array().into_iter().flatten() {
                // Firefox ile gelenler atlanır
                if a["type"] != "extension" || a["location"].as_str().map_or(false, |s| s.starts_with("app-") && s != "app-profile") {
                    continue;
                }
                let id = a["id"].as_str().unwrap_or("").to_string();
                let mut izinler: Vec<String> = dizi(&a["userPermissions"]["permissions"]).chain(dizi(&a["userPermissions"]["origins"])).collect();
                let tum = tum_siteler(&izinler);
                izinler.truncate(100);
                l.insert(format!("Firefox/{id}"), Eklenti {
                    guncelleme: 0,
                    tarayici: "Firefox".into(),
                    eklenti_id: id,
                    ad: a["defaultLocale"]["name"].as_str().unwrap_or("").into(),
                    surum: a["version"].as_str().unwrap_or("").into(),
                    izinler,
                    tum_siteler: tum,
                    magazadan: a["sourceURI"].as_str().map_or(false, |s| s.starts_with("https://addons.mozilla.org/")) as u8,
                    kaldirildi: 0,
                });
            }
        }
    }
    l
}

/// Defender'ın durumu; aynı kaldıkça yeniden gönderilmez
pub fn defender() -> String {
    let k = RegKey::predef(HKEY_LOCAL_MACHINE);
    let oku = |alt: &str, ad: &str| k.open_subkey(alt).and_then(|a| a.get_value::<u32, _>(ad)).unwrap_or(0);
    let kapali = oku(r"SOFTWARE\Microsoft\Windows Defender\Real-Time Protection", "DisableRealtimeMonitoring") == 1
        || oku(r"SOFTWARE\Policies\Microsoft\Windows Defender\Real-Time Protection", "DisableRealtimeMonitoring") == 1
        || oku(r"SOFTWARE\Policies\Microsoft\Windows Defender", "DisableAntiSpyware") == 1;
    let calisiyor = crate::surec::hizmetler().values().any(|h| h.contains("WinDefend"));
    let gun = k.open_subkey(r"SOFTWARE\Microsoft\Windows Defender\Signature Updates")
        .and_then(|a| a.get_raw_value("SignaturesLastUpdated")).ok()
        .and_then(|v| Some(i64::from_le_bytes(v.bytes.get(..8)?.try_into().ok()?)))
        .map(|f| (simdi() - unix(f)) / 86400);
    serde_json::json!({
        "calisiyor": calisiyor,
        "gercek_zamanli": !kapali,
        // Her gün değişmesin diye yalnızca sınıf
        "imzalar": match gun { None => "bilinmiyor", Some(g) if g <= 7 => "guncel", _ => "eski" },
    }).to_string()
}

/// Defender'ın yakaladıkları (olay 1116), `sonra` zamanından yeni olanlar
pub fn tespitler(sonra: i64) -> Vec<Olay> {
    let mut l = vec![];
    let dk = ((simdi() - sonra).max(0) + 60) * 1000;
    unsafe {
        let s = EvtQuery(0, genis("Microsoft-Windows-Windows Defender/Operational").as_ptr(),
            genis(&format!("*[System[(EventID=1116) and TimeCreated[timediff(@SystemTime) <= {dk}]]]")).as_ptr(), EvtQueryChannelPath);
        if s == 0 {
            return l;
        }
        let mut o = [0isize; 16];
        let mut n = 0u32;
        while EvtNext(s, 16, o.as_mut_ptr(), 2000, 0, &mut n) != 0 {
            for h in &o[..n as usize] {
                let mut b = vec![0u16; 32 * 1024];
                let (mut k, mut a) = (0u32, 0u32);
                if EvtRender(0, *h, EvtRenderEventXml, (b.len() * 2) as u32, b.as_mut_ptr() as *mut _, &mut k, &mut a) != 0 {
                    let x = dar(b.as_ptr());
                    let v = |ad: &str| x.split(&format!("<Data Name='{ad}'>")).nth(1).and_then(|y| y.split("</Data>").next()).unwrap_or("").to_string();
                    let yol = v("Path");
                    let no = xml_deger(&x, "EventRecordID").unwrap_or_default();
                    l.push(Olay {
                        zaman: simdi(),
                        tur: "defender_tespit".into(),
                        program: dosya_adi(&yol),
                        yol: yol_kisalt(&yol),
                        ayrinti: serde_json::json!({"tehdit": v("Threat Name"), "onem": v("Severity Name"), "kayit": no}).to_string(),
                        ..Default::default()
                    });
                }
                EvtClose(*h);
            }
        }
        EvtClose(s);
    }
    l
}

#[cfg(test)]
mod sinama {
    use super::*;
    #[test]
    fn parametre_atilir() {
        std::env::set_var("SystemRoot", r"C:\Windows");
        for (k, d) in [
            (r#""C:\Program Files\A\a.exe" --sifre=123"#, r"C:\Program Files\A\a.exe"),
            (r"C:\Program Files\A\a.exe /x", r"C:\Program Files\A\a.exe"),
            (r"%SystemRoot%\system32\svchost.exe -k netsvcs -p", r"C:\Windows\system32\svchost.exe"),
            (r"\SystemRoot\System32\a.exe", r"C:\Windows\System32\a.exe"),
            ("powershell -enc AAAA", "powershell"),
            ("", ""),
        ] {
            assert_eq!(dosya(k), d);
        }
    }
    #[test]
    fn kullanici_adi_gizlenir() {
        let k = vec!["Ali Veli".to_string(), "user".into()];
        assert_eq!(ad_temizle(r"PowerToys\Autorun for ALI VELI", &k), r"PowerToys\Autorun for ***");
        assert_eq!(ad_temizle("GoogleUpdate", &k), "GoogleUpdate");
        assert_eq!(ad_temizle("İş ali veli", &k), "***");
        assert_eq!(ad_temizle("x user y user", &k), "x *** y ***");
    }
    #[test]
    fn kisayol_hedefi() {
        let mut b = vec![0u8; 76];
        b[0] = 0x4C;
        b[20] = 2;
        let yol = b"C:\\a\\b.exe\0";
        for x in [28u32 + yol.len() as u32, 28, 1, 0, 28, 0, 0] {
            b.extend(x.to_le_bytes());
        }
        b.extend(yol);
        assert_eq!(kisayol(&b).as_deref(), Some(r"C:\a\b.exe"));
        for n in 0..b.len() - 1 {
            let _ = kisayol(&b[..n]); // bozuk dosya çökertmemeli
        }
    }
    #[test]
    fn gercek_bilgisayar() {
        assert!(hizmetler().len() > 50);
        assert!(!baslangic().values().chain(hizmetler().values()).any(|y| y.contains(" --") || y.contains(" /")));
    }
}
