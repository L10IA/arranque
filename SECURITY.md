# Seguridad

Arranque es una app de escritorio local: no tiene red, cuentas, telemetría
ni servidor. Todo lo que lee (registro, carpetas de inicio, tareas y
servicios) se queda en tu equipo, y todo lo que guarda al desactivar algo
vive en `%LOCALAPPDATA%\Arranque\disabled.json` (+ la carpeta
`startup-disabled\` para accesos directos), para poder revertirlo.

Notas de diseño relevantes:

- Los cambios del sistema exigen los permisos normales de Windows; la app
  no eleva privilegios por sí misma (el botón «Reiniciar como
  administrador» abre una instancia nueva y elevada, con UAC).
- Los servicios centrales de Windows están marcados «protegidos» y la app
  no permite desactivarlos. Todo lo demás —incluidos servicios de terceros,
  tareas de Microsoft y entradas del registro— es administrable, con
  confirmación previa si es de impacto alto o un servicio.
- Desactivar un servicio o algo de impacto alto pide confirmación previa.
- Los comandos a `reg`/`schtasks`/`sc` se lanzan sin shell (argumentos
  separados), nunca concatenados en una cadena de shell.

## Reportar un problema

Si encuentras un fallo de seguridad, abre un aviso en GitHub Security
Advisories del repositorio (o un issue si no revela nada explotable).
Dependencias: solo `eframe`/`egui` y `serde`; se recomienda activar
Dependabot en GitHub para vigilar avisos de RustSec.
