//! Kurulum paketinin çağırdığı komutlar. Yönetici yetkisi ister.
//!   kur --ayar <ayar.json>   klasörü hazırlar, hizmeti kaydeder ve başlatır
//!   durdur                   sürüm yükseltmeden önce
//!   kaldir                   hizmeti ve yerel verisini siler
use crate::{gonder, marka, AD};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use windows_service::service::*;
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};

type Sonuc<T> = Result<T, String>;

pub fn klasor() -> PathBuf {
    PathBuf::from(std::env::var("ProgramData").unwrap_or(r"C:\ProgramData".into())).join(marka::KLASOR).join("izleme")
}

fn icacls(yol: &Path, a: &[&str]) -> Sonuc<()> {
    let exe = PathBuf::from(std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\icacls.exe");
    let c = Command::new(exe).arg(yol).args(a).output().map_err(|e| format!("icacls: {e}"))?;
    c.status.success().then_some(()).ok_or_else(|| format!("klasör izni verilemedi: {}", yol.display()))
}

/// ProgramData içinde herkes klasör açabilir. Önceden açılmış klasör ya da
/// bağlantı, SYSTEM olarak çalışan hizmeti başka yere yazdırmamalı.
fn klasor_hazirla(k: &Path) -> Sonuc<()> {
    for d in [k.parent().ok_or("klasör yolu bozuk")?, k] {
        if let Ok(m) = std::fs::symlink_metadata(d) {
            if m.file_type().is_symlink() || !m.is_dir() {
                std::fs::remove_dir(d).or_else(|_| std::fs::remove_file(d)).map_err(|e| format!("{}: {e}", d.display()))?;
            }
        }
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        icacls(d, &["/setowner", "*S-1-5-32-544", "/T", "/C", "/L", "/Q"])?;
        icacls(d, &["/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F", "/Q"])?;
    }
    Ok(())
}

fn ac(erisim: ServiceAccess) -> Sonuc<Option<Service>> {
    let m = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT).map_err(|e| format!("hizmet yöneticisi: {e}"))?;
    match m.open_service(AD, erisim) {
        Ok(s) => Ok(Some(s)),
        Err(windows_service::Error::Winapi(e)) if e.raw_os_error() == Some(1060) => Ok(None),
        Err(e) => Err(format!("hizmet açılamadı: {e}")),
    }
}

pub fn durdur() -> Sonuc<()> {
    let Some(s) = ac(ServiceAccess::STOP | ServiceAccess::QUERY_STATUS)? else { return Ok(()) };
    let durum = || s.query_status().map(|d| d.current_state).map_err(|e| e.to_string());
    if durum()? == ServiceState::Stopped {
        return Ok(());
    }
    let _ = s.stop();
    let t = Instant::now();
    while durum()? != ServiceState::Stopped {
        if t.elapsed() > Duration::from_secs(20) {
            return Err("hizmet 20 saniyede durmadı".into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

pub fn kur(ayar: &Path) -> Sonuc<()> {
    let b = std::fs::read(ayar).map_err(|e| format!("ayar okunamadı: {e}"))?;
    let a: gonder::Ayar = serde_json::from_slice(&b).map_err(|e| format!("ayar bozuk: {e}"))?;
    gonder::adres_ayir(&a.sunucu).ok_or("sunucu adresi https olmalı")?;
    durdur()?;
    let k = klasor();
    klasor_hazirla(&k)?;
    // kimlik.json korunur: yükseltmede bilgisayar yeni cihaz sayılmaz
    gonder::guvenli_yaz(&k.join("ayar.json"), &b).map_err(|e| format!("ayar yazılamadı: {e}"))?;
    let bilgi = ServiceInfo {
        name: AD.into(),
        display_name: OsString::from(marka::GORUNEN),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: std::env::current_exe().map_err(|e| e.to_string())?,
        launch_arguments: vec![],
        dependencies: vec![],
        account_name: None,
        account_password: None,
    };
    let erisim = ServiceAccess::CHANGE_CONFIG | ServiceAccess::START;
    let s = match ac(erisim)? {
        Some(s) => {
            s.change_config(&bilgi).map_err(|e| format!("hizmet güncellenemedi: {e}"))?;
            s
        }
        None => ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CREATE_SERVICE)
            .and_then(|m| m.create_service(&bilgi, erisim)).map_err(|e| format!("hizmet kaydedilemedi: {e}"))?,
    };
    let _ = s.set_description("Bilgisayarın işlemci, bellek, disk ve ağ yükünü ölçer; güvenlik olaylarını bildirir. Yalnızca okur.");
    let _ = s.set_delayed_auto_start(true);
    let yeniden = |sn| ServiceAction { action_type: ServiceActionType::Restart, delay: Duration::from_secs(sn) };
    let _ = s.update_failure_actions(ServiceFailureActions {
        reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(86400)),
        reboot_msg: None,
        command: None,
        actions: Some(vec![yeniden(60), yeniden(300), yeniden(900)]),
    });
    s.start::<&str>(&[]).map_err(|e| format!("hizmet başlatılamadı: {e}"))
}

pub fn kaldir() -> Sonuc<()> {
    durdur()?;
    if let Some(s) = ac(ServiceAccess::DELETE)? {
        s.delete().map_err(|e| format!("hizmet silinemedi: {e}"))?;
    }
    let k = klasor();
    if k.exists() {
        std::fs::remove_dir_all(&k).map_err(|e| format!("{}: {e}", k.display()))?;
    }
    if let Some(u) = k.parent() {
        let _ = std::fs::remove_dir(u); // yalnızca boşsa silinir
    }
    Ok(())
}
