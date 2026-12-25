//! Kimlik, yerel kuyruk ve gönderim.
use crate::tip::*;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const EN_COK_KUYRUK: u64 = 20 << 20;

#[derive(Deserialize, Clone)]
pub struct Ayar {
    /// ör. https://desk.example.com/izleme
    pub sunucu: String,
    #[serde(default)]
    pub kayit_anahtari: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct Kimlik {
    cihaz: String,
    anahtar: String,
}

pub struct Gonderici {
    klasor: PathBuf,
    ayar: Ayar,
    ag: ureq::Agent,
    kimlik: Option<Kimlik>,
}

pub fn rastgele() -> String {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).expect("rastgele sayı");
    crate::imza::onalti(&b)
}

pub fn adres_ayir(u: &str) -> Option<(String, u16, bool)> {
    let (s, k) = u.split_once("://")?;
    let guvenli = s == "https";
    if !guvenli && s != "http" {
        return None;
    }
    let ev = k.split('/').next()?;
    let (h, p) = match ev.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (ev, if guvenli { 443 } else { 80 }),
    };
    // Şifresiz gönderim yalnızca bu bilgisayardaki denemede
    (guvenli || h == "127.0.0.1" || h == "localhost").then(|| (h.to_string(), p, guvenli))
}

/// Yarım yazılmış dosya kalmasın
pub fn guvenli_yaz(yol: &Path, veri: &[u8]) -> std::io::Result<()> {
    let g = yol.with_extension("yeni");
    std::fs::write(&g, veri)?;
    std::fs::rename(g, yol)
}

impl Gonderici {
    pub fn yeni(klasor: &Path, ayar: Ayar) -> Result<Self, String> {
        std::fs::create_dir_all(klasor.join("kuyruk")).map_err(|e| e.to_string())?;
        adres_ayir(&ayar.sunucu).ok_or("sunucu adresi https olmalı")?;
        let kimlik = std::fs::read(klasor.join("kimlik.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let ag = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(60))
            .redirects(0)
            .tls_connector(Arc::new(native_tls::TlsConnector::new().map_err(|e| e.to_string())?))
            .build();
        Ok(Gonderici { klasor: klasor.into(), ayar, ag, kimlik })
    }

    pub fn kuyruga(&self, p: &Paket) -> std::io::Result<()> {
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&serde_json::to_vec(p)?)?;
        guvenli_yaz(&self.klasor.join("kuyruk").join(format!("{:012}-{}.gz", simdi(), p.no)), &z.finish()?)?;
        // Sunucuya uzun süre ulaşılamazsa en eskiler silinir
        let mut l = self.bekleyen();
        let mut boy: u64 = l.iter().map(|x| x.1).sum();
        while boy > EN_COK_KUYRUK && l.len() > 1 {
            let (f, b) = l.remove(0);
            let _ = std::fs::remove_file(f);
            boy -= b;
        }
        Ok(())
    }

    fn bekleyen(&self) -> Vec<(PathBuf, u64)> {
        let mut l: Vec<_> = std::fs::read_dir(self.klasor.join("kuyruk")).into_iter().flatten().flatten()
            .filter(|f| f.path().extension().map_or(false, |u| u == "gz"))
            .map(|f| (f.path(), f.metadata().map(|m| m.len()).unwrap_or(0))).collect();
        l.sort();
        l
    }

    fn kaydol(&mut self) -> Result<Kimlik, String> {
        if let Some(k) = &self.kimlik {
            return Ok(k.clone());
        }
        let y = self.ag.post(&format!("{}/v1/kayit", self.ayar.sunucu)).set("X-Kayit-Anahtari", &self.ayar.kayit_anahtari).call().map_err(kisa)?;
        let k: Kimlik = serde_json::from_str(&y.into_string().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        guvenli_yaz(&self.klasor.join("kimlik.json"), &serde_json::to_vec(&k).unwrap()).map_err(|e| e.to_string())?;
        self.kimlik = Some(k.clone());
        Ok(k)
    }

    /// Kuyruğu eskiden yeniye boşaltır; ilk geçici hatada durur, veri kuyrukta kalır.
    pub fn bosalt(&mut self) -> Result<usize, String> {
        let l = self.bekleyen();
        if l.is_empty() {
            return Ok(0);
        }
        let k = self.kaydol()?;
        let mut n = 0;
        for (f, _) in l.into_iter().take(100) {
            let b = std::fs::read(&f).map_err(|e| e.to_string())?;
            let s = self.ag.post(&format!("{}/v1/veri", self.ayar.sunucu))
                .set("Authorization", &format!("Bearer {}.{}", k.cihaz, k.anahtar))
                .set("Content-Encoding", "gzip").set("Content-Type", "application/json").send_bytes(&b);
            match s {
                Ok(_) => n += 1,
                // Sunucunun hiçbir zaman kabul etmeyeceği paket kuyruğu tıkamasın
                Err(ureq::Error::Status(kod @ (400 | 413), y)) => crate::gunluk(&format!("paket reddedildi ({kod}): {}", y.into_string().unwrap_or_default())),
                Err(e) => return Err(kisa(e)),
            }
            let _ = std::fs::remove_file(&f);
        }
        Ok(n)
    }
}

fn kisa(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(k, _) => format!("sunucu {k} döndürdü"),
        ureq::Error::Transport(t) => format!("bağlanılamadı: {:?}", t.kind()),
    }
}

#[cfg(test)]
mod sinama {
    use super::*;
    #[test]
    fn adresler() {
        assert_eq!(adres_ayir("https://a.b/izleme"), Some(("a.b".into(), 443, true)));
        assert_eq!(adres_ayir("http://127.0.0.1:8130"), Some(("127.0.0.1".into(), 8130, false)));
        assert_eq!(adres_ayir("http://a.b"), None);
        assert_eq!(adres_ayir("a.b"), None);
    }
}
