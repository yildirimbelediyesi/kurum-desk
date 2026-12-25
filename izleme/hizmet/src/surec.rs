//! Tüm süreçlerin CPU, bellek ve G/Ç sayaçları. Tek çekirdek çağrısı; süreçlere dokunulmaz.
use crate::tip::*;
use std::collections::HashMap;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::Threading::*;

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(sinif: i32, veri: *mut u8, boy: u32, gereken: *mut u32) -> i32;
}

#[repr(C)]
struct Ham {
    sonraki: u32,
    is_parcacigi: u32,
    ozel_bellek: i64,
    sert_hata: u32,
    tepe_is: u32,
    dongu: u64,
    olusma: i64,
    kullanici: i64,
    cekirdek: i64,
    ad_boy: u16,
    ad_enc: u16,
    ad: *const u16,
    oncelik: i32,
    pid: usize,
    ust: usize,
    tutamac: u32,
    oturum: u32,
    anahtar: usize,
    sanal_tepe: usize,
    sanal: usize,
    sayfa_hata: u32,
    diger: [usize; 9],
    islem: [i64; 3],
    okuma: i64,
    yazma: i64,
    diger_bayt: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Surec {
    pub ad: String,
    pub pid: u32,
    pub ust: u32,
    pub olusma: i64,
    pub islemci: i64,
    pub ram: u64,
    pub okuma: u64,
    pub yazma: u64,
}

pub fn liste(tampon: &mut Vec<u64>) -> Vec<Surec> {
    let mut gereken = 0u32;
    loop {
        if tampon.is_empty() {
            tampon.resize(64 * 1024, 0);
        }
        let d = unsafe { NtQuerySystemInformation(5, tampon.as_mut_ptr() as *mut u8, (tampon.len() * 8) as u32, &mut gereken) };
        if d as u32 == 0xC0000004 {
            tampon.resize(gereken as usize / 8 + 8192, 0);
            continue;
        }
        if d < 0 {
            return vec![];
        }
        break;
    }
    let mut sonuc = Vec::with_capacity(300);
    let mut p = tampon.as_ptr() as *const u8;
    loop {
        let h = unsafe { &*(p as *const Ham) };
        if h.pid != 0 {
            let ad = if h.ad.is_null() {
                "System".into()
            } else {
                unsafe { String::from_utf16_lossy(std::slice::from_raw_parts(h.ad, h.ad_boy as usize / 2)) }
            };
            sonuc.push(Surec {
                ad,
                pid: h.pid as u32,
                ust: h.ust as u32,
                olusma: h.olusma,
                islemci: h.kullanici + h.cekirdek,
                ram: h.ozel_bellek as u64,
                okuma: h.okuma as u64,
                yazma: h.yazma as u64,
            });
        }
        if h.sonraki == 0 {
            return sonuc;
        }
        p = unsafe { p.add(h.sonraki as usize) };
    }
}

pub fn yol(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// svchost.exe tek başına bir şey söylemez: PID → hizmet adları
pub fn hizmetler() -> HashMap<u32, String> {
    let mut m: HashMap<u32, Vec<String>> = HashMap::new();
    unsafe {
        let sc = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_ENUMERATE_SERVICE);
        if sc.is_null() {
            return HashMap::new();
        }
        let (mut gerek, mut adet, mut devam) = (0u32, 0u32, 0u32);
        let mut b: Vec<u64> = vec![0; 32 * 1024];
        loop {
            let ok = EnumServicesStatusExW(sc, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_ACTIVE, b.as_mut_ptr() as *mut u8,
                (b.len() * 8) as u32, &mut gerek, &mut adet, &mut devam, std::ptr::null());
            for i in 0..adet as usize {
                let s = &*(b.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW).add(i);
                m.entry(s.ServiceStatusProcess.dwProcessId).or_default().push(dar(s.lpServiceName));
            }
            if ok != 0 || devam == 0 || adet == 0 {
                break;
            }
        }
        CloseServiceHandle(sc);
    }
    m.into_iter()
        .map(|(p, mut a)| {
            // Kullanıcı başına hizmetlerin sonundaki "_1a2b3" her oturumda değişir
            for x in a.iter_mut() {
                if let Some((k, son)) = x.rsplit_once('_') {
                    if son.len() >= 4 && son.chars().all(|c| c.is_ascii_hexdigit()) {
                        *x = k.to_string();
                    }
                }
            }
            a.sort();
            let n = a.len();
            a.truncate(2);
            (p, if n > 2 { format!("{} +{}", a.join(", "), n - 2) } else { a.join(", ") })
        })
        .collect()
}
