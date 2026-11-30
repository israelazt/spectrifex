# Spectrifex

El reproductor de vídeo de la familia Fexarium

## Compilar y ejecutar

La primera vez, `powershell -File tools/get_ffmpeg.ps1` descarga FFmpeg en `vendor/` (la compilación fijada en `tools/ffmpeg.lock`; ver `THIRD_PARTY.md`).

```
cargo build --release
target\release\spectrifex.exe help
```

Antes de cada commit: `powershell -File tools/check.ps1` (formato, clippy sin avisos y tests, guardas incluidas). `tools/ship.ps1 -Message "..."` hace el commit y el push solo si todo está en verde. Para contribuir, lee `CONTRIBUTING.md`.

## Órdenes

| Orden | Hace |
|---|---|
| `spectrifex probe <archivo> [--json]` | Escribe las pistas de un archivo (el motor aún no está) |
| `spectrifex --version` | La versión |
| `spectrifex help` | La ayuda |

## Instalar

Con el CLI de Fexarium, **cuando exista**:

```
fexarium install spectrifex
```

Mientras tanto, desde la página de [Releases](https://github.com/israelazt/spectrifex/releases): descarga `spectrifex-<versión>-windows-x86_64.zip`, comprueba su hash con el archivo `.sha256` (`Get-FileHash <zip>`) y descomprímelo en la carpeta que quieras. No hay instalador ni se escribe en el registro. Para desinstalar, se borra esa carpeta; los ajustes y el log van en `%LOCALAPPDATA%\Fexarium\Spectrifex\`. Las primeras versiones solo traen `--version`: todavía no reproducen vídeo.

Para armar el zip en local: `powershell -File tools/package.ps1` y `powershell -File tools/check_install.ps1 -SkipProbe`.

## Arquitectura

Ver `ARCHITECTURE.md`.
