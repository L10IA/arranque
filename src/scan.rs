//! Lectura de TODAS las fuentes de inicio de Windows y cambios reversibles.
//!
//! Cómo se apaga cada cosa (nunca se borra nada):
//! - Registro `Run` y carpetas de inicio: con `StartupApproved`, el mismo
//!   mecanismo que usa el Administrador de tareas. El programa sigue
//!   registrado; Windows simplemente no lo lanza. Las apps que se vuelven a
//!   registrar solas (Edge, Teams…) no pueden deshacerlo.
//! - `RunOnce` (no admite `StartupApproved`): se quita el valor y se guarda
//!   tal cual en `%LOCALAPPDATA%\Arranque\disabled.json`.
//! - Tareas programadas: `schtasks /change /disable`.
//! - Servicios de terceros: `sc config start= disabled`, guardando si era
//!   «automático» o «automático (retrasado)» para restaurarlo igual.

use crate::catalog::{explain, Explanation, Impact, Recommendation};
use crate::native;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const APPROVED_BASE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved";

/// Proceso hijo sin ventana de consola (la app es de subsistema gráfico).
fn cmd(prog: &str) -> Command {
    let mut c = Command::new(prog);
    #[cfg(windows)]
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

// ---------------------------------------------------------------- Win32
#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    pub type Hkey = isize;
    // HKEY_* son LONG con signo extendidos a puntero (0xFFFFFFFF8000000x).
    pub const HKCU: Hkey = 0x8000_0001u32 as i32 as isize;
    pub const HKLM: Hkey = 0x8000_0002u32 as i32 as isize;
    pub const REG_SZ: u32 = 1;
    pub const REG_EXPAND_SZ: u32 = 2;
    pub const REG_BINARY: u32 = 3;

    #[link(name = "advapi32")]
    extern "system" {
        pub fn RegSetKeyValueW(hkey: Hkey, sub: *const u16, name: *const u16, ty: u32, data: *const c_void, cb: u32) -> i32;
        pub fn RegDeleteKeyValueW(hkey: Hkey, sub: *const u16, name: *const u16) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        pub fn IsUserAnAdmin() -> i32;
        pub fn ShellExecuteW(hwnd: isize, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
    }

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

fn reg_error(code: i32, what: &str) -> String {
    match code {
        5 => format!("Windows no dejó cambiar {what}: hace falta abrir Arranque como administrador."),
        2 => format!("No se encontró {what} en el registro (puede que ya no exista)."),
        c => format!("Windows devolvió el error {c} al cambiar {what}."),
    }
}

#[cfg(windows)]
fn hive_handle(hive: &str) -> win::Hkey {
    if hive.eq_ignore_ascii_case("HKLM") { win::HKLM } else { win::HKCU }
}

#[cfg(windows)]
fn reg_set_string(hive: &str, subkey: &str, name: &str, data: &str, expand: bool) -> Result<(), String> {
    let sub = win::wide(subkey);
    let nm = win::wide(name);
    let val = win::wide(data);
    let ty = if expand { win::REG_EXPAND_SZ } else { win::REG_SZ };
    let rc = unsafe {
        win::RegSetKeyValueW(hive_handle(hive), sub.as_ptr(), nm.as_ptr(), ty, val.as_ptr().cast(), (val.len() * 2) as u32)
    };
    if rc == 0 { Ok(()) } else { Err(reg_error(rc, &format!("«{name}»"))) }
}

#[cfg(windows)]
fn reg_set_binary(hive: &str, subkey: &str, name: &str, data: &[u8]) -> Result<(), String> {
    let sub = win::wide(subkey);
    let nm = win::wide(name);
    let rc = unsafe {
        win::RegSetKeyValueW(hive_handle(hive), sub.as_ptr(), nm.as_ptr(), win::REG_BINARY, data.as_ptr().cast(), data.len() as u32)
    };
    if rc == 0 { Ok(()) } else { Err(reg_error(rc, &format!("«{name}»"))) }
}

#[cfg(windows)]
fn reg_delete(hive: &str, subkey: &str, name: &str) -> Result<(), String> {
    let sub = win::wide(subkey);
    let nm = win::wide(name);
    let rc = unsafe { win::RegDeleteKeyValueW(hive_handle(hive), sub.as_ptr(), nm.as_ptr()) };
    if rc == 0 { Ok(()) } else { Err(reg_error(rc, &format!("«{name}»"))) }
}

/// ¿El proceso tiene el token de administrador activo (elevado)?
pub fn is_admin() -> bool {
    #[cfg(windows)]
    unsafe {
        win::IsUserAnAdmin() != 0
    }
    #[cfg(not(windows))]
    false
}

/// Abre una instancia elevada (UAC). Devuelve true si el usuario la aceptó.
pub fn relaunch_as_admin() -> bool {
    #[cfg(windows)]
    {
        let Ok(exe) = std::env::current_exe() else { return false };
        let op = win::wide("runas");
        let file = win::wide(&exe.to_string_lossy());
        let rc = unsafe {
            win::ShellExecuteW(0, op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1)
        };
        rc > 32
    }
    #[cfg(not(windows))]
    false
}

// ---------------------------------------------------------------- modelo
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    RegistryUser,
    RegistryMachine,
    StartupFolderUser,
    StartupFolderMachine,
    ScheduledTask,
    Service,
}

impl SourceKind {
    pub fn label(self) -> &'static str {
        match self {
            SourceKind::RegistryUser => "Registro de tu usuario",
            SourceKind::RegistryMachine => "Registro de todo el equipo",
            SourceKind::StartupFolderUser => "Carpeta de inicio de tu usuario",
            SourceKind::StartupFolderMachine => "Carpeta de inicio de todo el equipo",
            SourceKind::ScheduledTask => "Tarea programada",
            SourceKind::Service => "Servicio automático",
        }
    }
    pub fn is_app(self) -> bool {
        !matches!(self, SourceKind::ScheduledTask | SourceKind::Service)
    }
    pub fn needs_admin(self) -> bool {
        matches!(self, SourceKind::RegistryMachine | SourceKind::StartupFolderMachine | SourceKind::Service)
    }
}

#[derive(Debug)]
pub struct IconRgba {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: String,
    /// Nombre legible (descripción del ejecutable cuando la hay).
    pub name: String,
    /// Nombre tal como lo registró Windows (valor, archivo, tarea o servicio).
    pub raw_name: String,
    pub kind: SourceKind,
    /// Clave para revertir: nombre del valor / archivo / ruta de tarea / servicio.
    pub key: String,
    /// HKCU / HKLM (registro y carpetas de inicio).
    pub hive: String,
    /// Subclave del registro donde vive el valor (solo registro).
    pub subkey: String,
    pub reg_type: String,
    pub command: String,
    pub enabled: bool,
    pub publisher: String,
    pub note: Option<String>,
    pub explanation: Explanation,
    #[serde(skip)]
    pub icon: Option<Arc<IconRgba>>,
    #[serde(skip)]
    pub delayed: bool,
}

impl Entry {
    pub fn impact(&self) -> Impact { self.explanation.impact }
    pub fn third_party(&self) -> bool { self.explanation.third_party }
    pub fn safe_to_disable(&self) -> bool {
        self.explanation.recommendation == Recommendation::Seguro && !self.explanation.protected
    }
    pub fn exe_path(&self) -> Option<PathBuf> { exe_path_of(&self.command) }
}

// ---------------------------------------------------------------- almacén
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stored {
    pub id: String,
    pub kind: String, // registry | startup | service
    #[serde(default)]
    pub hive: String,
    #[serde(default)]
    pub subkey: String,
    #[serde(default)]
    pub value_name: String,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub data_type: String,
    #[serde(default)]
    pub original_path: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub service_name: String,
    #[serde(default)]
    pub start_mode: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub display_name: String,
}

pub fn store_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Arranque")
}
fn store_path() -> PathBuf { store_dir().join("disabled.json") }
fn disabled_folder() -> PathBuf { store_dir().join("startup-disabled") }

pub fn load_store() -> Vec<Stored> {
    std::fs::read_to_string(store_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Escritura atómica: se escribe a un temporal y se renombra.
fn save_store(v: &[Stored]) -> Result<(), String> {
    let dir = store_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("disabled.json.tmp");
    let json = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, store_path()).map_err(|e| e.to_string())
}

fn user_startup() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Microsoft\\Windows\\Start Menu\\Programs\\Startup")
}
fn common_startup() -> PathBuf {
    PathBuf::from(std::env::var("ProgramData").unwrap_or_default()).join("Microsoft\\Windows\\Start Menu\\Programs\\Startup")
}

// ---------------------------------------------------------------- rutas
fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let var = &after[..end];
                match std::env::var(var) {
                    Ok(v) if !var.is_empty() => out.push_str(&v),
                    _ => { out.push('%'); out.push_str(var); out.push('%'); }
                }
                rest = &after[end + 1..];
            }
            None => { out.push_str(&rest[start..]); rest = ""; }
        }
    }
    out.push_str(rest);
    out
}

/// Ruta del ejecutable al que apunta un comando de inicio, si existe.
pub fn exe_path_of(command: &str) -> Option<PathBuf> {
    let c = command.trim();
    if c.is_empty() { return None; }
    let raw = if let Some(rest) = c.strip_prefix('"') {
        rest.split('"').next().unwrap_or("").to_string()
    } else {
        // to_ascii_lowercase conserva las posiciones de bytes.
        let lower = c.to_ascii_lowercase();
        let end = [".exe", ".lnk", ".bat", ".cmd", ".com"]
            .iter()
            .filter_map(|ext| lower.find(ext).map(|p| p + ext.len()))
            .min();
        match end {
            Some(e) => c[..e].to_string(),
            None => c.split_whitespace().next().unwrap_or("").to_string(),
        }
    };
    let expanded = expand_env(raw.trim());
    let p = PathBuf::from(&expanded);
    if p.is_absolute() && p.is_file() { return Some(p); }
    if !expanded.contains('\\') && !expanded.is_empty() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let sys = PathBuf::from(root).join("System32").join(&expanded);
        if sys.is_file() { return Some(sys); }
    }
    None
}

/// «MicrosoftEdgeAutoLaunch_AB52…» → «MicrosoftEdgeAutoLaunch»;
/// «GoogleUpdaterTaskUser159.0.8140.0» → «GoogleUpdaterTaskUser».
fn humanize(raw: &str) -> String {
    let mut s = raw.trim().trim_end_matches(".lnk").to_string();
    if let Some(pos) = s.rfind('_') {
        let tail = &s[pos + 1..];
        if tail.len() >= 12 && tail.chars().all(|c| c.is_ascii_hexdigit()) {
            s.truncate(pos);
        }
    }
    if let Some(pos) = s.find('{') { s.truncate(pos); }
    let trimmed = s.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').to_string();
    if !trimmed.is_empty() { s = trimmed; }
    s.trim().to_string()
}

// ---------------------------------------------------------------- escaneo
pub fn trace(msg: &str) {
    if let Ok(path) = std::env::var("ARRANQUE_LOG") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            let _ = writeln!(f, "{t} {msg}");
        }
    }
}

#[derive(Deserialize, Default)]
struct PsTasks {
    #[serde(default)]
    tasks: Vec<PsTask>,
}
#[derive(Deserialize)]
struct PsTask { path: String, name: String, state: String, action: String }

/// Tareas con disparador «al iniciar sesión» (9) o «al arrancar» (8), vía la
/// API COM del Programador de tareas. Es lo único que aún necesita PowerShell.
const PS_TASKS: &str = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'SilentlyContinue'; $ProgressPreference = 'SilentlyContinue'
$tasks = New-Object System.Collections.ArrayList
$svc = New-Object -ComObject Schedule.Service; $svc.Connect()
$stack = New-Object System.Collections.Stack; $stack.Push($svc.GetFolder('\'))
while ($stack.Count -gt 0) {
  $f = $stack.Pop()
  foreach ($sub in $f.GetFolders(0)) { $stack.Push($sub) }
  foreach ($tk in $f.GetTasks(1)) {
    $d = $tk.Definition; $hit = $false
    foreach ($tr in $d.Triggers) { if ($tr.Type -eq 8 -or $tr.Type -eq 9) { $hit = $true; break } }
    if (-not $hit) { continue }
    $acts = @(); foreach ($a in $d.Actions) { if ($a.Type -eq 0) { $acts += ("$($a.Path) $($a.Arguments)").Trim() } }
    $folder = "$($f.Path)"; if (-not $folder.EndsWith('\')) { $folder += '\' }
    $state = if ($tk.Enabled) { 'Ready' } else { 'Disabled' }
    [void]$tasks.Add([pscustomobject]@{ path = $folder; name = "$($tk.Name)"; state = $state; action = ($acts -join '; ') })
  }
}
[pscustomobject]@{ tasks = @($tasks) } | ConvertTo-Json -Compress -Depth 4
"#;

fn powershell(script: &str) -> Option<String> {
    let mut c = cmd("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    let out = c.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().trim_start_matches('\u{feff}').to_string())
}

fn approval_disabled(b0: u8) -> bool {
    // 02/06 = activado, 03/07 = desactivado (lo que escribe el Administrador de tareas).
    b0 >= 3 && b0 % 2 == 1
}

fn approval_sub(kind: SourceKind, subkey: &str) -> Option<&'static str> {
    match kind {
        SourceKind::RegistryUser | SourceKind::RegistryMachine => {
            let s = subkey.to_ascii_lowercase();
            if s.ends_with("runonce") { None } else if s.contains("wow6432node") { Some("Run32") } else { Some("Run") }
        }
        SourceKind::StartupFolderUser | SourceKind::StartupFolderMachine => Some("StartupFolder"),
        _ => None,
    }
}

fn is_windows_path(cmd: &str) -> bool {
    let l = cmd.to_ascii_lowercase();
    let l = l.trim_start_matches('"');
    l.starts_with("c:\\windows") || l.starts_with("%systemroot%") || l.starts_with("%windir%") || l.starts_with("\\systemroot") || l.starts_with("system32\\")
}

const RUN_KEYS: [(&str, &str); 6] = [
    ("HKCU", "Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
    ("HKCU", "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce"),
    ("HKCU", "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run"),
    ("HKLM", "Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
    ("HKLM", "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce"),
    ("HKLM", "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run"),
];

fn root_of(hive: &str) -> isize { if hive == "HKLM" { native::HKLM } else { native::HKCU } }

/// Aplicaciones (registro y carpetas de inicio) y servicios: todo nativo, en milisegundos.
pub fn scan_base() -> Vec<Entry> {
    trace("base: inicio");
    let mut stored = load_store();
    let mut store_dirty = false;
    let mut entries: Vec<Entry> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // Estado de StartupApproved: (hive, subclave, nombre) → primer byte.
    let mut approved: HashMap<(String, String, String), u8> = HashMap::new();
    for hive in ["HKCU", "HKLM"] {
        for sub in ["Run", "Run32", "StartupFolder"] {
            for v in native::reg_values(root_of(hive), &format!("{APPROVED_BASE}\\{sub}")) {
                if v.ty == native::REG_BINARY && !v.data.is_empty() {
                    approved.insert((hive.to_string(), sub.to_string(), v.name.to_lowercase()), v.data[0]);
                }
            }
        }
    }
    let is_off = |hive: &str, sub: Option<&str>, name: &str| -> bool {
        sub.and_then(|s| approved.get(&(hive.to_string(), s.to_string(), name.to_lowercase())))
            .map(|b| approval_disabled(*b))
            .unwrap_or(false)
    };

    trace("base: StartupApproved leído");
    // 1) Registro Run / RunOnce
    for (hive, subkey) in RUN_KEYS {
        for v in native::reg_values(root_of(hive), subkey) {
            if v.name.is_empty() || (v.ty != native::REG_SZ && v.ty != native::REG_EXPAND_SZ) { continue; }
            let data = native::reg_string(&v.data);
            let id = format!("reg:{hive}:{subkey}:{}", v.name);
            if !seen.insert(id.clone()) { continue; }
            let kind = if hive == "HKLM" { SourceKind::RegistryMachine } else { SourceKind::RegistryUser };
            entries.push(Entry {
                id, name: v.name.clone(), raw_name: v.name.clone(), kind, key: v.name.clone(),
                hive: hive.into(), subkey: subkey.into(),
                reg_type: if v.ty == native::REG_EXPAND_SZ { "REG_EXPAND_SZ".into() } else { "REG_SZ".into() },
                command: data.clone(), enabled: !is_off(hive, approval_sub(kind, subkey), &v.name),
                publisher: String::new(), note: None,
                explanation: explain(&v.name, &data, is_windows_path(&data)),
                icon: None, delayed: false,
            });
        }
    }

    // 2) Carpetas de inicio
    for (dir, folder_kind, hive, kind) in [
        (user_startup(), "user", "HKCU", SourceKind::StartupFolderUser),
        (common_startup(), "common", "HKLM", SourceKind::StartupFolderMachine),
    ] {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for f in rd.flatten() {
            let path = f.path();
            if !path.is_file() { continue; }
            let file = f.file_name().to_string_lossy().to_string();
            if file.eq_ignore_ascii_case("desktop.ini") { continue; }
            let id = format!("startup:{folder_kind}:{file}");
            if !seen.insert(id.clone()) { continue; }
            let cmdline = if file.to_ascii_lowercase().ends_with(".lnk") {
                native::lnk_target(&path)
                    .map(|(t, a)| if a.is_empty() { format!("\"{t}\"") } else { format!("\"{t}\" {a}") })
                    .unwrap_or_else(|| path.to_string_lossy().to_string())
            } else {
                path.to_string_lossy().to_string()
            };
            let display = file.trim_end_matches(".lnk").to_string();
            entries.push(Entry {
                id, name: display.clone(), raw_name: file.clone(), kind, key: file.clone(),
                hive: hive.into(), subkey: String::new(), reg_type: String::new(),
                command: cmdline.clone(), enabled: !is_off(hive, Some("StartupFolder"), &file),
                publisher: String::new(), note: None,
                explanation: explain(&display, &cmdline, false), icon: None, delayed: false,
            });
        }
    }

    trace("base: registro y carpetas leídos");
    // 3) Servicios: automáticos, más los que apagó Arranque.
    let services = native::services();
    trace(&format!("base: {} servicios leídos", services.len()));
    let stored_svcs: HashMap<String, Stored> = stored.iter().filter(|s| s.kind == "service").map(|s| (s.id.clone(), s.clone())).collect();
    for s in &services {
        let id = format!("svc:{}", s.name);
        let auto = s.start_type == 2;
        let ours = stored_svcs.get(&id);
        if !auto && !(s.start_type == 4 && ours.is_some()) { continue; }
        if !seen.insert(id.clone()) { continue; }
        if auto && ours.is_some() {
            // El cambio no llegó a aplicarse (p. ej. sin admin) o se revirtió fuera.
            stored.retain(|x| x.id != id);
            store_dirty = true;
        }
        let from_win = is_windows_path(&s.path);
        let mut e = explain(&s.display, &s.path, from_win);
        if from_win {
            e.third_party = false;
            e.protected = true;
            e.recommendation = Recommendation::Dejar;
        }
        let delayed = if auto { s.delayed } else { ours.map(|o| o.start_mode == "delayed-auto").unwrap_or(false) };
        entries.push(Entry {
            id, name: s.display.clone(), raw_name: s.name.clone(), kind: SourceKind::Service,
            key: s.name.clone(), hive: String::new(), subkey: String::new(), reg_type: String::new(),
            command: s.path.clone(), enabled: auto,
            publisher: if from_win { "Microsoft Windows".into() } else { String::new() },
            note: None, explanation: e, icon: None, delayed,
        });
    }
    if !services.is_empty() {
        let present: HashSet<String> = services.iter().map(|s| format!("svc:{}", s.name)).collect();
        let before = stored.len();
        stored.retain(|s| s.kind != "service" || present.contains(&s.id));
        store_dirty |= stored.len() != before;
    }

    // 4) Registro y accesos directos apagados con el método antiguo (borrado
    //    + copia). Si la app se volvió a registrar sola, se avisa.
    let mut keep: Vec<Stored> = Vec::new();
    for st in stored.iter() {
        match st.kind.as_str() {
            "registry" => {
                if let Some(e) = entries.iter_mut().find(|e| e.id == st.id) {
                    e.note = Some("Se volvió a añadir al inicio por su cuenta. Si lo apagas ahora, Arranque usa el método de Windows y ya no se deshará.".into());
                    store_dirty = true;
                    continue;
                }
                let kind = if st.hive == "HKLM" { SourceKind::RegistryMachine } else { SourceKind::RegistryUser };
                let subkey = if st.subkey.is_empty() { st.id.split(':').nth(2).unwrap_or("").to_string() } else { st.subkey.clone() };
                entries.push(Entry {
                    id: st.id.clone(), name: st.value_name.clone(), raw_name: st.value_name.clone(), kind,
                    key: st.value_name.clone(), hive: st.hive.clone(), subkey,
                    reg_type: if st.data_type.is_empty() { "REG_SZ".into() } else { st.data_type.clone() },
                    command: st.data.clone(), enabled: false, publisher: String::new(), note: None,
                    explanation: explain(&st.value_name, &st.data, false), icon: None, delayed: false,
                });
                keep.push(st.clone());
            }
            "startup" => {
                if entries.iter().any(|e| e.id == st.id) { store_dirty = true; continue; }
                let machine = st.original_path.to_ascii_lowercase().contains("programdata");
                let name = st.file_name.trim_end_matches(".lnk").to_string();
                entries.push(Entry {
                    id: st.id.clone(), name: name.clone(), raw_name: st.file_name.clone(),
                    kind: if machine { SourceKind::StartupFolderMachine } else { SourceKind::StartupFolderUser },
                    key: st.file_name.clone(), hive: if machine { "HKLM".into() } else { "HKCU".into() },
                    subkey: String::new(), reg_type: String::new(), command: st.command.clone(), enabled: false,
                    publisher: String::new(), note: None, explanation: explain(&name, &st.command, false),
                    icon: None, delayed: false,
                });
                keep.push(st.clone());
            }
            _ => keep.push(st.clone()),
        }
    }
    if store_dirty {
        let _ = save_store(&keep);
    }

    trace("base: reconciliado, leyendo nombres e iconos");
    fill_meta(&mut entries);
    sort_entries(&mut entries);
    trace(&format!("base: {} entradas", entries.len()));
    entries
}

/// Tareas programadas al iniciar (PowerShell + COM, unos segundos).
pub fn scan_tasks() -> Vec<Entry> {
    trace("tareas: inicio");
    let data: PsTasks = powershell(PS_TASKS).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for t in &data.tasks {
        let full = format!("{}{}", t.path, t.name);
        let id = format!("task:{full}");
        if !seen.insert(id.clone()) { continue; }
        let enabled = !t.state.eq_ignore_ascii_case("disabled");
        let is_ms = t.path.to_ascii_lowercase().starts_with("\\microsoft\\");
        // Las de Microsoft desactivadas de fábrica no se encienden: no se listan.
        if !enabled && is_ms { continue; }
        let mut e = explain(&t.name, &t.action, is_ms);
        if is_ms { e.third_party = false; e.protected = false; }
        entries.push(Entry {
            id, name: t.name.clone(), raw_name: full.clone(), kind: SourceKind::ScheduledTask,
            key: full, hive: String::new(), subkey: String::new(), reg_type: String::new(),
            command: t.action.clone(), enabled,
            publisher: if is_ms { "Microsoft Windows".into() } else { String::new() },
            note: None, explanation: e, icon: None, delayed: false,
        });
    }
    fill_meta(&mut entries);
    trace(&format!("tareas: {} entradas", entries.len()));
    entries
}

pub fn scan_all() -> Vec<Entry> {
    let (mut base, tasks) = std::thread::scope(|s| {
        let t = s.spawn(scan_tasks);
        let b = scan_base();
        (b, t.join().unwrap_or_default())
    });
    base.extend(tasks);
    sort_entries(&mut base);
    base
}

pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        b.enabled.cmp(&a.enabled)
            .then(a.kind.label().cmp(b.kind.label()))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// Nombre real, fabricante e icono de cada ejecutable (menos los de Windows).
fn fill_meta(entries: &mut [Entry]) {
    let mut cache: HashMap<String, (String, String, Option<Arc<IconRgba>>)> = HashMap::new();
    for e in entries.iter_mut() {
        let skip = e.explanation.protected || e.publisher == "Microsoft Windows";
        let path = if skip { None } else { e.exe_path() };
        let Some(path) = path else {
            if e.kind.is_app() { e.name = humanize(&e.name); }
            continue;
        };
        let key = path.to_string_lossy().to_lowercase();
        let (desc, company, icon) = cache
            .entry(key)
            .or_insert_with(|| {
                let (d, c) = native::version_strings(&path);
                let icon = native::icon_rgba(&path).map(|(w, h, rgba)| Arc::new(IconRgba { w, h, rgba }));
                (d, c, icon)
            })
            .clone();
        if e.publisher.is_empty() { e.publisher = company; }
        e.icon = icon;
        if e.kind.is_app() {
            // Si lo que arranca es un intérprete (python, cmd, powershell…), su
            // descripción no dice nada del programa real: se queda el nombre propio.
            let host = path.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let generic = matches!(host.as_str(),
                "python" | "pythonw" | "py" | "pyw" | "cmd" | "powershell" | "pwsh" | "wscript" | "cscript"
                | "rundll32" | "node" | "java" | "javaw" | "conhost" | "mshta" | "regsvr32" | "explorer");
            let d = desc.trim();
            e.name = if !generic && !d.is_empty() && d.chars().count() <= 48 { d.to_string() } else { humanize(&e.name) };
        }
    }
}

// ---------------------------------------------------------------- activar / desactivar
pub fn set_enabled(entry: &Entry, enable: bool) -> Result<String, String> {
    if entry.explanation.protected && !enable {
        return Err(format!("«{}» es un servicio central de Windows y Arranque no lo apaga.", entry.name));
    }
    match entry.kind {
        SourceKind::RegistryUser | SourceKind::RegistryMachine | SourceKind::StartupFolderUser | SourceKind::StartupFolderMachine => {
            set_startup_entry(entry, enable)
        }
        SourceKind::ScheduledTask => set_task(entry, enable),
        SourceKind::Service => set_service(entry, enable),
    }
}

#[cfg(windows)]
fn set_approval(hive: &str, sub: &str, name: &str, enable: bool) -> Result<(), String> {
    // 12 bytes: estado + 3 de relleno + FILETIME (cero), como el Administrador de tareas.
    let mut data = [0u8; 12];
    data[0] = if enable { 0x02 } else { 0x03 };
    reg_set_binary(hive, &format!("{APPROVED_BASE}\\{sub}"), name, &data)
}

#[cfg(windows)]
fn set_startup_entry(e: &Entry, enable: bool) -> Result<String, String> {
    let mut store = load_store();
    let legacy = store.iter().position(|s| s.id == e.id);

    if enable {
        // Apagado por una versión anterior: devolverlo a su sitio tal cual.
        if let Some(i) = legacy {
            let st = store[i].clone();
            if st.kind == "registry" {
                reg_set_string(&e.hive, &e.subkey, &e.key, &st.data, st.data_type == "REG_EXPAND_SZ")?;
            } else if st.kind == "startup" {
                let src = disabled_folder().join(&st.file_name);
                let dest_dir = if e.kind == SourceKind::StartupFolderMachine { common_startup() } else { user_startup() };
                std::fs::rename(&src, dest_dir.join(&st.file_name))
                    .map_err(|err| format!("No se pudo devolver el acceso directo a la carpeta de inicio: {err}"))?;
            }
            store.remove(i);
            save_store(&store)?;
        }
        if let Some(sub) = approval_sub(e.kind, &e.subkey) {
            set_approval(&e.hive, sub, &e.key, true)?;
        }
        return Ok(format!("«{}» vuelve a encenderse con Windows.", e.name));
    }

    match approval_sub(e.kind, &e.subkey) {
        Some(sub) => {
            set_approval(&e.hive, sub, &e.key, false)?;
            if let Some(i) = legacy {
                store.remove(i);
                save_store(&store)?;
            }
            Ok(format!("«{}» ya no se encenderá con Windows. Sigue instalado; puedes reactivarlo cuando quieras.", e.name))
        }
        None => {
            // RunOnce: se guarda una copia exacta y después se quita.
            store.retain(|s| s.id != e.id);
            store.push(Stored {
                id: e.id.clone(), kind: "registry".into(), hive: e.hive.clone(), subkey: e.subkey.clone(),
                value_name: e.key.clone(), data: e.command.clone(), data_type: e.reg_type.clone(),
                display_name: e.name.clone(), ..Default::default()
            });
            save_store(&store)?;
            if let Err(err) = reg_delete(&e.hive, &e.subkey, &e.key) {
                store.retain(|s| s.id != e.id);
                let _ = save_store(&store);
                return Err(err);
            }
            Ok(format!("«{}» ya no se ejecutará en el próximo inicio. Queda guardado para reactivarlo.", e.name))
        }
    }
}

#[cfg(not(windows))]
fn set_startup_entry(_e: &Entry, _enable: bool) -> Result<String, String> {
    Err("Solo funciona en Windows.".into())
}

fn run(prog: &str, args: &[&str]) -> Result<(), i32> {
    let out = cmd(prog).args(args).output().map_err(|_| -1)?;
    if out.status.success() { Ok(()) } else { Err(out.status.code().unwrap_or(-1)) }
}

fn set_task(e: &Entry, enable: bool) -> Result<String, String> {
    let flag = if enable { "/enable" } else { "/disable" };
    run("schtasks", &["/change", "/tn", &e.key, flag]).map_err(|code| {
        if e.kind.needs_admin() || code == 1 {
            format!("Windows no dejó cambiar la tarea «{}»: probablemente hace falta abrir Arranque como administrador.", e.name)
        } else {
            format!("Windows no dejó cambiar la tarea «{}» (código {code}).", e.name)
        }
    })?;
    Ok(if enable {
        format!("Tarea «{}» activada.", e.name)
    } else {
        format!("Tarea «{}» desactivada: ya no se ejecutará al iniciar.", e.name)
    })
}

fn set_service(e: &Entry, enable: bool) -> Result<String, String> {
    let denied = |code: i32| {
        if code == 5 {
            format!("Windows no dejó cambiar el servicio «{}»: hace falta abrir Arranque como administrador.", e.name)
        } else {
            format!("Windows no dejó cambiar el servicio «{}» (código {code}).", e.name)
        }
    };
    let mut store = load_store();
    if enable {
        let mode = store.iter().find(|s| s.id == e.id).map(|s| s.start_mode.clone()).unwrap_or_default();
        let arg = if mode == "delayed-auto" || e.delayed { "delayed-auto" } else { "auto" };
        run("sc", &["config", &e.key, "start=", arg]).map_err(denied)?;
        store.retain(|s| s.id != e.id);
        save_store(&store)?;
        Ok(format!("Servicio «{}» vuelve a arrancar con Windows.", e.name))
    } else {
        run("sc", &["config", &e.key, "start=", "disabled"]).map_err(denied)?;
        store.retain(|s| s.id != e.id);
        store.push(Stored {
            id: e.id.clone(), kind: "service".into(), service_name: e.key.clone(),
            start_mode: if e.delayed { "delayed-auto".into() } else { "auto".into() },
            command: e.command.clone(), display_name: e.name.clone(), ..Default::default()
        });
        save_store(&store).map_err(|err| format!("El servicio se desactivó, pero no se pudo guardar la copia: {err}"))?;
        Ok(format!("Servicio «{}» desactivado. Solo arrancará si algo lo pide expresamente.", e.name))
    }
}

/// Abre el Explorador con el ejecutable seleccionado (o su carpeta).
pub fn open_location(e: &Entry) {
    let target = e.exe_path().or_else(|| {
        if e.kind.is_app() && !e.kind.eq(&SourceKind::RegistryUser) && !e.kind.eq(&SourceKind::RegistryMachine) {
            let dir = if e.kind == SourceKind::StartupFolderMachine { common_startup() } else { user_startup() };
            Some(dir)
        } else {
            None
        }
    });
    let Some(p) = target else { return };
    let mut c = Command::new("explorer");
    #[cfg(windows)]
    {
        if p.is_file() {
            c.raw_arg(format!("/select,\"{}\"", p.display()));
        } else {
            c.arg(&p);
        }
    }
    let _ = c.spawn();
}
