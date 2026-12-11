# Arranque — qué se enciende con tu PC

Pequeño programa en Rust (egui, un solo `.exe`, sin instalar nada) que lista
**todas** las fuentes de inicio de Windows, las explica en español y permite
encender/apagar cada una con un interruptor.

## Qué lee

| Fuente | Dónde |
|---|---|
| Registro de tu usuario | `HKCU\...\CurrentVersion\Run` y `RunOnce` |
| Registro de todo el equipo | `HKLM\...\Run` (incl. `WOW6432Node`) |
| Carpetas de inicio | `%APPDATA%\...\Startup` y `%ProgramData%\...\Startup` (resuelve los `.lnk`) |
| Tareas programadas | Las que se disparan al iniciar sesión o al arrancar (las de Microsoft que vienen desactivadas de fábrica no se cuentan) |
| Servicios automáticos | `StartMode = Auto` (los de Windows están protegidos) |

## Qué hace al apagar algo

Nada se borra. Cada programa apagado se guarda en
`%LOCALAPPDATA%\Arranque\disabled.json` y puedes revertirlo desde la pestaña
**Desactivados**:

- **Registro**: se quita el valor de `Run` y se guarda su contenido exacto.
- **Carpeta de inicio**: el acceso directo se mueve a
  `%LOCALAPPDATA%\Arranque\startup-disabled\`.
- **Tarea programada**: `schtasks /change /disable`.
- **Servicio** (solo de terceros): `sc config start= disabled`.

Los servicios de Windows y los componentes de seguridad están marcados como
**protegidos** y no se pueden apagar desde la app. Para el registro del
equipo, los servicios y algunas tareas hace falta ser administrador: el
botón «Reiniciar como administrador» reabre la app elevada.

## Explicaciones e impacto

Cada entrada trae qué es, qué pasa si lo apagas, su impacto (bajo / medio /
alto) y una recomendación («Seguro desactivar», «Revisar», «Déjalo
activado»). Los programas conocidos (OneDrive, Teams, Steam, Docker, …)
están curados a mano; lo desconocido se dice tal cual («no identificado»)
en vez de inventar una descripción.

## Ligero, de verdad

- Un único ejecutable (~3,6 MB). Sin instalador, sin servicios, sin
  bandeja, sin red. Cerrada la ventana, el uso es cero.
- Solo lee el sistema al abrirse (una pasada por `reg`, `schtasks` vía una
  sola llamada a PowerShell, y `sc` bajo demanda al cambiar algo).
- DPI-aware (PerMonitorV2) para que se vea nítido al 150 % de escala.

## Privacidad y seguridad

- Sin red, sin cuentas, sin telemetría: nada sale de tu equipo.
- Lo único que se guarda al desactivar algo es `disabled.json` en
  `%LOCALAPPDATA%\Arranque\` (y los accesos directos movidos a su subcarpeta
  `startup-disabled\`), para poder revertirlo todo.
- Los servicios centrales de Windows están protegidos (apagarlos puede
  romper el sistema); todo lo demás es administrable —con confirmación si
  es de impacto alto o un servicio— desde los interruptores, o en lote con
  «Apagar ahora las seguras» en el Resumen. Nada se ejecuta elevado sin que lo pidas con
  el botón «Reiniciar como administrador» (UAC de Windows).

## Uso

```text
arranque.exe            Abre la ventana
arranque.exe --scan     Imprime todas las entradas en JSON y sale
arranque.exe --set <id> on|off
                        Enciende/apaga una entrada por su id (útil para scripts)
arranque.exe --version
```

## Compilar

```bash
cargo build --release
```

En Windows con el target GNU (`x86_64-pc-windows-gnu`) hace falta
`dlltool` en el PATH (p. ej. WinLibs/MinGW-w64 vía winget). Con el target
MSVC no hace falta nada extra.

## Estructura

- `src/main.rs` — interfaz egui (hoja blanca sobre marco tintado, tokens
  framed-sheet: un solo acento, sin sombras ni gradientes).
- `src/scan.rs` — lectura de las cinco fuentes, almacén `disabled.json` y
  operaciones de activar/desactivar.
- `src/catalog.rs` — explicaciones, impacto y recomendación por programa.

## Créditos

Hecho con **Muse Ember**.
