//! Bilgisayarın toplam CPU, bellek, disk ve ağ sayaçları ile gecikme ölçümü.
use crate::tip::*;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::Dns::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Ioctl::*;
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::SystemInformation::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::IO::DeviceIoControl;

#[derive(Default, Clone, Copy)]
struct Sayac {
    bos: u64,
    toplam: u64,
    okuma: u64,
    yazma: u64,
    disk_sure: u64,
    disk_adet: u64,
    giden: u64,
    gelen: u64,
}

pub struct Sistem {
    onceki: Sayac,
    zaman: Instant,
    pdh: isize,
    takas: isize,
}

fn ft(f: FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

fn sayac() -> Sayac {
    let mut s = Sayac::default();
    unsafe {
        let (mut b, mut c, mut k): (FILETIME, FILETIME, FILETIME) = std::mem::zeroed();
        GetSystemTimes(&mut b, &mut c, &mut k);
        s.bos = ft(b);
        s.toplam = ft(c) + ft(k); // çekirdek süresi boşta geçeni de içerir

        for i in 0..8 {
            let h = CreateFileW(genis(&format!(r"\\.\PhysicalDrive{i}")).as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
            if h == INVALID_HANDLE_VALUE {
                continue;
            }
            let mut d: DISK_PERFORMANCE = std::mem::zeroed();
            let mut n = 0;
            if DeviceIoControl(h, IOCTL_DISK_PERFORMANCE, std::ptr::null(), 0, &mut d as *mut _ as *mut _,
                std::mem::size_of::<DISK_PERFORMANCE>() as u32, &mut n, std::ptr::null_mut()) != 0
            {
                s.okuma += d.BytesRead as u64;
                s.yazma += d.BytesWritten as u64;
                s.disk_sure += (d.ReadTime + d.WriteTime) as u64;
                s.disk_adet += d.ReadCount as u64 + d.WriteCount as u64;
            }
            CloseHandle(h);
        }

        let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut t) == 0 {
            let a = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
            // Yalnızca gerçek kartlar; sanal kartlar aynı trafiği ikinci kez sayar
            for x in a.iter().filter(|x| x.InterfaceAndOperStatusFlags._bitfield & 1 == 1) {
                s.giden += x.OutOctets;
                s.gelen += x.InOctets;
            }
            FreeMibTable(t as *const _);
        }
    }
    s
}

impl Sistem {
    pub fn yeni() -> Self {
        let (mut pdh, mut takas) = (0isize, 0isize);
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut pdh) == 0 {
                PdhAddEnglishCounterW(pdh, genis(r"\Memory\Pages Input/sec").as_ptr(), 0, &mut takas);
                PdhCollectQueryData(pdh);
            }
        }
        Sistem { onceki: sayac(), zaman: Instant::now(), pdh, takas }
    }

    pub fn olc(&mut self, zaman: i64) -> (Dakika, f64) {
        let (y, o) = (sayac(), self.onceki);
        let sure = self.zaman.elapsed().as_secs_f64().max(0.001);
        self.onceki = y;
        self.zaman = Instant::now();
        let fark = |a: u64, b: u64| a.saturating_sub(b);
        let mut d = Dakika { zaman, ..Default::default() };
        let top = fark(y.toplam, o.toplam) as f32;
        if top > 0.0 {
            d.cpu_yuzde = (100.0 * (1.0 - fark(y.bos, o.bos) as f32 / top)).clamp(0.0, 100.0);
        }
        d.disk_okuma = fark(y.okuma, o.okuma);
        d.disk_yazma = fark(y.yazma, o.yazma);
        let adet = fark(y.disk_adet, o.disk_adet);
        if adet > 0 {
            d.disk_bekleme_ms = (fark(y.disk_sure, o.disk_sure) as f64 / adet as f64 / 10_000.0) as f32;
        }
        d.ag_gonderilen = fark(y.giden, o.giden);
        d.ag_alinan = fark(y.gelen, o.gelen);
        unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            GlobalMemoryStatusEx(&mut m);
            d.ram_toplam = m.ullTotalPhys;
            d.ram_kullanilan = m.ullTotalPhys - m.ullAvailPhys;
            let (mut bos, mut hepsi) = (0u64, 0u64);
            let kok = std::env::var("SystemDrive").unwrap_or("C:".into()) + "\\";
            if GetDiskFreeSpaceExW(genis(&kok).as_ptr(), std::ptr::null_mut(), &mut hepsi, &mut bos) != 0 && hepsi > 0 {
                d.disk_dolu_yuzde = (100.0 * (1.0 - bos as f64 / hepsi as f64)) as f32;
            }
            if self.takas != 0 && PdhCollectQueryData(self.pdh) == 0 {
                let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
                if PdhGetFormattedCounterValue(self.takas, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut v) == 0 {
                    d.takas_sayfa_sn = v.Anonymous.doubleValue as f32;
                }
            }
        }
        (d, sure)
    }
}

fn ms(t: Instant) -> f32 {
    t.elapsed().as_secs_f32() * 1000.0
}

/// Varsayılan ağ geçidine ping
fn gecit() -> Option<f32> {
    unsafe {
        let mut hedef: SOCKADDR_INET = std::mem::zeroed();
        hedef.Ipv4.sin_family = AF_INET;
        hedef.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes([1, 1, 1, 1]);
        let mut yol: MIB_IPFORWARD_ROW2 = std::mem::zeroed();
        let mut kaynak: SOCKADDR_INET = std::mem::zeroed();
        if GetBestRoute2(std::ptr::null(), 0, std::ptr::null(), &hedef, 0, &mut yol, &mut kaynak) != 0 {
            return None;
        }
        let g = yol.NextHop.Ipv4.sin_addr.S_un.S_addr;
        if g == 0 {
            return None;
        }
        let h = IcmpCreateFile();
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let veri = [0u8; 32];
        let mut y = [0u64; 32];
        let t = Instant::now();
        let n = IcmpSendEcho(h, g, veri.as_ptr() as *const _, 32, std::ptr::null(), y.as_mut_ptr() as *mut _, 256, 2000);
        let sure = ms(t);
        let durum = (*(y.as_ptr() as *const ICMP_ECHO_REPLY)).Status;
        IcmpCloseHandle(h);
        (n > 0 && durum == 0).then_some(sure)
    }
}

fn dns(ad: &str) -> Option<f32> {
    if ad.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    unsafe {
        let mut kayit: *mut DNS_RECORDA = std::ptr::null_mut();
        let t = Instant::now();
        // Önbellek atlanır, gerçek DNS sunucusu ölçülür
        let d = DnsQuery_W(genis(ad).as_ptr(), DNS_TYPE_A, DNS_QUERY_BYPASS_CACHE | DNS_QUERY_NO_HOSTS_FILE, std::ptr::null_mut(),
            &mut kayit as *mut _ as *mut _, std::ptr::null_mut());
        let sure = ms(t);
        if !kayit.is_null() {
            DnsFree(kayit as *const _, DnsFreeRecordList);
        }
        (d == 0).then_some(sure)
    }
}

pub fn gecikme(sunucu: &str, port: u16) -> (Option<f32>, Option<f32>, Option<f32>) {
    let baglan = (sunucu, port).to_socket_addrs().ok().and_then(|mut a| a.next()).and_then(|a| {
        let t = Instant::now();
        TcpStream::connect_timeout(&a, Duration::from_secs(3)).ok().map(|_| ms(t))
    });
    (gecit(), dns(sunucu), baglan)
}

pub fn isletim() -> String {
    use winreg::{enums::*, RegKey};
    let k = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let Ok(k) = k else { return "Windows".into() };
    let yapi: String = k.get_value("CurrentBuildNumber").unwrap_or_default();
    let ubr: u32 = k.get_value("UBR").unwrap_or(0);
    let ad = if yapi.parse::<u32>().unwrap_or(0) >= 22000 { "Windows 11" } else { "Windows 10" };
    format!("{ad} {yapi}.{ubr}")
}

/// Hizmetin kendi kullandığı işlemci (100 ns) ve özel bellek
pub fn kendim() -> (u64, u64) {
    use windows_sys::Win32::System::ProcessStatus::*;
    unsafe {
        let h = GetCurrentProcess();
        let (mut a, mut b, mut c, mut d): (FILETIME, FILETIME, FILETIME, FILETIME) = std::mem::zeroed();
        GetProcessTimes(h, &mut a, &mut b, &mut c, &mut d);
        let mut m: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        K32GetProcessMemoryInfo(h, &mut m as *mut _ as *mut _, std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
        (ft(c) + ft(d), m.PrivateUsage as u64)
    }
}
