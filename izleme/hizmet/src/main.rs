//! Desk izleme hizmeti. Yalnızca okur: hiçbir programı durdurmaz, hiçbir ayarı değiştirmez.
//!
//!   desk-izleme konsol --klasor <klasör> [--sure <sn>] [--hiz <n>]   deneme
//!   (parametresiz)                                                       Windows hizmeti
//!   kur --ayar <dosya> | durdur | kaldir                                 kurulum paketi
mod ag;
mod envanter;
mod gonder;
mod imza;
mod kurulum;
mod marka;
mod sistem;
mod surec;
mod tip;
mod topla;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_service::service::*;
use windows_service::service_control_handler::{register, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};

const AD: &str = marka::HIZMET;
static GUNLUK: OnceLock<PathBuf> = OnceLock::new();

/// Küçük, dönen günlük: en fazla 2 × 512 KB
pub fn gunluk(s: &str) {
    let Some(y) = GUNLUK.get() else { return eprintln!("{s}") };
    if std::fs::metadata(y).map_or(false, |m| m.len() > 512 * 1024) {
        let _ = std::fs::rename(y, y.with_extension("eski.log"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(y) {
        use std::io::Write;
        let _ = writeln!(f, "{} {s}", tip::simdi());
    }
}

fn hazirla(klasor: &Path, hiz: u32) -> Result<topla::Secenek, String> {
    let b = std::fs::read(klasor.join("ayar.json")).map_err(|e| format!("ayar.json okunamadı: {e}"))?;
    let ayar = serde_json::from_slice(&b).map_err(|e| format!("ayar.json bozuk: {e}"))?;
    let _ = GUNLUK.set(klasor.join("izleme.log"));
    Ok(topla::Secenek { klasor: klasor.into(), ayar, hiz })
}

define_windows_service!(giris, hizmet);

fn hizmet(_: Vec<OsString>) {
    let (dur, al) = channel();
    let Ok(h) = register(AD, move |k| match k {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = dur.send(());
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    }) else { return };
    let durum = |d: ServiceState, kod: u32| {
        let _ = h.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: d,
            controls_accepted: if d == ServiceState::Running { ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN } else { ServiceControlAccept::empty() },
            exit_code: ServiceExitCode::Win32(kod),
            checkpoint: 0,
            wait_hint: Duration::from_secs(10),
            process_id: None,
        });
    };
    durum(ServiceState::Running, 0);
    let s = hazirla(&kurulum::klasor(), 1).and_then(|s| topla::calis(s, al));
    if let Err(e) = &s {
        gunluk(e);
    }
    durum(ServiceState::Stopped, s.is_err() as u32);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let al = |ad: &str| a.iter().position(|x| x == ad).and_then(|i| a.get(i + 1)).cloned();
    let islem = match a.get(1).map(String::as_str) {
        Some("kur") => Some(al("--ayar").ok_or("--ayar gerekli".into()).and_then(|y| kurulum::kur(Path::new(&y)))),
        Some("durdur") => Some(kurulum::durdur()),
        Some("kaldir") => Some(kurulum::kaldir()),
        _ => None,
    };
    if let Some(s) = islem {
        if let Err(e) = s {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if a.get(1).map(String::as_str) != Some("konsol") {
        if let Err(e) = service_dispatcher::start(AD, giris) {
            eprintln!("Bu program Windows hizmeti olarak çalışır ({e}). Deneme: desk-izleme konsol --klasor <klasör>");
            std::process::exit(1);
        }
        return;
    }
    let klasor = PathBuf::from(al("--klasor").expect("--klasor gerekli"));
    let hiz = al("--hiz").and_then(|x| x.parse().ok()).unwrap_or(1).clamp(1, 20);
    let sure: u64 = al("--sure").and_then(|x| x.parse().ok()).unwrap_or(600);
    let s = hazirla(&klasor, hiz).unwrap_or_else(|e| panic!("{e}"));
    let (dur, alici) = channel();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(sure));
        let _ = dur.send(());
    });
    let t = Instant::now();
    let r = topla::calis(s, alici);
    let (cpu, ram) = sistem::kendim();
    let n = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let ozet = format!("sonuc={r:?} sure={:.0}sn islemci={:.2}sn (tek cekirdegin %{:.2}, bilgisayarin %{:.3}) bellek={:.1}MB",
        t.elapsed().as_secs_f64(), cpu as f64 / 1e7, cpu as f64 / 1e5 / t.elapsed().as_secs_f64(), cpu as f64 / 1e5 / t.elapsed().as_secs_f64() / n, ram as f64 / 1e6);
    println!("{ozet}");
    let _ = std::fs::write(klasor.join("sonuc.txt"), ozet);
}
