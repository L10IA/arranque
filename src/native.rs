//! Lecturas nativas de Win32, sin procesos externos: registro, servicios,
//! accesos directos (.lnk), información de versión e iconos. Todo es de solo
//! lectura; los cambios viven en `scan.rs`.

#![allow(clippy::upper_case_acronyms)]

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

pub const HKCU: isize = 0x8000_0001u32 as i32 as isize;
pub const HKLM: isize = 0x8000_0002u32 as i32 as isize;
pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_BINARY: u32 = 3;
const KEY_READ: u32 = 0x2_0019;

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(hkey: isize, sub: *const u16, opts: u32, sam: u32, out: *mut isize) -> i32;
    fn RegEnumValueW(hkey: isize, index: u32, name: *mut u16, name_len: *mut u32, reserved: *mut u32, ty: *mut u32, data: *mut u8, data_len: *mut u32) -> i32;
    fn RegCloseKey(hkey: isize) -> i32;
    fn OpenSCManagerW(machine: *const u16, db: *const u16, access: u32) -> isize;
    fn EnumServicesStatusExW(scm: isize, level: u32, ty: u32, state: u32, buf: *mut u8, size: u32, needed: *mut u32, returned: *mut u32, resume: *mut u32, group: *const u16) -> i32;
    fn OpenServiceW(scm: isize, name: *const u16, access: u32) -> isize;
    fn QueryServiceConfigW(svc: isize, cfg: *mut u8, size: u32, needed: *mut u32) -> i32;
    fn QueryServiceConfig2W(svc: isize, level: u32, buf: *mut u8, size: u32, needed: *mut u32) -> i32;
    fn CloseServiceHandle(h: isize) -> i32;
}
#[link(name = "version")]
extern "system" {
    fn GetFileVersionInfoSizeW(path: *const u16, handle: *mut u32) -> u32;
    fn GetFileVersionInfoW(path: *const u16, handle: u32, len: u32, data: *mut c_void) -> i32;
    fn VerQueryValueW(block: *const c_void, sub: *const u16, out: *mut *mut c_void, len: *mut u32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn ExtractIconExW(file: *const u16, index: i32, large: *mut isize, small: *mut isize, n: u32) -> u32;
}
#[link(name = "user32")]
extern "system" {
    fn GetIconInfo(icon: isize, info: *mut IconInfo) -> i32;
    fn DestroyIcon(icon: isize) -> i32;
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn GetObjectW(h: isize, size: i32, out: *mut c_void) -> i32;
    fn GetDIBits(dc: isize, bmp: isize, start: u32, lines: u32, bits: *mut c_void, info: *mut BitmapInfo, usage: u32) -> i32;
    fn DeleteObject(h: isize) -> i32;
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
fn wide_path(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}
unsafe fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() { return String::new(); }
    let mut n = 0usize;
    while *p.add(n) != 0 { n += 1; }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

// ---------------------------------------------------------------- registro
pub struct RegValue {
    pub name: String,
    pub ty: u32,
    pub data: Vec<u8>,
}

/// Todos los valores de una clave (vacío si no existe o no se puede leer).
pub fn reg_values(root: isize, sub: &str) -> Vec<RegValue> {
    let mut out = Vec::new();
    let mut h: isize = 0;
    let s = wide(sub);
    if unsafe { RegOpenKeyExW(root, s.as_ptr(), 0, KEY_READ, &mut h) } != 0 {
        return out;
    }
    let mut name = vec![0u16; 16_384];
    let mut data = vec![0u8; 4096];
    let mut i = 0u32;
    loop {
        let mut nl = name.len() as u32;
        let mut dl = data.len() as u32;
        let mut ty = 0u32;
        let rc = unsafe { RegEnumValueW(h, i, name.as_mut_ptr(), &mut nl, null_mut(), &mut ty, data.as_mut_ptr(), &mut dl) };
        if rc == 234 {
            // ERROR_MORE_DATA: más espacio y se repite el mismo índice.
            let want = (dl as usize).max(data.len() * 2);
            data.resize(want, 0);
            continue;
        }
        if rc != 0 { break; } // 259 = no hay más
        out.push(RegValue { name: String::from_utf16_lossy(&name[..nl as usize]), ty, data: data[..dl as usize].to_vec() });
        i += 1;
    }
    unsafe { RegCloseKey(h) };
    out
}

/// REG_SZ / REG_EXPAND_SZ crudos (sin expandir variables).
pub fn reg_string(data: &[u8]) -> String {
    let units: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

// ---------------------------------------------------------------- servicios
#[repr(C)]
struct EnumServiceStatusProcessW {
    service_name: *const u16,
    display_name: *const u16,
    status: [u32; 9],
}
#[repr(C)]
struct QueryServiceConfig {
    service_type: u32,
    start_type: u32,
    error_control: u32,
    binary_path: *const u16,
    load_order_group: *const u16,
    tag_id: u32,
    dependencies: *const u16,
    start_name: *const u16,
    display_name: *const u16,
}

pub struct Service {
    pub name: String,
    pub display: String,
    pub path: String,
    /// 2 = automático, 3 = manual, 4 = desactivado.
    pub start_type: u32,
    pub delayed: bool,
}

/// Servicios Win32 con su tipo de inicio (no incluye controladores).
pub fn services() -> Vec<Service> {
    let mut out = Vec::new();
    unsafe {
        let scm = OpenSCManagerW(null(), null(), 0x0001 | 0x0004);
        if scm == 0 { return out; }
        let (mut needed, mut returned, mut resume) = (0u32, 0u32, 0u32);
        EnumServicesStatusExW(scm, 0, 0x30, 3, null_mut(), 0, &mut needed, &mut returned, &mut resume, null());
        let mut buf: Vec<u64> = vec![0; needed as usize / 8 + 8192];
        resume = 0;
        let ok = EnumServicesStatusExW(
            scm, 0, 0x30, 3, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32,
            &mut needed, &mut returned, &mut resume, null(),
        );
        if ok == 0 {
            CloseServiceHandle(scm);
            return out;
        }
        let items = std::slice::from_raw_parts(buf.as_ptr() as *const EnumServiceStatusProcessW, returned as usize);
        for it in items {
            let h = OpenServiceW(scm, it.service_name, 0x0001); // SERVICE_QUERY_CONFIG
            if h == 0 { continue; }
            let mut need = 0u32;
            QueryServiceConfigW(h, null_mut(), 0, &mut need);
            let mut cb: Vec<u64> = vec![0; need as usize / 8 + 16];
            if QueryServiceConfigW(h, cb.as_mut_ptr().cast(), (cb.len() * 8) as u32, &mut need) != 0 {
                let cfg = &*(cb.as_ptr() as *const QueryServiceConfig);
                let mut d = [0u64; 2];
                let mut n2 = 0u32;
                let delayed = QueryServiceConfig2W(h, 3, d.as_mut_ptr().cast(), 16, &mut n2) != 0 && (d[0] as u32) != 0;
                out.push(Service {
                    name: from_wide_ptr(it.service_name),
                    display: from_wide_ptr(it.display_name),
                    path: from_wide_ptr(cfg.binary_path),
                    start_type: cfg.start_type,
                    delayed,
                });
            }
            CloseServiceHandle(h);
        }
        CloseServiceHandle(scm);
    }
    out
}

// ---------------------------------------------------------------- versión
/// (FileDescription, CompanyName) del recurso de versión, si lo hay.
pub fn version_strings(path: &Path) -> (String, String) {
    let w = wide_path(path);
    unsafe {
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(w.as_ptr(), &mut handle);
        if size == 0 { return (String::new(), String::new()); }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(w.as_ptr(), 0, size, buf.as_mut_ptr().cast()) == 0 {
            return (String::new(), String::new());
        }
        let block = buf.as_ptr() as *const c_void;
        let mut langs: Vec<(u16, u16)> = Vec::new();
        let mut ptr: *mut c_void = null_mut();
        let mut len = 0u32;
        if VerQueryValueW(block, wide("\\VarFileInfo\\Translation").as_ptr(), &mut ptr, &mut len) != 0 && len >= 4 {
            let p = ptr as *const u16;
            for i in 0..(len as usize / 4) {
                langs.push((*p.add(i * 2), *p.add(i * 2 + 1)));
            }
        }
        langs.extend([(0x0409, 0x04B0), (0x0409, 0x04E4), (0x0000, 0x04B0), (0x0C0A, 0x04B0)]);
        let query = |key: &str| -> String {
            for (l, c) in &langs {
                let sub = wide(&format!("\\StringFileInfo\\{l:04x}{c:04x}\\{key}"));
                let mut p: *mut c_void = null_mut();
                let mut n = 0u32;
                if VerQueryValueW(block, sub.as_ptr(), &mut p, &mut n) != 0 && n > 0 && !p.is_null() {
                    let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, n as usize));
                    let s = s.trim_end_matches('\0').trim().to_string();
                    if !s.is_empty() { return s; }
                }
            }
            String::new()
        };
        (query("FileDescription"), query("CompanyName"))
    }
}

// ---------------------------------------------------------------- iconos
#[repr(C)]
struct IconInfo {
    f_icon: i32,
    x_hotspot: u32,
    y_hotspot: u32,
    mask: isize,
    color: isize,
}
#[repr(C)]
struct Bitmap {
    ty: i32,
    width: i32,
    height: i32,
    width_bytes: i32,
    planes: u16,
    bits_pixel: u16,
    bits: *mut c_void,
}
#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    clr_used: u32,
    clr_important: u32,
}
#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [u32; 2],
}

fn bmi(w: i32, h: i32) -> BitmapInfo {
    BitmapInfo {
        header: BitmapInfoHeader {
            size: 40, width: w, height: -h, planes: 1, bit_count: 32, compression: 0,
            size_image: 0, x_ppm: 0, y_ppm: 0, clr_used: 0, clr_important: 0,
        },
        colors: [0; 2],
    }
}

/// Icono grande del ejecutable en RGBA (ancho, alto, píxeles). Sin icono propio → None.
pub fn icon_rgba(path: &Path) -> Option<(usize, usize, Vec<u8>)> {
    let w = wide_path(path);
    unsafe {
        let mut large: isize = 0;
        let n = ExtractIconExW(w.as_ptr(), 0, &mut large, null_mut(), 1);
        if n == 0 || large == 0 { return None; }
        let r = hicon_to_rgba(large);
        DestroyIcon(large);
        r
    }
}

unsafe fn hicon_to_rgba(icon: isize) -> Option<(usize, usize, Vec<u8>)> {
    let mut ii: IconInfo = std::mem::zeroed();
    if GetIconInfo(icon, &mut ii) == 0 { return None; }
    let result = (|| {
        if ii.color == 0 { return None; }
        let mut bm: Bitmap = std::mem::zeroed();
        if GetObjectW(ii.color, std::mem::size_of::<Bitmap>() as i32, (&mut bm as *mut Bitmap).cast()) == 0 { return None; }
        let (w, h) = (bm.width, bm.height);
        if w <= 0 || h <= 0 || w > 256 || h > 256 { return None; }
        let dc = GetDC(0);
        let mut info = bmi(w, h);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let got = GetDIBits(dc, ii.color, 0, h as u32, px.as_mut_ptr().cast(), &mut info, 0);
        // Iconos antiguos sin canal alfa: la transparencia está en la máscara.
        if got != 0 && !px.chunks_exact(4).any(|p| p[3] != 0) && ii.mask != 0 {
            let mut minfo = bmi(w, h);
            let mut mask = vec![0u8; (w * h * 4) as usize];
            if GetDIBits(dc, ii.mask, 0, h as u32, mask.as_mut_ptr().cast(), &mut minfo, 0) != 0 {
                for (p, m) in px.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                    p[3] = if m[0] != 0 { 0 } else { 255 };
                }
            } else {
                for p in px.chunks_exact_mut(4) { p[3] = 255; }
            }
        }
        ReleaseDC(0, dc);
        if got == 0 { return None; }
        for p in px.chunks_exact_mut(4) { p.swap(0, 2); } // BGRA → RGBA
        Some((w as usize, h as usize, px))
    })();
    if ii.color != 0 { DeleteObject(ii.color); }
    if ii.mask != 0 { DeleteObject(ii.mask); }
    result
}

// ---------------------------------------------------------------- accesos directos
fn rd_u16(b: &[u8], o: usize) -> Option<u16> { b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]])) }
fn rd_u32(b: &[u8], o: usize) -> Option<u32> { b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])) }
fn ansi_z(b: &[u8], o: usize) -> String {
    let s = b.get(o..).unwrap_or(&[]);
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    s[..end].iter().map(|&c| c as char).collect()
}
fn utf16_z(b: &[u8], o: usize) -> String {
    let s = b.get(o..).unwrap_or(&[]);
    let units: Vec<u16> = s.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    String::from_utf16_lossy(&units)
}

/// Destino y argumentos de un .lnk (formato MS-SHLLINK), sin COM.
pub fn lnk_target(path: &Path) -> Option<(String, String)> {
    let b = std::fs::read(path).ok()?;
    if rd_u32(&b, 0)? != 0x4C { return None; }
    let flags = rd_u32(&b, 0x14)?;
    let mut off = 0x4Cusize;
    if flags & 0x1 != 0 {
        off += 2 + rd_u16(&b, off)? as usize;
    }
    let mut target = String::new();
    if flags & 0x2 != 0 {
        let li = off;
        let size = rd_u32(&b, li)? as usize;
        let header = rd_u32(&b, li + 4)? as usize;
        let li_flags = rd_u32(&b, li + 8)?;
        if li_flags & 0x1 != 0 {
            if header >= 0x24 {
                let o = rd_u32(&b, li + 0x1C)? as usize;
                if o != 0 { target = utf16_z(&b, li + o); }
            }
            if target.is_empty() {
                target = ansi_z(&b, li + rd_u32(&b, li + 0x10)? as usize);
                let suffix = rd_u32(&b, li + 0x18)? as usize;
                if suffix != 0 { target.push_str(&ansi_z(&b, li + suffix)); }
            }
        }
        off = li + size;
    }
    let unicode = flags & 0x80 != 0;
    let read = |off: &mut usize| -> Option<String> {
        let n = rd_u16(&b, *off)? as usize;
        *off += 2;
        let bytes = if unicode { n * 2 } else { n };
        let raw = b.get(*off..*off + bytes)?;
        *off += bytes;
        Some(if unicode {
            String::from_utf16_lossy(&raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
        } else {
            raw.iter().map(|&c| c as char).collect()
        })
    };
    let _name = if flags & 0x4 != 0 { read(&mut off) } else { None };
    let relative = if flags & 0x8 != 0 { read(&mut off) } else { None };
    let _workdir = if flags & 0x10 != 0 { read(&mut off) } else { None };
    let args = if flags & 0x20 != 0 { read(&mut off) } else { None };
    if target.is_empty() {
        if let (Some(rel), Some(dir)) = (relative, path.parent()) {
            let p: PathBuf = dir.join(rel);
            target = p.to_string_lossy().to_string();
        }
    }
    Some((target, args.unwrap_or_default()))
}
