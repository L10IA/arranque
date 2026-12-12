# Seguridad

Arranque es una app de escritorio local: no tiene red, cuentas, telemetría
ni servidor. Todo lo que lee se queda en tu equipo. Lo único que escribe en
disco es `%LOCALAPPDATA%\Arranque\disabled.json`, con la copia de lo que no
admite `StartupApproved` (valores de `RunOnce`, servicios apagados y
entradas apagadas por versiones anteriores), para poder revertirlo.

## Decisiones de diseño

- **Cambios reversibles y nativos de Windows.** Las entradas de `Run` y de
  las carpetas de inicio se apagan con `StartupApproved` (como el
  Administrador de tareas): no se borra ningún valor ni archivo.
- **Sin elevación implícita.** La app se ejecuta con los permisos del
  usuario. «Abrir como administrador» lanza una instancia nueva con
  `ShellExecuteW("runas")`, es decir, con el aviso de UAC de Windows.
- **Protecciones.** Los servicios centrales de Windows no se pueden apagar.
  Apagar un servicio, una tarea de Windows o algo de impacto alto pide
  confirmación; el apagado en lote muestra la lista y deja desmarcar.
- **Sin inyección de comandos.** El registro se escribe con la API Win32
  (`RegSetKeyValueW`), sin pasar datos por la línea de comandos. `schtasks` y
  `sc` se lanzan sin shell, con argumentos separados. El único script de
  PowerShell (lectura de tareas) es una constante del programa y no recibe
  datos del usuario.
- **Procesos sin ventana.** Los procesos auxiliares se crean con
  `CREATE_NO_WINDOW`.
- **Almacén robusto.** `disabled.json` solo se actualiza después de que el
  cambio se aplique, y se escribe de forma atómica (temporal + renombrado).
  Si un cambio falla (por ejemplo, por falta de permisos), no queda ningún
  registro a medias.
- **Código `unsafe` acotado.** Las llamadas a Win32 están en `src/native.rs`
  y en el módulo `win` de `src/scan.rs`: búferes con tamaño comprobado,
  lecturas del formato `.lnk` con límites verificados y liberación de cada
  manejador (`RegCloseKey`, `CloseServiceHandle`, `DestroyIcon`,
  `DeleteObject`).

## Dependencias

Solo `eframe`/`egui` y `serde`/`serde_json`, fijadas en `Cargo.lock`. El
repositorio tiene activadas las alertas y actualizaciones de seguridad de
Dependabot y el escaneo de secretos con protección al subir.

## Reportar un problema

Abre un aviso privado en *Security → Advisories* del repositorio, o un issue
si no revela nada explotable.
