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
| `spectrifex status [--json]` | Ejemplo: dice que la app funciona y cuánto tardó |
| `spectrifex help` | La ayuda |

## Arquitectura

Ver `ARCHITECTURE.md`.
