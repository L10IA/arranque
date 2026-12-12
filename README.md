<p align="center"><img src="arranque-logo.png" width="96" alt="Logo de Arranque"></p>

# Arranque — qué se enciende con tu PC

Programa pequeño en Rust (egui, un solo `.exe`, sin instalar nada) que lista
**todo** lo que arranca con Windows, lo explica en español y deja encender o
apagar cada cosa con un interruptor. Cada cambio se puede deshacer.

## Qué lee

| Fuente | Dónde |
|---|---|
| Registro de tu usuario | `HKCU\...\CurrentVersion\Run`, `RunOnce` y `WOW6432Node\...\Run` |
| Registro de todo el equipo | `HKLM\...\Run`, `RunOnce` y `WOW6432Node\...\Run` |
| Carpetas de inicio | `%APPDATA%\...\Startup` y `%ProgramData%\...\Startup` (resuelve los `.lnk`) |
| Estado de Windows | `Explorer\StartupApproved` (lo que apagaste en el Administrador de tareas aparece apagado aquí) |
| Tareas programadas | Las que se disparan al iniciar sesión o al arrancar |
| Servicios | Los automáticos (los centrales de Windows están protegidos) |

De cada programa muestra su **nombre real, fabricante e icono**, leídos del
propio ejecutable, en vez del nombre interno del registro
(«Google Chrome» en lugar de `GoogleChromeAutoLaunch_A2E8…`).

## Qué hace al apagar algo

Nada se desinstala ni se borra:

- **Registro `Run` y carpetas de inicio**: usa `StartupApproved`, el mismo
  mecanismo que el Administrador de tareas. El programa sigue registrado y
  Windows simplemente no lo lanza. Las apps que se vuelven a registrar solas
  (Edge, Teams…) no pueden deshacerlo.
- **`RunOnce`** (no admite `StartupApproved`): se guarda una copia exacta,
  con su tipo (`REG_SZ` o `REG_EXPAND_SZ`), en
  `%LOCALAPPDATA%\Arranque\disabled.json` y se quita.
- **Tareas programadas**: `schtasks /change /disable`.
- **Servicios de terceros**: `sc config start= disabled`, recordando si eran
  «automático» o «automático (retrasado)» para restaurarlos igual.

Tras cada cambio aparece un aviso con **Deshacer**. Lo apagado se ve en la
sección **Apagadas**, con «Volver a encender todas».

Los servicios centrales de Windows están protegidos. Lo de todo el equipo
(registro `HKLM`, servicios, muchas tareas de Windows) necesita permisos de
administrador: el botón «Abrir como administrador» reabre la app con el aviso
de Windows (UAC) y cierra la anterior.

## Explicaciones e impacto

Cada entrada dice qué es, qué pasa si la apagas, su impacto (bajo, medio o
alto) y una recomendación: «Seguro de apagar», «Revisar» o «Mejor dejarlo».
Los programas habituales (OneDrive, Teams, Steam, Docker…) están descritos a
mano; lo que no se reconoce se dice tal cual, sin inventar.

En el Resumen, «Revisar y apagar» muestra las entradas seguras para elegir
cuáles apagar de una vez.

## Ligero, de verdad

- Un único ejecutable de ~3,7 MB. Sin instalador, servicios, bandeja ni red.
- Registro, servicios, accesos directos, nombres e iconos se leen con la API
  de Windows directamente: la lista aparece en menos de medio segundo. Solo
  las tareas programadas usan una consulta de PowerShell, en segundo plano.
- Sin animaciones permanentes: en reposo no gasta CPU. Cerrada la ventana, no
  queda nada en ejecución.
- Nítido con cualquier escala de pantalla (DPI por monitor).

## Privacidad y seguridad

- Sin red, sin cuentas, sin telemetría: nada sale de tu equipo.
- Solo guarda `disabled.json` en `%LOCALAPPDATA%\Arranque\` para poder
  revertir lo que no admite `StartupApproved`.
- Más detalles en [SECURITY.md](SECURITY.md).

## Uso

```text
Arranque.exe                  abre la ventana
Arranque.exe --scan           imprime todas las entradas en JSON
Arranque.exe --set <id> on|off
Arranque.exe --version
```

Es una aplicación de ventana, así que desde PowerShell conviene encadenar la
salida para que espere al resultado: `.\Arranque.exe --scan | Out-File lista.json`.

Atajos: `Ctrl+F` buscar, `F5` volver a leer, `Esc` cerrar detalles o borrar la
búsqueda.

## Compilar

```bash
cargo build --release
```

Con el target GNU (`x86_64-pc-windows-gnu`) hace falta `dlltool` en el PATH
(por ejemplo WinLibs/MinGW-w64 con winget); `windres`, si está, incrusta el
icono en el `.exe`. Con el target MSVC no hace falta nada extra.

Para diagnosticar tiempos de lectura: `set ARRANQUE_LOG=ruta\registro.log`.

## Estructura

- `src/main.rs`: interfaz egui.
- `src/scan.rs`: inventario, almacén `disabled.json` y cambios.
- `src/native.rs`: lecturas nativas de Win32 (registro, servicios, `.lnk`,
  versión e iconos).
- `src/catalog.rs`: explicaciones, impacto y recomendación por programa.
- `arranque.ico`, `assets/icon-128.rgba`: icono de la app y de la ventana.

## Créditos

Hecho con **Muse Ember**.
