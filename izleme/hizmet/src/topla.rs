//! Ana döngü: 10 saniyede bir hafif yoklama, dakikada bir ölçüm, 5 dakikada bir gönderim.
use crate::{ag, envanter, gonder, imza, sistem, surec, tip::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows_sys::Win32::System::Threading::*;

const ILK: usize = 10;
const GONDER_DK: u32 = 5;
const HEDEF_SINIRI: usize = 300;
const YAYILMA_PORT: [u16; 5] = [445, 139, 135, 3389, 5985];

#[derive(Serialize, Deserialize, Default)]
struct Bellek {
    /// yol|boyut|değişme → özet. Aynı dosya bir kez özetlenir.
    gorulen: HashMap<String, String>,
    baslangic: envanter::Liste,
    hizmet: envanter::Liste,
    gorev: envanter::Liste,
    eklenti: BTreeMap<String, Eklenti>,
    defender: String,
    son_tespit: i64,
    kuruldu: bool,
}

struct Is {
    yol: String,
    ust: String,
}

pub struct Secenek {
    pub klasor: PathBuf,
    pub ayar: gonder::Ayar,
    /// Denemede süreleri kısaltır; hizmette 1
    pub hiz: u32,
}

/// \Device\HarddiskVolume3\... → C:\...
fn dos_yolu(nt: &str, m: &[(String, String)]) -> String {
    m.iter().find_map(|(d, h)| nt.strip_prefix(d.as_str()).filter(|k| k.starts_with('\\')).map(|k| format!("{h}{k}"))).unwrap_or_else(|| nt.into())
}

fn suruculer() -> Vec<(String, String)> {
    ('A'..='Z').filter_map(|c| {
        let mut b = [0u16; 512];
        let h = format!("{c}:");
        (unsafe { QueryDosDeviceW(genis(&h).as_ptr(), b.as_mut_ptr(), 512) } > 0).then(|| (dar(b.as_ptr()), h))
    }).collect()
}

fn supheli(ust: &str, ad: &str) -> bool {
    const BELGE: [&str; 8] = ["winword.exe", "excel.exe", "powerpnt.exe", "outlook.exe", "msaccess.exe", "acrord32.exe", "acrobat.exe", "mspub.exe"];
    const ARAC: [&str; 9] = ["powershell.exe", "pwsh.exe", "cmd.exe", "wscript.exe", "cscript.exe", "mshta.exe", "rundll32.exe", "regsvr32.exe", "bitsadmin.exe"];
    BELGE.contains(&ust.to_ascii_lowercase().as_str()) && ARAC.contains(&ad.to_ascii_lowercase().as_str())
}

fn dosya_kaydi(yol: &str) -> Option<String> {
    let m = std::fs::metadata(yol).ok()?;
    let d = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{}|{}|{d}", yol.to_ascii_lowercase(), m.len()))
}

/// Dosya özeti ve imza işi ayrı, arka plan öncelikli iş parçacığında: diski ve işlemciyi yalnızca boşken kullanır
fn incele(isler: Receiver<Is>, bellek: Arc<Mutex<Bellek>>, olaylar: Sender<Olay>) {
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    while let Ok(i) = isler.recv() {
        let Some(k) = dosya_kaydi(&i.yol) else { continue };
        if bellek.lock().unwrap().gorulen.contains_key(&k) {
            continue;
        }
        let Some(o) = imza::ozet(&i.yol) else { continue };
        let (gecerli, ad) = imza::imza(&i.yol);
        bellek.lock().unwrap().gorulen.insert(k, o.clone());
        // Mağaza uygulamalarında imza tek tek dosyalarda değil, pakettedir
        let paket = !gecerli && i.yol.to_ascii_lowercase().contains(r"\program files\windowsapps\");
        let _ = olaylar.send(Olay {
            zaman: simdi(), tur: "yeni_program".into(), program: dosya_adi(&i.yol), yol: yol_kisalt(&i.yol), ozet: o,
            imzalayan: ad, imza_gecerli: gecerli as u8, ust_program: i.ust,
            ayrinti: if paket { r#"{"magaza_paketi":true}"#.into() } else { String::new() },
        });
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn degisim(eski: &envanter::Liste, yeni: &envanter::Liste, tur: &str, ilk: bool, cikis: &mut Vec<Olay>) {
    let mut ekle = |ad: &str, yol: &str, son: &str| {
        cikis.push(Olay {
            zaman: simdi(), tur: format!("{tur}_{son}"), program: dosya_adi(yol), yol: yol_kisalt(yol),
            ayrinti: serde_json::json!({"ad": ad, "ilk_kayit": ilk}).to_string(), ..Default::default()
        })
    };
    for (a, y) in yeni {
        if eski.get(a) != Some(y) {
            ekle(a, y, "eklendi");
        }
    }
    for (a, y) in eski {
        if !yeni.contains_key(a) {
            ekle(a, y, "kalkti");
        }
    }
}

fn envanter_al(b: &Mutex<Bellek>, isler: &Sender<Is>) -> (Vec<Olay>, Vec<Eklenti>) {
    let (ba, hi, go, ek, de) = (envanter::adlari_temizle(envanter::baslangic()), envanter::adlari_temizle(envanter::hizmetler()), envanter::adlari_temizle(envanter::gorevler()), envanter::eklentiler(), envanter::defender());
    let mut b = b.lock().unwrap();
    let ilk = !b.kuruldu;
    let mut o = vec![];
    degisim(&b.baslangic, &ba, "baslangic", ilk, &mut o);
    degisim(&b.hizmet, &hi, "hizmet", ilk, &mut o);
    degisim(&b.gorev, &go, "gorev", ilk, &mut o);
    for (_, y) in ba.iter().chain(&go).chain(&hi) {
        let _ = isler.send(Is { yol: y.clone(), ust: String::new() });
    }
    let mut e = vec![];
    let z = simdi();
    let mut eklenti_olay = |x: &Eklenti, son: &str| {
        o.push(Olay {
            zaman: z, tur: format!("eklenti_{son}"), program: x.tarayici.clone(),
            ayrinti: serde_json::json!({"id": x.eklenti_id, "ad": x.ad, "ilk_kayit": ilk}).to_string(), ..Default::default()
        })
    };
    for (k, x) in &ek {
        let eski = b.eklenti.get(k);
        if eski != Some(x) {
            e.push(Eklenti { guncelleme: z, ..x.clone() });
            if eski.is_none() {
                eklenti_olay(x, "eklendi");
            }
        }
    }
    for (k, x) in &b.eklenti {
        if !ek.contains_key(k) {
            e.push(Eklenti { guncelleme: z, kaldirildi: 1, ..x.clone() });
            eklenti_olay(x, "kalkti");
        }
    }
    if b.defender != de {
        o.push(Olay { zaman: z, tur: "defender_durum".into(), program: "Defender".into(), ayrinti: de.clone(), ..Default::default() });
    }
    (b.baslangic, b.hizmet, b.gorev, b.eklenti, b.defender, b.kuruldu) = (ba, hi, go, ek, de, true);
    // Silinmiş programların kaydı birikmesin
    if b.gorulen.len() > 20_000 {
        b.gorulen.retain(|k, _| std::path::Path::new(k.split('|').next().unwrap_or("")).exists());
    }
    (o, e)
}

/// Kısa sürede çok sayıda iç adresi yoklayan programı bulur
#[derive(Default)]
struct Yayilma {
    gorulen: HashMap<u32, HashMap<(IpAddr, u16), Instant>>,
    bildirilen: HashMap<u32, Instant>,
}

impl Yayilma {
    fn bak(&mut self, d: &[(u32, IpAddr, u16)]) -> Vec<(u32, usize, usize)> {
        let t = Instant::now();
        for (p, ip, port) in d.iter().filter(|x| ag::kurum_ici(&x.1)) {
            self.gorulen.entry(*p).or_default().insert((*ip, *port), t);
        }
        let mut s = vec![];
        self.gorulen.retain(|p, m| {
            m.retain(|_, z| t.duration_since(*z) < Duration::from_secs(300));
            let ips: HashSet<_> = m.keys().map(|k| k.0).collect();
            let riskli: HashSet<_> = m.keys().filter(|k| YAYILMA_PORT.contains(&k.1)).map(|k| k.0).collect();
            let yeni = self.bildirilen.get(p).map_or(true, |z| t.duration_since(*z) > Duration::from_secs(3600));
            if (riskli.len() >= 20 || ips.len() >= 100) && yeni {
                self.bildirilen.insert(*p, t);
                s.push((*p, ips.len(), riskli.len()));
            }
            !m.is_empty()
        });
        s
    }
}

pub fn calis(s: Secenek, dur: Receiver<()>) -> Result<(), String> {
    unsafe {
        SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
    let mut g = gonder::Gonderici::yeni(&s.klasor, s.ayar.clone())?;
    let (ev, port, _) = gonder::adres_ayir(&s.ayar.sunucu).unwrap();
    let durum_yolu = s.klasor.join("durum.json");
    let bellek: Bellek = std::fs::read(&durum_yolu).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let bellek = Arc::new(Mutex::new(bellek));
    let (is_gonder, is_al) = channel();
    let (olay_gonder, olay_al) = channel();
    {
        let (b, o) = (bellek.clone(), olay_gonder.clone());
        std::thread::spawn(move || incele(is_al, b, o));
    }
    let (yeni_gonder, yeni_al) = channel();
    let etw = match ag::baslat(yeni_gonder) {
        Ok(()) => true,
        Err(k) => {
            crate::gunluk(&format!("program başına ağ ölçülemiyor (Windows hatası {k})"));
            false
        }
    };
    let mut sis = sistem::Sistem::yeni();
    let mut tampon = vec![];
    let mut onceki: HashMap<(u32, i64), surec::Surec> = surec::liste(&mut tampon).into_iter().map(|x| ((x.pid, x.olusma), x)).collect();
    let mut adlar: HashMap<u32, String> = onceki.values().map(|x| (x.pid, x.ad.clone())).collect();
    let mut hizmet_adi = surec::hizmetler();
    let mut surucu = suruculer();
    let mut sorulan: HashSet<(u32, i64)> = HashSet::new();
    let mut p = Paket { no: gonder::rastgele(), ..Default::default() };
    let (mut hedefler, mut yayilma): (HashMap<(String, IpAddr, u16), Hedef>, _) = (HashMap::new(), Yayilma::default());
    let cekirdek = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let (mut dk, mut zor, mut son_tam) = (0u32, 0u32, 0u32);
    let adim = Duration::from_secs(10) / s.hiz;
    // Bütün bilgisayarlar aynı anda göndermesin
    let kayma = u32::from_str_radix(&gonder::rastgele()[..4], 16).unwrap() % GONDER_DK;
    // Açılışta bilgisayar zaten yoğundur: envanter ilk dakikaları beklesin
    let ilk_envanter = if s.hiz > 1 { 1 } else { 5 };
    let (mut sayac, mut bekleme, mut sonraki_deneme) = (0u32, 1u32, 0u32);
    let olusum = |x: &surec::Surec, h: &HashMap<u32, String>| match h.get(&x.pid) {
        Some(a) if x.ad.eq_ignore_ascii_case("svchost.exe") => format!("svchost.exe ({a})"),
        _ => x.ad.clone(),
    };
    loop {
        let bitti = !matches!(dur.recv_timeout(adim), Err(RecvTimeoutError::Timeout));
        sayac += 1;

        // --- 10 saniyede bir ---
        while let Ok(b) = yeni_al.try_recv() {
            let b: ag::Baslayan = b;
            let yol = dos_yolu(&b.nt_yol, &surucu);
            let (ad, ust) = (dosya_adi(&yol), adlar.get(&b.ust).cloned().unwrap_or_default());
            if supheli(&ust, &ad) {
                p.olay.push(Olay { zaman: simdi(), tur: "supheli_baslatma".into(), program: ad.clone(), yol: yol_kisalt(&yol), ust_program: ust.clone(), ..Default::default() });
            }
            adlar.insert(b.pid, ad);
            let _ = is_gonder.send(Is { yol, ust });
        }
        let den = ag::denemeler();
        for (pid, ip, port) in &den {
            let ad = adlar.get(pid).cloned().unwrap_or_else(|| "?".into());
            hedefler.entry((ad.clone(), *ip, *port)).or_insert_with(|| Hedef { program: ad, hedef: ip.to_string(), port: *port, ..Default::default() }).deneme += 1;
        }
        for (pid, hepsi, riskli) in yayilma.bak(&den) {
            let yol = surec::yol(pid).unwrap_or_default();
            p.olay.push(Olay {
                zaman: simdi(), tur: "yayilma".into(), program: adlar.get(&pid).cloned().unwrap_or_else(|| dosya_adi(&yol)), yol: yol_kisalt(&yol),
                ayrinti: serde_json::json!({"ic_adres": hepsi, "riskli_port_adres": riskli, "sure_sn": 300}).to_string(), ..Default::default()
            });
        }
        if sayac % 6 != 0 && !bitti {
            continue;
        }

        // --- Dakikada bir ---
        dk += 1;
        let zaman = simdi();
        let (mut d, sure) = sis.olc(zaman);
        if dk % 5 == 1 {
            (d.gecit_ms, d.dns_ms, d.sunucu_ms) = sistem::gecikme(&ev, port);
        }
        if dk % 10 == 0 {
            hizmet_adi = surec::hizmetler();
            surucu = suruculer();
        }
        let simdiki = surec::liste(&mut tampon);
        if simdiki.iter().any(|x| x.ad.eq_ignore_ascii_case("svchost.exe") && !hizmet_adi.contains_key(&x.pid)) && dk % 3 == 0 {
            hizmet_adi = surec::hizmetler();
        }
        let trafik = ag::al();
        let mut ag_top: HashMap<u32, [u64; 4]> = HashMap::new();
        let mut yeni_ad: HashMap<u32, String> = simdiki.iter().map(|x| (x.pid, x.ad.clone())).collect();
        // Dakika dolmadan kapanan programların trafiği de görünsün
        let mut kapali_top: HashMap<(u32, String), [u64; 4]> = HashMap::new();
        let acik = trafik.acik.into_iter().map(|((p, ip, port), b)| match yeni_ad.get(&p) {
            Some(a) => (p, a.clone(), true, ip, port, b),
            None => (p, adlar.get(&p).cloned().unwrap_or_else(|| "?".into()), false, ip, port, b),
        }).collect::<Vec<_>>();
        for (pid, ad, canli, ip, port, b) in acik.into_iter().chain(trafik.kapanan.into_iter().map(|k| (k.pid, k.ad, false, k.ip, k.port, k.bayt))) {
            let ic = ag::kurum_ici(&ip);
            let t = if canli { ag_top.entry(pid).or_default() } else { kapali_top.entry((pid, ad.clone())).or_default() };
            t[if ic { 0 } else { 2 }] += b.giden;
            t[if ic { 1 } else { 3 }] += b.gelen;
            let e = hedefler.entry((ad.clone(), ip, port)).or_insert_with(|| Hedef { program: ad, hedef: ip.to_string(), port, ..Default::default() });
            e.gonderilen += b.giden;
            e.alinan += b.gelen;
        }
        let mut satir: Vec<Program> = simdiki.iter().map(|x| {
            // Yeni açılan süreçte ilk değer, açılıştan beri olan toplamdır
            let bos = surec::Surec::default();
            let o = onceki.get(&(x.pid, x.olusma)).unwrap_or(&bos);
            let a = ag_top.get(&x.pid).copied().unwrap_or_default();
            Program {
                zaman, program: olusum(x, &hizmet_adi), pid: x.pid, baslama: unix(x.olusma),
                cpu_yuzde: ((x.islemci - o.islemci).max(0) as f64 / 1e7 / sure / cekirdek * 100.0).min(100.0) as f32,
                ram: x.ram, disk_okuma: x.okuma.saturating_sub(o.okuma), disk_yazma: x.yazma.saturating_sub(o.yazma),
                ic_gonderilen: a[0], ic_alinan: a[1], net_gonderilen: a[2], net_alinan: a[3],
            }
        }).collect();
        ag::adlari_buda(&simdiki.iter().map(|x| x.pid).collect());
        satir.extend(kapali_top.into_iter().map(|((pid, program), a)| Program {
            zaman, program, pid,
            ic_gonderilen: a[0], ic_alinan: a[1], net_gonderilen: a[2], net_alinan: a[3], ..Default::default()
        }));
        zor = if d.cpu_yuzde >= 90.0 || d.ram_kullanilan as f64 >= d.ram_toplam as f64 * 0.95 { zor + 1 } else { 0 };
        if zor >= 2 && (son_tam == 0 || dk - son_tam >= 10) {
            son_tam = dk; // zorlanma: o anın tam listesi
        } else {
            let mut sec = HashSet::new();
            let olcut: [fn(&Program) -> f64; 4] = [|x| x.cpu_yuzde as f64, |x| x.ram as f64, |x| (x.disk_okuma + x.disk_yazma) as f64,
                |x| (x.ic_gonderilen + x.ic_alinan + x.net_gonderilen + x.net_alinan) as f64];
            for f in olcut {
                satir.sort_by(|a, b| f(b).total_cmp(&f(a)));
                sec.extend(satir.iter().take(ILK).filter(|x| f(x) > 0.0).map(|x| (x.pid, x.baslama)));
            }
            satir.retain(|x| sec.contains(&(x.pid, x.baslama)));
        }
        p.program.append(&mut satir);
        p.dakika.push(d);
        // Olay sistemi yoksa veya süreç hizmetten önce açıldıysa buradan yakalanır
        for x in &simdiki {
            if sorulan.insert((x.pid, x.olusma)) {
                if let Some(yol) = surec::yol(x.pid) {
                    let ust = yeni_ad.get(&x.ust).cloned().unwrap_or_default();
                    if !etw && dk > 1 && supheli(&ust, &x.ad) {
                        p.olay.push(Olay { zaman, tur: "supheli_baslatma".into(), program: x.ad.clone(), yol: yol_kisalt(&yol), ust_program: ust.clone(), ..Default::default() });
                    }
                    let _ = is_gonder.send(Is { yol, ust: if dk > 1 { ust } else { String::new() } });
                }
            }
        }
        onceki = simdiki.into_iter().map(|x| ((x.pid, x.olusma), x)).collect();
        sorulan.retain(|k| onceki.contains_key(k));
        std::mem::swap(&mut adlar, &mut yeni_ad);

        // Envanter: açılıştan sonra bir kez, sonra 6 saatte bir
        if dk == ilk_envanter || dk % 360 == 0 {
            let (mut o, mut e) = envanter_al(&bellek, &is_gonder);
            p.olay.append(&mut o);
            p.eklenti.append(&mut e);
        }
        if dk % 15 == ilk_envanter % 15 {
            let son = { bellek.lock().unwrap().son_tespit };
            let bas = if son == 0 { zaman - 7 * 86400 } else { son };
            p.olay.append(&mut envanter::tespitler(bas));
            bellek.lock().unwrap().son_tespit = zaman;
        }
        p.olay.extend(olay_al.try_iter());
        let acil = p.olay.iter().any(|o| matches!(o.tur.as_str(), "yayilma" | "defender_tespit" | "supheli_baslatma"));
        if dk % GONDER_DK == kayma || bitti || acil {
            let mut h: Vec<Hedef> = std::mem::take(&mut hedefler).into_values().collect();
            h.sort_by_key(|x| std::cmp::Reverse(x.gonderilen + x.alinan + x.deneme as u64 * 1_000_000));
            h.truncate(HEDEF_SINIRI);
            h.iter_mut().for_each(|x| x.zaman = zaman);
            p.hedef = h;
            p.host_name = std::env::var("COMPUTERNAME").unwrap_or_default();
            p.isletim = sistem::isletim();
            p.surum = env!("CARGO_PKG_VERSION").into();
            let gidecek = std::mem::replace(&mut p, Paket { no: gonder::rastgele(), ..Default::default() });
            // Önce diske: veri kaybolmadan durum kaydedilmez
            match g.kuyruga(&gidecek) {
                Ok(()) => {
                    let j = serde_json::to_vec(&*bellek.lock().unwrap()).unwrap_or_default();
                    if let Err(e) = gonder::guvenli_yaz(&durum_yolu, &j) {
                        crate::gunluk(&format!("durum yazılamadı: {e}"));
                    }
                }
                Err(e) => crate::gunluk(&format!("kuyruğa yazılamadı: {e}")),
            }
            if dk >= sonraki_deneme || bitti {
                match g.bosalt() {
                    Ok(_) => bekleme = 1,
                    Err(e) => {
                        crate::gunluk(&format!("gönderilemedi, sonra denenecek: {e}"));
                        bekleme = (bekleme * 2).min(60);
                        sonraki_deneme = dk + bekleme;
                    }
                }
            }
        }
        if bitti {
            ag::durdur();
            return Ok(());
        }
    }
}

#[cfg(test)]
mod sinama {
    use super::*;
    #[test]
    fn yayilma_bulunur() {
        let mut y = Yayilma::default();
        let ip = |i: u8| IpAddr::from([10, 0, 0, i]);
        let az: Vec<_> = (0..19).map(|i| (5, ip(i), 445)).collect();
        assert!(y.bak(&az).is_empty());
        assert_eq!(y.bak(&[(5, ip(200), 445)]).len(), 1);
        assert!(y.bak(&az).is_empty(), "aynı program saatte bir bildirilir");
        let web: Vec<_> = (0..50).map(|i| (6, ip(i), 443)).collect();
        assert!(y.bak(&web).is_empty(), "olağan bağlantı uyarı üretmez");
        let dis: Vec<_> = (0..200).map(|i| (7, IpAddr::from([8, 8, 8, i]), 445)).collect();
        assert!(y.bak(&dis).is_empty());
    }
    #[test]
    fn supheli_baslatma() {
        assert!(supheli("WINWORD.EXE", "powershell.exe"));
        assert!(!supheli("explorer.exe", "powershell.exe"));
        assert!(!supheli("WINWORD.EXE", "splwow64.exe"));
    }
    #[test]
    fn degisimler() {
        let a: envanter::Liste = [("x".to_string(), "1.exe".to_string()), ("y".into(), "2.exe".into())].into();
        let b: envanter::Liste = [("x".to_string(), "9.exe".to_string()), ("z".into(), "3.exe".into())].into();
        let mut o = vec![];
        degisim(&a, &b, "hizmet", false, &mut o);
        let t: Vec<_> = o.iter().map(|x| (x.tur.as_str(), x.program.as_str())).collect();
        assert_eq!(t, [("hizmet_eklendi", "9.exe"), ("hizmet_eklendi", "3.exe"), ("hizmet_kalkti", "2.exe")]);
    }
}
