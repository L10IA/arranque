//! Explicaciones en español de lo que se enciende con Windows.
//! Nada de esto se inventa en tiempo de ejecución: es una tabla curada
//! para los programas habituales + heurísticas honestas («no identificado»)
//! para lo desconocido. La app nunca afirma saber más de lo que sabe.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Impact {
    Bajo,
    Medio,
    Alto,
}

impl Impact {
    pub fn label(self) -> &'static str {
        match self {
            Impact::Bajo => "Impacto bajo",
            Impact::Medio => "Impacto medio",
            Impact::Alto => "Impacto alto",
        }
    }
    pub fn rank(self) -> u8 {
        match self {
            Impact::Alto => 3,
            Impact::Medio => 2,
            Impact::Bajo => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Recommendation {
    /// Desactivarlo no quita ninguna función; la app sigue estando ahí.
    Seguro,
    /// Puedes, pero pierdes la comodidad/función automática.
    Revisar,
    /// Déjalo activado: es del sistema o seguridad.
    Dejar,
}

impl Recommendation {
    pub fn label(self) -> &'static str {
        match self {
            Recommendation::Seguro => "Seguro de apagar: no pierdes ninguna función",
            Recommendation::Revisar => "Revisar antes de apagar: puede que lo uses",
            Recommendation::Dejar => "Mejor dejarlo encendido",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Explanation {
    pub what: String,
    pub if_disabled: String,
    pub impact: Impact,
    pub recommendation: Recommendation,
    pub third_party: bool,
    pub protected: bool,
}

fn ex(what: &str, if_disabled: &str, impact: Impact, rec: Recommendation, third_party: bool, protected: bool) -> Explanation {
    Explanation {
        what: what.into(),
        if_disabled: if_disabled.into(),
        impact,
        recommendation: rec,
        third_party,
        protected,
    }
}

/// Extrae el nombre del ejecutable de un comando entrecomillado o no.
pub fn exe_name_of(command: &str) -> Option<String> {
    let c = command.trim();
    let path = if let Some(rest) = c.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest)
    } else {
        // Primer token, salvo que sea una ruta sin comillas con espacios:
        // buscamos un .exe/.bat/.com/.lnk conocido.
        let lower = c.to_lowercase();
        let mut end = c.len();
        for ext in [".exe", ".bat", ".cmd", ".com", ".lnk", ".msi"] {
            if let Some(pos) = lower.find(ext) {
                end = end.min(pos + ext.len());
            }
        }
        &c[..end]
    };
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path).trim();
    if name.is_empty() { None } else { Some(name.to_string()) }
}

pub fn explain(name: &str, command: &str, from_windows: bool) -> Explanation {
    let n = name.to_lowercase();
    let exe = exe_name_of(command).map(|e| e.to_lowercase()).unwrap_or_default();
    let hay = format!("{n} {exe} {command}").to_lowercase();
    let has = |s: &str| hay.contains(s);

    // --- Curado: programas reconocibles -------------------------------------
    if has("securityhealth") || has("windows security") || has("defender") {
        return ex("Icono de Seguridad de Windows en la bandeja. El antivirus sigue trabajando aunque quites el icono.",
            "Windows Defender sigue protegiendo; solo desaparece su icono de la bandeja.", Impact::Alto, Recommendation::Dejar, false, false);
    }
    if has("rtkauduservice") || has("realtek") && has("audio") || has("rtk") && has("service") {
        return ex("Utilidad de audio Realtek: atajos y ajustes de sonido de tu tarjeta.",
            "El sonido sigue funcionando, pero pierdes atajos y ajustes automáticos del panel Realtek.", Impact::Medio, Recommendation::Dejar, false, false);
    }
    if has("onedrive") {
        return ex("Sincroniza tus archivos con tu cuenta de Microsoft (Documentos, Escritorio, Fotos…).",
            "Deja de sincronizar al iniciar: los cambios se subirán la próxima vez que abras OneDrive. Nada se borra.", Impact::Medio, Recommendation::Revisar, true, false);
    }
    if has("ms-teams") || has("microsoft teams") || has("teams.exe") {
        return ex("Abre Microsoft Teams en segundo plano para que los mensajes lleguen al instante.",
            "Teams ya no se abrirá solo: cuando lo necesites tardará unos segundos más en arrancar. El chat sigue ahí.", Impact::Medio, Recommendation::Seguro, true, false);
    }
    if has("googledrivefs") || has("google drive") {
        return ex("Google Drive para escritorio: monta tu Drive como una unidad más de Windows.",
            "Tu Drive dejará de aparecer hasta que abras la app. Los archivos en la nube no se tocan.", Impact::Medio, Recommendation::Revisar, true, false);
    }
    if has("steam") {
        return ex("Cliente de Steam en modo silencioso: tienda, biblioteca y actualizaciones en segundo plano.",
            "Steam no se abrirá al encender. Tus juegos no se ven afectados; ábrelo cuando vayas a jugar.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("epicgameslauncher") || has("epic games") {
        return ex("Lanzador de Epic Games: comprueba juegos y actualizaciones al arrancar.",
            "No se abrirá solo. Los juegos seguirán instalados y se actualizarán cuando abras Epic.", Impact::Medio, Recommendation::Seguro, true, false);
    }
    if has("docker desktop") || has("docker") {
        return ex("Docker Desktop: arranca el motor de contenedores para desarrollar y probar software.",
            "No habrá contenedores hasta que abras Docker (tarda en arrancar). Solo importa si programas con contenedores a diario.", Impact::Alto, Recommendation::Revisar, true, false);
    }
    if has("figma_agent") || has("figma agent") {
        return ex("Agente local de Figma: permite ver previsualizaciones desde el navegador sin instalar nada más.",
            "Figma web seguirá funcionando; solo pierdes la previsualización local automática.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("filmora") {
        return ex("Bandeja de Wondershare Filmora: avisos y ayuda del editor de vídeo al iniciar.",
            "Filmora funcionará igual; solo deja de abrir su ayudante en segundo plano.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("geminiapplauncher") || has("gemini") && has("launcher") {
        return ex("Lanzador de la app de Gemini de Google para que responda al instante.",
            "Gemini seguirá disponible en el navegador o abriendo la app; deja de vivir en segundo plano.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("unigetui") || has("wingetui") {
        return ex("UniGetUI (antes WingetUI): gestor de paquetes. Su modo daemon vigila actualizaciones de tus programas.",
            "Deja de revisar actualizaciones al inicio. Puedes abrir UniGetUI cuando quieras actualizar todo de golpe.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("canva") {
        return ex("Agente de Canva: comprueba en segundo plano si la app de diseño tiene novedades.",
            "Canva se abrirá normal cuando lo uses. Nada de tus diseños cambia.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("tailscale") {
        return ex("Tailscale: tu red privada (VPN) entre tus dispositivos, activa desde el primer minuto.",
            "Al encender no tendrás túnel hasta abrirlo. Si trabajas con otros equipos por Tailscale, déjalo.", Impact::Medio, Recommendation::Revisar, true, false);
    }
    if has("chrome") && (has("autolaunch") || has("startup")) {
        return ex("Chrome se pre-carga al iniciar sesión para abrirse antes la primera vez.",
            "Chrome tardará un poco más la primera vez tras encender. Nada más cambia.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("msedge") && (has("autolaunch") || has("session-start") || has("startup")) {
        return ex("Edge se pre-carga al iniciar sesión para abrirse antes la primera vez.",
            "Edge tardará un poco más la primera vez tras encender. Tus pestañas y favoritos no cambian.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("googleupdate") || has("updater.exe") && has("google") {
        return ex("Actualizador de Google: busca versiones nuevas de Chrome y otras apps de Google.",
            "Las apps se actualizarán la próxima vez que las abras o cuando salte su propio aviso. Seguro desactivar.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("office") && (has("update") || has("click-to-run")) {
        return ex("Actualizaciones de Microsoft Office en segundo plano.",
            "Office se actualizará cuando lo abras. Puede tardar un poco más la primera vez.", Impact::Bajo, Recommendation::Seguro, false, false);
    }

    // --- Componentes de Windows -----------------------------------------------
    // Los servicios centrales los marca como protegidos `scan.rs`; aquí solo
    // se describe. Las tareas de Windows se pueden apagar con confirmación.
    if from_windows && !hay.contains("program files") && !hay.contains("appdata") {
        return ex("Componente de Windows: forma parte del sistema y funciona aunque no abras nada.",
            "Puede quitar funciones del sistema (actualizaciones, diagnósticos, sincronización). Apágalo solo si sabes para qué sirve; siempre puedes volver a encenderlo.", Impact::Alto, Recommendation::Dejar, false, false);
    }

    // --- Heurísticas honestas para lo desconocido ----------------------------
    if has("updat") || has("updater") {
        return ex("Parece un actualizador: busca versiones nuevas de su programa en segundo plano.",
            "El programa se actualizará cuando lo abras o te avise. No afecta a su uso diario.", Impact::Bajo, Recommendation::Seguro, true, false);
    }
    if has("tray") || has("agent") || has("daemon") || has("helper") || has("background") {
        return ex("Ayudante en segundo plano de una aplicación: vive en la bandeja y hace tareas pequeñas sin abrir la ventana.",
            "La aplicación principal seguirá funcionando al abrirla; solo pierdes ese ayudante automático.", Impact::Bajo, Recommendation::Revisar, true, false);
    }
    if has("sync") || has("drive") || has("dropbox") || has("backup") {
        return ex("Parece una herramienta de sincronización o copia de seguridad.",
            "Los archivos dejarán de sincronizarse solos al iniciar sesión. Se reanuda al abrir el programa.", Impact::Medio, Recommendation::Revisar, true, false);
    }
    if has("antivirus") || has("security") || has("defender") || has("firewall") {
        return ex("Componente de seguridad.",
            "Desactivarlo puede dejar huecos de protección. Déjalo activado.", Impact::Alto, Recommendation::Dejar, true, false);
    }
    if has("appdata\\local\\programs") || has("appdata\\local") {
        return ex("Programa instalado solo para tu usuario (en AppData). No está identificado en la guía de Arranque.",
            "Lo más probable es que solo pierdas su inicio automático: el programa seguirá instalado y podrás abrirlo a mano. Si al día siguiente notas que falta algo (un atajo, una sincronización), vuelve a activarlo aquí.", Impact::Medio, Recommendation::Revisar, true, false);
    }
    ex("Arranque no lo identifica de forma segura. Se muestra tal cual lo ha registrado Windows, sin inventar una descripción.",
        "Desactívalo solo si reconoces el programa por su ruta o su comando. Arranque guarda una copia y puedes volver a activarlo cuando quieras.", Impact::Medio, Recommendation::Revisar, true, false)
}
