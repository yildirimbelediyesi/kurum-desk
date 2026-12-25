//! Dosya özeti (SHA-256) ve imza denetimi: gömülü imza, yoksa Windows kataloğu.
//! İnternete çıkılmaz; iptal listesi yalnızca Windows önbelleğinden okunabilir.
use crate::tip::*;
use sha2::{Digest, Sha256};
use std::io::Read;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Cryptography::Catalog::*;
use windows_sys::Win32::Security::Cryptography::*;
use windows_sys::Win32::Security::WinTrust::*;
use windows_sys::Win32::Storage::FileSystem::*;

pub fn ozet(yol: &str) -> Option<String> {
    let mut f = std::fs::File::open(yol).ok()?;
    let mut h = Sha256::new();
    let mut b = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut b).ok()?;
        if n == 0 {
            return Some(onalti(&h.finalize()));
        }
        h.update(&b[..n]);
    }
}

pub fn onalti(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

unsafe fn denetle(v: &mut WINTRUST_DATA) -> (bool, String) {
    let mut eylem = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    v.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
    v.dwUIChoice = WTD_UI_NONE;
    v.fdwRevocationChecks = WTD_REVOKE_NONE;
    v.dwStateAction = WTD_STATEACTION_VERIFY;
    v.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL;
    let k = WinVerifyTrust(INVALID_HANDLE_VALUE, &mut eylem, v as *mut _ as *mut _);
    let mut ad = String::new();
    let p = WTHelperProvDataFromStateData(v.hWVTStateData);
    if !p.is_null() {
        let s = WTHelperGetProvSignerFromChain(p, 0, 0, 0);
        if !s.is_null() && (*s).csCertChain > 0 {
            let c = (*(*s).pasCertChain).pCert;
            let mut b = [0u16; 256];
            CertGetNameStringW(c, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), b.as_mut_ptr(), 256);
            ad = dar(b.as_ptr());
        }
    }
    v.dwStateAction = WTD_STATEACTION_CLOSE;
    WinVerifyTrust(INVALID_HANDLE_VALUE, &mut eylem, v as *mut _ as *mut _);
    (k == 0, ad)
}

/// (geçerli mi, imzalayan)
pub fn imza(yol: &str) -> (bool, String) {
    unsafe {
        let y = genis(yol);
        let mut f: WINTRUST_FILE_INFO = std::mem::zeroed();
        f.cbStruct = std::mem::size_of::<WINTRUST_FILE_INFO>() as u32;
        f.pcwszFilePath = y.as_ptr();
        let mut v: WINTRUST_DATA = std::mem::zeroed();
        v.dwUnionChoice = WTD_CHOICE_FILE;
        v.Anonymous.pFile = &mut f;
        let s = denetle(&mut v);
        if s.0 || !s.1.is_empty() {
            return s;
        }
        katalog(&y).unwrap_or(s)
    }
}

/// Windows'un kendi dosyalarının çoğu tek tek değil, katalogla imzalıdır
unsafe fn katalog(y: &[u16]) -> Option<(bool, String)> {
    let h = CreateFileW(y.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_DELETE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
    if h == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut sonuc = None;
    let mut yonetici = 0isize;
    if CryptCATAdminAcquireContext2(&mut yonetici, std::ptr::null(), genis("SHA256").as_ptr(), std::ptr::null(), 0) != 0 {
        let mut n = 0u32;
        CryptCATAdminCalcHashFromFileHandle2(yonetici, h, &mut n, std::ptr::null_mut(), 0);
        let mut oz = vec![0u8; n as usize];
        if n > 0 && CryptCATAdminCalcHashFromFileHandle2(yonetici, h, &mut n, oz.as_mut_ptr(), 0) != 0 {
            let k = CryptCATAdminEnumCatalogFromHash(yonetici, oz.as_ptr(), n, 0, std::ptr::null_mut());
            if k != 0 {
                let mut b: CATALOG_INFO = std::mem::zeroed();
                b.cbStruct = std::mem::size_of::<CATALOG_INFO>() as u32;
                if CryptCATCatalogInfoFromContext(k, &mut b, 0) != 0 {
                    let etiket = genis(&onalti(&oz).to_uppercase());
                    let mut c: WINTRUST_CATALOG_INFO = std::mem::zeroed();
                    c.cbStruct = std::mem::size_of::<WINTRUST_CATALOG_INFO>() as u32;
                    c.pcwszCatalogFilePath = b.wszCatalogFile.as_ptr();
                    c.pcwszMemberFilePath = y.as_ptr();
                    c.pcwszMemberTag = etiket.as_ptr();
                    c.hMemberFile = h;
                    c.pbCalculatedFileHash = oz.as_mut_ptr();
                    c.cbCalculatedFileHash = n;
                    c.hCatAdmin = yonetici;
                    let mut v: WINTRUST_DATA = std::mem::zeroed();
                    v.dwUnionChoice = WTD_CHOICE_CATALOG;
                    v.Anonymous.pCatalog = &mut c;
                    sonuc = Some(denetle(&mut v));
                }
                CryptCATAdminReleaseCatalogContext(yonetici, k, 0);
            }
        }
        CryptCATAdminReleaseContext(yonetici, 0);
    }
    CloseHandle(h);
    sonuc
}

#[cfg(test)]
mod sinama {
    #[test]
    fn imzalar() {
        // notepad kataloglu veya gömülü, explorer gömülü; kendi sınama dosyamız imzasız
        for d in [r"C:\Windows\explorer.exe", r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\where.exe"] {
            let (g, ad) = super::imza(d);
            assert!(g && ad.contains("Microsoft"), "{d}: {g} {ad}");
        }
        let ben = std::env::current_exe().unwrap();
        assert!(!super::imza(ben.to_str().unwrap()).0);
    }
}
