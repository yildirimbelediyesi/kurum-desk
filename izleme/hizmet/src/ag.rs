//! Program başına ağ: Windows'un olay sistemi (ETW). Paket içeriği görülmez; yalnızca
//! PID, adres, port ve bayt sayısı okunur. Yönetici yetkisi ister; yoksa toplamlarla yetinilir.
use crate::tip::genis;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::*;
use windows_sys::Win32::System::Diagnostics::Etw::*;

const AG: GUID = GUID { data1: 0x7DD42A49, data2: 0x5329, data3: 0x4832, data4: [0x8D, 0xFD, 0x43, 0xD9, 0x79, 0x15, 0x3A, 0x88] };
const SUREC: GUID = GUID { data1: 0x22FB2CD6, data2: 0x0E7B, data3: 0x422B, data4: [0xA0, 0xC7, 0x2F, 0xAD, 0x1F, 0xD0, 0xE7, 0x16] };
const OTURUM: &str = crate::marka::HIZMET;
/// Bellek sınırı: iki okuma arasında bundan çok farklı adres tutulmaz
const EN_COK_HEDEF: usize = 20_000;

#[derive(Default, Clone, Copy, Debug)]
pub struct Bayt {
    pub giden: u64,
    pub gelen: u64,
}

#[derive(Default)]
struct Durum {
    hedef: HashMap<(u32, IpAddr, u16), Bayt>,
    yerel: HashSet<IpAddr>,
    tasan: u64,
    /// Hizmet çalışırken açılan süreçlerin adları
    ad: HashMap<u32, String>,
    /// Kapanıp PID'si başka programa verilen süreçlerin trafiği
    kapanan: Vec<Kapanan>,
}

pub struct Kapanan {
    pub pid: u32,
    pub ad: String,
    pub ip: IpAddr,
    pub port: u16,
    pub bayt: Bayt,
}

pub struct Trafik {
    pub acik: HashMap<(u32, IpAddr, u16), Bayt>,
    pub kapanan: Vec<Kapanan>,
}

static DURUM: OnceLock<Mutex<Durum>> = OnceLock::new();
static YENI: OnceLock<Mutex<Sender<Baslayan>>> = OnceLock::new();

pub struct Baslayan {
    pub pid: u32,
    pub ust: u32,
    pub nt_yol: String,
}

fn durum() -> &'static Mutex<Durum> {
    DURUM.get_or_init(Default::default)
}

pub fn kurum_ici(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            a.is_private() || a.is_link_local() || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(b) => kurum_ici(&IpAddr::V4(b)),
            None => matches!(a.segments()[0] & 0xffc0, 0xfe80) || a.segments()[0] & 0xfe00 == 0xfc00,
        },
    }
}

/// Bilgisayarın kendi içi ve yayın adresleri sayılmaz
pub fn sayilmaz(ip: &IpAddr) -> bool {
    ip.is_loopback() || ip.is_multicast() || ip.is_unspecified() || matches!(ip, IpAddr::V4(a) if a.is_broadcast() || a.octets()[3] == 255)
}

fn yerel_adresler() -> HashSet<IpAddr> {
    let mut s = HashSet::new();
    unsafe {
        let mut t: *mut MIB_UNICASTIPADDRESS_TABLE = std::ptr::null_mut();
        if GetUnicastIpAddressTable(AF_UNSPEC, &mut t) == 0 {
            for x in std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize) {
                if x.Address.si_family == AF_INET {
                    s.insert(IpAddr::V4(Ipv4Addr::from(x.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes())));
                } else {
                    s.insert(IpAddr::V6(Ipv6Addr::from(x.Address.Ipv6.sin6_addr.u.Byte)));
                }
            }
            FreeMibTable(t as *const _);
        }
    }
    s
}

/// Son okumadan bu yana biriken trafiği verir ve sıfırlar
pub fn al() -> Trafik {
    let y = yerel_adresler();
    let mut d = durum().lock().unwrap();
    d.yerel = y;
    d.tasan = 0;
    Trafik { acik: std::mem::take(&mut d.hedef), kapanan: std::mem::take(&mut d.kapanan) }
}

/// Uzun çalışmada kapanmış süreçlerin adları birikmesin
pub fn adlari_buda(canli: &HashSet<u32>) {
    let mut d = durum().lock().unwrap();
    if d.ad.len() > 5000 {
        d.ad.retain(|p, _| canli.contains(p));
    }
}

/// PID yeniden kullanılınca eski sahibinin trafiği yenisine yazılmasın
fn pid_devri(d: &mut Durum, pid: u32, ad: String) {
    let eski = d.ad.insert(pid, ad).unwrap_or_else(|| "?".into());
    let k: Vec<_> = d.hedef.keys().filter(|k| k.0 == pid).copied().collect();
    for a in k {
        let bayt = d.hedef.remove(&a).unwrap();
        if d.kapanan.len() < EN_COK_HEDEF {
            d.kapanan.push(Kapanan { pid, ad: eski.clone(), ip: a.1, port: a.2, bayt });
        }
    }
}

fn u32_al(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}

fn ag_olayi(kod: u16, b: &[u8]) {
    let (gelen, v6) = match kod {
        10 | 42 => (false, false),
        11 | 43 => (true, false),
        26 | 58 => (false, true),
        27 | 59 => (true, true),
        _ => return,
    };
    let a = if v6 { 16 } else { 4 };
    if b.len() < 8 + 2 * a + 4 {
        return;
    }
    let adres = |i: usize| -> IpAddr {
        if v6 {
            IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(&b[i..i + 16]).unwrap()))
        } else {
            IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(&b[i..i + 4]).unwrap()))
        }
    };
    let port = |i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
    let (pid, boy) = (u32_al(b, 0), u32_al(b, 4) as u64);
    let (h, k) = (adres(8), adres(8 + a));
    let (hp, kp) = (port(8 + 2 * a), port(10 + 2 * a));
    let mut d = durum().lock().unwrap();
    // Gelen UDP olaylarında kaynak ve hedef yer değiştirebilir: karşı taraf, bizim olmayan adrestir
    let (uzak, up, yp) = if d.yerel.contains(&h) && !d.yerel.contains(&k) { (k, kp, hp) } else { (h, hp, kp) };
    if sayilmaz(&uzak) || d.yerel.contains(&uzak) {
        return;
    }
    // Bize bağlanan tarafın geçici portu anlamsızdır ve satır sayısını şişirir
    let up = if up >= 49152 && yp < 49152 { 0 } else { up };
    if d.hedef.len() >= EN_COK_HEDEF && !d.hedef.contains_key(&(pid, uzak, up)) {
        d.tasan += boy;
        return;
    }
    let e = d.hedef.entry((pid, uzak, up)).or_default();
    if gelen {
        e.gelen += boy
    } else {
        e.giden += boy
    }
}

fn surec_olayi(surum: u8, b: &[u8]) {
    let ust_yeri = if surum >= 3 { 20 } else { 12 };
    if b.len() < ust_yeri + 4 {
        return;
    }
    let onek: Vec<u8> = "\\Device\\".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let Some(i) = b.windows(onek.len()).position(|w| w == onek) else { return };
    let yol: Vec<u16> = b[i..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    let (pid, nt_yol) = (u32_al(b, 0), String::from_utf16_lossy(&yol));
    pid_devri(&mut durum().lock().unwrap(), pid, crate::tip::dosya_adi(&nt_yol));
    if let Some(s) = YENI.get() {
        let _ = s.lock().unwrap().send(Baslayan { pid, ust: u32_al(b, ust_yeri), nt_yol });
    }
}

unsafe extern "system" fn olay(r: *mut EVENT_RECORD) {
    let r = &*r;
    if r.UserData.is_null() {
        return;
    }
    let b = std::slice::from_raw_parts(r.UserData as *const u8, r.UserDataLength as usize);
    let d = r.EventHeader.EventDescriptor;
    if r.EventHeader.ProviderId.data1 == AG.data1 {
        ag_olayi(d.Id, b);
    } else if d.Id == 1 {
        surec_olayi(d.Version, b);
    }
}

#[repr(C, align(8))]
struct Ozellik {
    p: EVENT_TRACE_PROPERTIES,
    ad: [u16; 64],
}

fn ozellik() -> Ozellik {
    let mut o: Ozellik = unsafe { std::mem::zeroed() };
    o.p.Wnode.BufferSize = std::mem::size_of::<Ozellik>() as u32;
    o.p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    o.p.Wnode.ClientContext = 1;
    o.p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    o.p.BufferSize = 64;
    o.p.MinimumBuffers = 4;
    o.p.MaximumBuffers = 32;
    o.p.FlushTimer = 1;
    o.p.LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    o
}

pub fn durdur() {
    let mut o = ozellik();
    unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, genis(OTURUM).as_ptr(), &mut o.p, EVENT_TRACE_CONTROL_STOP) };
}

/// Başlamazsa Windows hata kodunu döndürür (5: yetki yok)
pub fn baslat(yeni: Sender<Baslayan>) -> Result<(), u32> {
    let _ = YENI.set(Mutex::new(yeni));
    durum().lock().unwrap().yerel = yerel_adresler();
    durdur(); // önceki çalışmadan kalan oturum
    unsafe {
        let mut o = ozellik();
        let mut h: CONTROLTRACE_HANDLE = std::mem::zeroed();
        let k = StartTraceW(&mut h, genis(OTURUM).as_ptr(), &mut o.p);
        if k != 0 {
            return Err(k);
        }
        for (g, anahtar) in [(&AG, 0x30u64), (&SUREC, 0x10)] {
            let k = EnableTraceEx2(h, g, EVENT_CONTROL_CODE_ENABLE_PROVIDER, TRACE_LEVEL_INFORMATION as u8, anahtar, 0, 0, std::ptr::null());
            if k != 0 {
                durdur();
                return Err(k);
            }
        }
        let mut ad = genis(OTURUM);
        let mut l: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
        l.LoggerName = ad.as_mut_ptr();
        l.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
        l.Anonymous2.EventRecordCallback = Some(olay);
        let t = OpenTraceW(&mut l);
        if t.Value == u64::MAX {
            let k = GetLastError();
            durdur();
            return Err(k);
        }
        std::thread::spawn(move || {
            ProcessTrace(&t, 1, std::ptr::null(), std::ptr::null());
            CloseTrace(t);
        });
    }
    Ok(())
}

/// Yanıt bekleyen bağlantı denemeleri (SYN_SENT): tarama yapan program burada birikir
pub fn denemeler() -> Vec<(u32, IpAddr, u16)> {
    let mut s = vec![];
    unsafe {
        for af in [AF_INET, AF_INET6] {
            let mut n = 0u32;
            GetExtendedTcpTable(std::ptr::null_mut(), &mut n, 0, af as u32, TCP_TABLE_OWNER_PID_ALL, 0);
            let mut b: Vec<u64> = vec![0; n as usize / 8 + 1024];
            n = (b.len() * 8) as u32;
            if GetExtendedTcpTable(b.as_mut_ptr() as *mut _, &mut n, 0, af as u32, TCP_TABLE_OWNER_PID_ALL, 0) != 0 {
                continue;
            }
            let port = |p: u32| u16::from_be(p as u16);
            if af == AF_INET {
                let t = &*(b.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                for x in std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize) {
                    if x.dwState == MIB_TCP_STATE_SYN_SENT as u32 {
                        s.push((x.dwOwningPid, IpAddr::V4(Ipv4Addr::from(x.dwRemoteAddr.to_ne_bytes())), port(x.dwRemotePort)));
                    }
                }
            } else {
                let t = &*(b.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
                for x in std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize) {
                    if x.dwState == MIB_TCP_STATE_SYN_SENT as u32 {
                        s.push((x.dwOwningPid, IpAddr::V6(Ipv6Addr::from(x.ucRemoteAddr)), port(x.dwRemotePort)));
                    }
                }
            }
        }
    }
    s.retain(|(_, ip, _)| !sayilmaz(ip));
    s
}

#[cfg(test)]
mod sinama {
    use super::*;
    #[test]
    fn adres_siniflari() {
        for (a, ic) in [("10.0.1.20", true), ("192.168.1.1", true), ("142.250.1.1", false), ("fe80::1", true), ("2a00::1", false), ("::ffff:10.0.0.1", true)] {
            assert_eq!(kurum_ici(&a.parse().unwrap()), ic, "{a}");
        }
        for a in ["127.0.0.1", "224.0.0.251", "ff02::fb", "255.255.255.255", "10.0.2.255"] {
            assert!(sayilmaz(&a.parse().unwrap()), "{a}");
        }
    }
    #[test]
    fn olay_cozumu() {
        durum().lock().unwrap().yerel = ["10.0.0.5".parse().unwrap()].into();
        let mut b = vec![];
        b.extend(7u32.to_le_bytes());
        b.extend(100u32.to_le_bytes());
        b.extend([8, 8, 8, 8, 10, 0, 0, 5]);
        b.extend(443u16.to_be_bytes());
        b.extend(50000u16.to_be_bytes());
        ag_olayi(10, &b);
        ag_olayi(11, &b);
        ag_olayi(11, &b[..10]);
        let x = al().acik[&(7, "8.8.8.8".parse().unwrap(), 443)];
        assert_eq!((x.giden, x.gelen), (100, 100));

        // curl kapanır, aynı PID conhost'a verilir
        pid_devri(&mut durum().lock().unwrap(), 7, "curl.exe".into());
        ag_olayi(11, &b);
        pid_devri(&mut durum().lock().unwrap(), 7, "conhost.exe".into());
        ag_olayi(10, &b);
        let t = al();
        assert_eq!((t.kapanan.len(), t.kapanan[0].ad.as_str(), t.kapanan[0].bayt.gelen), (1, "curl.exe", 100));
        assert_eq!(t.acik.values().map(|x| x.gelen).sum::<u64>(), 0);
    }
}
