//! Toplama servisine giden paket. Alanlar `toplayici/veri.go` ile aynıdır;
//! servis bilmediği alanı reddeder.
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn simdi() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Windows zamanı (1601'den beri 100 ns) → Unix saniyesi
pub fn unix(ft: i64) -> i64 {
    (ft / 10_000_000 - 11_644_473_600).max(0)
}

pub fn genis(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn dar(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    unsafe {
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

/// Kullanıcı klasörünün adı kişiyi gösterir; hiçbir kayda girmez.
pub fn yol_kisalt(yol: &str) -> String {
    let kucuk = yol.to_ascii_lowercase();
    if let Some(i) = kucuk.find(":\\users\\") {
        if i == 1 || kucuk[..i].ends_with(|c: char| c.is_ascii_alphabetic()) {
            let bas = i + 8;
            let son = yol[bas..].find('\\').map(|j| bas + j).unwrap_or(yol.len());
            return format!("{}%USERPROFILE%{}", &yol[..i - 1], &yol[son..]);
        }
    }
    yol.to_string()
}

pub fn dosya_adi(yol: &str) -> String {
    yol.rsplit('\\').next().unwrap_or(yol).to_string()
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Paket {
    pub no: String,
    pub host_name: String,
    pub desk_no: String,
    pub isletim: String,
    pub surum: String,
    pub dakika: Vec<Dakika>,
    pub program: Vec<Program>,
    pub hedef: Vec<Hedef>,
    pub olay: Vec<Olay>,
    pub eklenti: Vec<Eklenti>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Dakika {
    pub zaman: i64,
    pub cpu_yuzde: f32,
    pub ram_kullanilan: u64,
    pub ram_toplam: u64,
    pub takas_sayfa_sn: f32,
    pub disk_okuma: u64,
    pub disk_yazma: u64,
    pub disk_bekleme_ms: f32,
    pub disk_dolu_yuzde: f32,
    pub ag_gonderilen: u64,
    pub ag_alinan: u64,
    pub gecit_ms: Option<f32>,
    pub dns_ms: Option<f32>,
    pub sunucu_ms: Option<f32>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Program {
    pub zaman: i64,
    pub program: String,
    pub pid: u32,
    pub baslama: i64,
    pub cpu_yuzde: f32,
    pub ram: u64,
    pub disk_okuma: u64,
    pub disk_yazma: u64,
    pub ic_gonderilen: u64,
    pub ic_alinan: u64,
    pub net_gonderilen: u64,
    pub net_alinan: u64,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Hedef {
    pub zaman: i64,
    pub program: String,
    pub hedef: String,
    pub port: u16,
    pub deneme: u32,
    pub basarisiz: u32,
    pub gonderilen: u64,
    pub alinan: u64,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Olay {
    pub zaman: i64,
    pub tur: String,
    pub program: String,
    pub yol: String,
    pub ozet: String,
    pub imzalayan: String,
    pub imza_gecerli: u8,
    pub ust_program: String,
    pub ayrinti: String,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Eklenti {
    pub guncelleme: i64,
    pub tarayici: String,
    pub eklenti_id: String,
    pub ad: String,
    pub surum: String,
    pub izinler: Vec<String>,
    pub tum_siteler: u8,
    pub magazadan: u8,
    pub kaldirildi: u8,
}

#[cfg(test)]
mod sinama {
    use super::*;
    #[test]
    fn kullanici_adi_kalmaz() {
        assert_eq!(yol_kisalt(r"C:\Users\Ali Veli\AppData\a.exe"), r"C:\%USERPROFILE%\AppData\a.exe".replace("C:\\", ""));
        assert_eq!(yol_kisalt(r"C:\Windows\a.exe"), r"C:\Windows\a.exe");
        assert_eq!(yol_kisalt(r"file:_C:\users\x"), r"file:_%USERPROFILE%");
    }
}
