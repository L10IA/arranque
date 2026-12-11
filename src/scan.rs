//! Lectura de TODAS las fuentes de inicio de Windows y escritura segura
//! (registro, carpeta de inicio, tareas programadas y servicios).
//! Nunca borra nada: lo desactivado se guarda en
//! %LOCALAPPDATA%\Arranque\disabled.json y se puede revertir.

use crate::catalog::{explain, Explanation, Impact};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
            SourceKind::RegistryUser => "Registro · tu usuario",
            SourceKind::RegistryMachine => "Registro · todo el equipo",
            SourceKind::StartupFolderUser => "Carpeta de inicio · tu usuario",
            SourceKind::StartupFolderMachine => "Carpeta de inicio · todo el equipo",
            SourceKind::ScheduledTask => "Tarea programada",
            SourceKind::Service => "Servicio automático",
        }
    }
    pub fn is_app(self) -> bool {
        !matches!(self, SourceKind::ScheduledTask | SourceKind::Service)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub kind: SourceKind,
    /// Clave de reversión: nombre del valor / archivo / tarea / servicio.
    pub key: String,
    pub hive: String,
    pub command: String,
    pub enabled: bool,
    pub explanation: Explanation,
}

impl Entry {
    pub fn impact(&self) -> Impact { self.explanation.impact }
    pub fn third_party(&self) -> bool { self.explanation.third_party }
    pub fn safe_to_disable(&self) -> bool {
        crate::catalog::Recommendation::Seguro == self.explanation.recommendation && !self.explanation.protected
    }
}

// ---------------------------------------------------------------- almacén
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stored {
    pub id: String,
    pub kind: String, // registry | startup | service
    #[serde(default)]
    pub hive: String,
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
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Arranque")
}
fn store_path() -> PathBuf { store_dir().join("disabled.json") }

pub fn load_store() -> Vec<Stored> {
    let p = store_path();
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
pub fn save_store(v: &[Stored]) -> std::io::Result<()> {
    std::fs::create_dir_all(store_dir())?;
    let disabled_dir = store_dir().join("startup-disabled");
    std::fs::create_dir_all(&disabled_dir)?;
    std::fs::write(store_path(), serde_json::to_string_pretty(v).unwrap())
}

// ---------------------------------------------------------------- utilidades
fn run_output(prog: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(prog).args(args).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() {
        Ok(text)
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() { text.trim().to_string() } else { err })
    }
}

pub fn is_admin() -> bool {
    // El SID de administradores aparece también en procesos sin elevar
    // (como «deny only» / «Grupo usado solo para denegar», en la línea
    // siguiente a la del SID); solo cuenta si el grupo está habilitado.
    Command::new("whoami")
        .args(["/groups"])
        .output()
        .map(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            let lines: Vec<&str> = s.lines().collect();
            for (i, l) in lines.iter().enumerate() {
                if l.contains("S-1-5-32-544") {
                    let attrs = lines.get(i + 1).copied().unwrap_or("");
                    let both = format!("{l} {attrs}");
                    let enabled = both.contains("Enabled group") || both.contains("Grupo habilitado");
                    let denied = both.contains("deny only") || both.contains("solo para denegar");
                    return enabled && !denied;
                }
            }
            false
        })
        .unwrap_or(false)
}

pub fn store_root() -> PathBuf { store_dir() }
pub fn disabled_folder() -> PathBuf { store_dir().join("startup-disabled") }
pub fn user_startup() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default())
        .join("Microsoft\\Windows\\Start Menu\\Programs\\Startup")
}
pub fn common_startup() -> PathBuf {
    PathBuf::from(std::env::var("ProgramData").unwrap_or_default())
        .join("Microsoft\\Windows\\Start Menu\\Programs\\Startup")
}

// ---------------------------------------------------------------- escaneo
struct PsData {
    shortcuts: Vec<PsShortcut>,
    tasks: Vec<PsTask>,
    services: Vec<PsService>,
}
#[derive(Deserialize)]
struct PsShortcut { name: String, full: String, target: String, folder_kind: String }
#[derive(Deserialize)]
struct PsTask { path: String, name: String, state: String, action: String }
#[derive(Deserialize)]
struct PsService { name: String, display: String, pathname: String, startmode: String, state: String }

const PS_SCRIPT: &str = r#"
$ErrorActionPreference='SilentlyContinue'
$ws = New-Object -ComObject WScript.Shell
function Shortcuts($dir,$kind){
  if(Test-Path $dir){
    Get-ChildItem -LiteralPath $dir -File | ForEach-Object {
      $target=''; $extra=''
      if($_.Extension -eq '.lnk'){ $s=$ws.CreateShortcut($_.FullName); $target=$s.TargetPath; $extra=$s.Arguments }
      [pscustomobject]@{ name=$_.Name; full=$_.FullName; target=($target+' '+$extra).Trim(); folder_kind=$kind }
    }
  }
}
$u = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Startup'
$c = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs\Startup'
$shortcuts = @(); $shortcuts += @(Shortcuts $u 'user'); $shortcuts += @(Shortcuts $c 'common')
$tasks = Get-ScheduledTask | Where-Object {
  $t=$_.Triggers | Where-Object { $_.CimClass.CimClassName -match 'Logon|Boot' }
  $t
} | ForEach-Object {
  $a = ($_.Actions | ForEach-Object { ($_.Execute+' '+$_.Arguments).Trim() }) -join '; '
  [pscustomobject]@{ path=$_.TaskPath; name=$_.TaskName; state="$($_.State)"; action=$a }
}
$services = Get-CimInstance Win32_Service -Filter "StartMode='Auto'" | ForEach-Object {
  [pscustomobject]@{ name=$_.Name; display=$_.DisplayName; pathname=$_.PathName; startmode=$_.StartMode; state=$_.State }
}
[pscustomobject]@{ shortcuts=@($shortcuts); tasks=@($tasks); services=@($services) } | ConvertTo-Json -Compress -Depth 4
"#;

fn ps_scan() -> PsData {
    let empty = PsData { shortcuts: vec![], tasks: vec![], services: vec![] };
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", PS_SCRIPT])
        .output();
    let out = match out { Ok(o) => o, Err(_) => return empty };
    let text = String::from_utf8_lossy(&out.stdout);
    let v: serde_json::Value = match serde_json::from_str(text.trim()) { Ok(v) => v, Err(_) => return empty };
    let get = |k: &str| v.get(k).cloned().unwrap_or(serde_json::Value::Null);
    PsData {
        shortcuts: serde_json::from_value(get("shortcuts")).unwrap_or_default(),
        tasks: serde_json::from_value(get("tasks")).unwrap_or_default(),
        services: serde_json::from_value(get("services")).unwrap_or_default(),
    }
}

fn parse_reg_query(hive_label: &str, out: &str) -> Vec<(String, String, String)> {
    // Devuelve (nombreDelValor, tipo, datos)
    let mut rows = Vec::new();
    for line in out.lines() {
        let line = line.trim_end();
        if !line.starts_with("    ") { continue; }
        let mut found: Option<(usize, &str, usize)> = None;
        for t in ["REG_EXPAND_SZ", "REG_SZ"] {
            if let Some(pos) = line.find(t) {
                if found.map_or(true, |(p, _, _)| pos < p) {
                    found = Some((pos, t, pos + t.len()));
                }
            }
        }
        if let Some((pos, ty, end)) = found {
            let name = line[..pos].trim().to_string();
            if name.is_empty() || name == "(predeterminado)" || name == "(Default)" { continue; }
            let data = line[end..].trim().to_string();
            rows.push((name, ty.to_string(), data));
            let _ = hive_label;
        }
    }
    rows
}

pub fn scan_all() -> Vec<Entry> {
    let stored = load_store();
    let mut entries: Vec<Entry> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    // 1) Registro Run (todos los hives habituales)
    let reg_keys: [(&str, SourceKind, &str); 6] = [
        ("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", SourceKind::RegistryUser, "HKCU"),
        ("HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", SourceKind::RegistryMachine, "HKLM"),
        ("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce", SourceKind::RegistryUser, "HKCU"),
        ("HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce", SourceKind::RegistryMachine, "HKLM"),
        ("HKLM\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run", SourceKind::RegistryMachine, "HKLM"),
        ("HKCU\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run", SourceKind::RegistryUser, "HKCU"),
    ];
    for (key, kind, hive) in reg_keys {
        if let Ok(out) = run_output("reg", &["query", key]) {
            for (name, _ty, data) in parse_reg_query(key, &out) {
                let subkey = key.split_once('\\').map(|(_, rest)| rest).unwrap_or(key);
                let id = format!("reg:{hive}:{subkey}:{name}");
                if !seen.insert(id.clone()) { continue; }
                let from_win = data.to_lowercase().contains("\\windows\\");
                entries.push(Entry {
                    id, name: name.clone(), kind, key: name.clone(), hive: hive.into(),
                    command: data.clone(), enabled: true,
                    explanation: explain(&name, &data, from_win),
                });
            }
        }
    }

    // 2) PowerShell: accesos directos, tareas y servicios en una sola pasada
    let ps = ps_scan();
    for s in &ps.shortcuts {
        let kind = if s.folder_kind == "common" { SourceKind::StartupFolderMachine } else { SourceKind::StartupFolderUser };
        let id = format!("startup:{}:{}", s.folder_kind, s.name);
        if !seen.insert(id.clone()) { continue; }
        let display = s.name.trim_end_matches(".lnk").to_string();
        let cmd = if s.target.is_empty() { s.full.clone() } else { s.target.clone() };
        entries.push(Entry {
            id, name: display.clone(), kind, key: s.name.clone(), hive: s.folder_kind.clone(),
            command: cmd.clone(), enabled: true,
            explanation: explain(&display, &cmd, false),
        });
    }
    for t in &ps.tasks {
        let full = if t.path.ends_with('\\') { format!("{}{}", t.path, t.name) } else { format!("{}\\{}", t.path, t.name) };
        let id = format!("task:{full}");
        if !seen.insert(id.clone()) { continue; }
        let enabled = !t.state.eq_ignore_ascii_case("disabled");
        let is_ms = t.path.to_lowercase().contains("\\microsoft\\");
        // Las tareas de Microsoft que ya vienen desactivadas de fábrica no se
        // encienden con Windows: no las contamos ni en «Desactivados».
        if !enabled && is_ms { continue; }
        let mut e = explain(&t.name, &t.action, is_ms);
        if is_ms { e.third_party = false; e.protected = false; } // Administrables con confirmación (impacto alto), no bloqueadas.
        let _ = &e;
        entries.push(Entry {
            id, name: t.name.clone(), kind: SourceKind::ScheduledTask,
            key: full, hive: String::new(), command: t.action.clone(),
            enabled, explanation: e,
        });
    }
    for s in &ps.services {
        let id = format!("svc:{}", s.name);
        if !seen.insert(id.clone()) { continue; }
        let from_win = s.pathname.to_lowercase().contains("c:\\windows");
        let mut e = explain(&s.display, &s.pathname, from_win);
        if from_win { e.third_party = false; e.protected = true; e.recommendation = crate::catalog::Recommendation::Dejar; }
        entries.push(Entry {
            id, name: s.display.clone(), kind: SourceKind::Service,
            key: s.name.clone(), hive: String::new(), command: s.pathname.clone(),
            enabled: true, explanation: e,
        });
    }

    // 3) Lo desactivado por Arranque que ya no aparece en su fuente (registro/folder/servicio)
    for st in &stored {
        match st.kind.as_str() {
            "registry" => {
                let id = format!("reg:{}:{}:{}", st.hive, reg_full_key(&st.hive, &st.id), st.value_name);
                if seen.contains(&id) { continue; }
                // id guardado tal cual si no encaja el reconstruido:
                if seen.contains(&st.id) { continue; }
                let kind = if st.hive == "HKLM" { SourceKind::RegistryMachine } else { SourceKind::RegistryUser };
                let name = st.value_name.clone();
                entries.push(Entry {
                    id: st.id.clone(), name: name.clone(), kind, key: name.clone(), hive: st.hive.clone(),
                    command: st.data.clone(), enabled: false,
                    explanation: explain(&name, &st.data, false),
                });
            }
            "startup" => {
                if seen.contains(&st.id) { continue; }
                let kind = if st.original_path.contains("ProgramData") { SourceKind::StartupFolderMachine } else { SourceKind::StartupFolderUser };
                let name = st.file_name.trim_end_matches(".lnk").to_string();
                entries.push(Entry {
                    id: st.id.clone(), name: name.clone(), kind, key: st.file_name.clone(),
                    hive: String::new(), command: st.command.clone(), enabled: false,
                    explanation: explain(&name, &st.command, false),
                });
            }
            "service" => {
                if seen.contains(&st.id) { continue; }
                entries.push(Entry {
                    id: st.id.clone(), name: if st.display_name.is_empty() { st.service_name.clone() } else { st.display_name.clone() },
                    kind: SourceKind::Service, key: st.service_name.clone(), hive: String::new(),
                    command: st.command.clone(), enabled: false,
                    explanation: explain(&st.service_name, &st.command, false),
                });
            }
            _ => {}
        }
    }

    entries.sort_by(|a, b| {
        b.enabled.cmp(&a.enabled)
            .then(a.kind.label().cmp(b.kind.label()))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries
}

fn reg_full_key(hive: &str, id: &str) -> String {
    // El id guardado lleva la subclave completa; aquí solo se usa para comparar.
    let _ = hive;
    id.split(':').nth(2).unwrap_or("").to_string()
}

// ---------------------------------------------------------------- activar / desactivar
pub fn set_enabled(entry: &Entry, enable: bool) -> Result<String, String> {
    match entry.kind {
        SourceKind::RegistryUser | SourceKind::RegistryMachine => set_registry(entry, enable),
        SourceKind::StartupFolderUser | SourceKind::StartupFolderMachine => set_startup(entry, enable),
        SourceKind::ScheduledTask => set_task(entry, enable),
        SourceKind::Service => set_service(entry, enable),
    }
}

fn set_registry(entry: &Entry, enable: bool) -> Result<String, String> {
    let subkey_from_id = entry.id.split(':').nth(2).unwrap_or("").to_string();
    let subkey = if subkey_from_id.contains("CurrentVersion") {
        subkey_from_id
    } else if entry.id.contains("RunOnce") {
        "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce".to_string()
    } else {
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run".to_string()
    };
    let full = format!("{}\\{}", entry.hive, subkey);
    let mut store = load_store();
    store.retain(|s| s.id != entry.id);
    if enable {
        run_output("reg", &["add", &full, "/v", &entry.key, "/t", "REG_SZ", "/d", &entry.command, "/f"])?;
        save_store(&store).map_err(|e| e.to_string())?;
        Ok(format!("«{}» vuelve a encenderse con Windows.", entry.name))
    } else {
        let rec = Stored {
            id: entry.id.clone(), kind: "registry".into(), hive: entry.hive.clone(),
            value_name: entry.key.clone(), data: entry.command.clone(), data_type: "REG_SZ".into(),
            display_name: entry.name.clone(), ..Default::default()
        };
        store.push(rec);
        save_store(&store).map_err(|e| e.to_string())?;
        run_output("reg", &["delete", &full, "/v", &entry.key, "/f"])
            .map_err(|e| format!("No se pudo quitar de {full}. {e}"))?;
        Ok(format!("«{}» ya no se encenderá con Windows. Queda guardado y puedes reactivarlo aquí.", entry.name))
    }
}

fn set_startup(entry: &Entry, enable: bool) -> Result<String, String> {
    let mut store = load_store();
    store.retain(|s| s.id != entry.id);
    if enable {
        let dest_dir = if entry.kind == SourceKind::StartupFolderMachine { common_startup() } else { user_startup() };
        let src = disabled_folder().join(&entry.key);
        if !src.exists() {
            // Buscar en el almacén por si el nombre difiere
            return Err(format!("No encuentro el archivo desactivado de «{}» en {}. Puede que ya exista en la carpeta de inicio.", entry.name, disabled_folder().display()));
        }
        std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
        std::fs::rename(&src, dest_dir.join(&entry.key)).map_err(|e| format!("No se pudo mover a la carpeta de inicio: {e}"))?;
        save_store(&store).map_err(|e| e.to_string())?;
        Ok(format!("«{}» vuelve a la carpeta de inicio.", entry.name))
    } else {
        let src_dir = if entry.kind == SourceKind::StartupFolderMachine { common_startup() } else { user_startup() };
        let src = src_dir.join(&entry.key);
        if !src.exists() { return Err(format!("No está en la carpeta de inicio: {}", src.display())); }
        std::fs::create_dir_all(disabled_folder()).map_err(|e| e.to_string())?;
        let rec = Stored {
            id: entry.id.clone(), kind: "startup".into(),
            original_path: src_dir.to_string_lossy().to_string(),
            file_name: entry.key.clone(), command: entry.command.clone(),
            display_name: entry.name.clone(), ..Default::default()
        };
        store.push(rec);
        save_store(&store).map_err(|e| e.to_string())?;
        std::fs::rename(&src, disabled_folder().join(&entry.key))
            .map_err(|e| format!("No se pudo mover el acceso directo: {e}"))?;
        Ok(format!("«{}» sale de la carpeta de inicio (guardado en el almacén de Arranque).", entry.name))
    }
}

fn set_task(entry: &Entry, enable: bool) -> Result<String, String> {
    let flag = if enable { "/enable" } else { "/disable" };
    run_output("schtasks", &["/change", "/tn", &entry.key, flag])
        .map_err(|e| format!("Windows no permitió cambiar la tarea. {e}"))?;
    Ok(if enable {
        format!("Tarea «{}» activada.", entry.name)
    } else {
        format!("Tarea «{}» desactivada: ya no se ejecutará al iniciar sesión.", entry.name)
    })
}

fn set_service(entry: &Entry, enable: bool) -> Result<String, String> {
    let mut store = load_store();
    store.retain(|s| s.id != entry.id);
    if enable {
        run_output("sc", &["config", &entry.key, "start=", "auto"])
            .map_err(|e| format!("Windows no permitió cambiar el servicio. {e}"))?;
        save_store(&store).map_err(|e| e.to_string())?;
        Ok(format!("Servicio «{}» vuelve a automático.", entry.name))
    } else {
        let rec = Stored {
            id: entry.id.clone(), kind: "service".into(), service_name: entry.key.clone(),
            start_mode: "auto".into(), command: entry.command.clone(),
            display_name: entry.name.clone(), ..Default::default()
        };
        store.push(rec);
        save_store(&store).map_err(|e| e.to_string())?;
        // sc exige «start= disabled» (espacio tras el igual)
        run_output("sc", &["config", &entry.key, "start=", "disabled"])
            .map_err(|e| format!("Windows no permitió cambiar el servicio. {e}"))?;
        Ok(format!("Servicio «{}» desactivado. Arrancará solo si algo lo pide expresamente.", entry.name))
    }
}

pub fn relaunch_as_admin() {
    let exe = std::env::current_exe().unwrap_or_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg_str = args.join(" ");
    let ps = format!(
        "Start-Process -FilePath '{}' -ArgumentList '{}' -Verb RunAs",
        exe.to_string_lossy().replace('\'', "''"),
        arg_str.replace('\'', "''")
    );
    let _ = Command::new("powershell").args(["-NoProfile", "-Command", &ps]).spawn();
}

pub fn open_location(path: &str) {
    // Si es una ruta a un .exe/.lnk, selecciónala en el Explorador.
    let p = Path::new(path.trim_matches('"'));
    if p.exists() {
        let _ = Command::new("explorer").arg(format!("/select,{}", p.display())).spawn();
    } else {
        let _ = Command::new("explorer").arg(path.trim_matches('"')).spawn();
    }
}
