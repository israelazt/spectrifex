# Arquitectura de Spectrifex

Creada el 2026-11-29 con la arquitectura Fexarium (la de Luminifex/dockview y Purifex): núcleo puro y probable, el sistema detrás de puertos, el binario solo conecta, y el compilador y unas guardas impiden romper las reglas.

## Los crates

| Crate | Es | Contiene | No puede |
|---|---|---|---|
| `spectrifex-domain` | El **qué** | Datos y reglas puras, los textos, los informes (`to_text`, `to_json`), los **puertos** (traits) y el log | Windows, disco, red, hilos, reloj |
| `spectrifex-platform` | El **cómo** en Windows | Adaptadores que implementan los puertos. Lo que decodifica bytes del sistema es código portable con tests | Conocer la app |
| `spectrifex-ffmpeg-sys` | La API de FFmpeg en bruto | `bindings.rs`, generado con `tools/gen_bindings.ps1` y subido, así compilar no necesita clang | Nadie más que `spectrifex-platform` puede depender de él. Las guardas no le aplican a `bindings.rs` el límite de líneas ni la regla de `unsafe` |
| `spectrifex-app` | El **cuándo** | Los servicios y las órdenes (`Command`), solo contra puertos; se prueban con dobles | Windows, la plataforma |
| `spectrifex` (binario) | La **raíz de composición** | Crea los adaptadores reales, se los da a `app`, imprime o dibuja | Lógica |

```
              spectrifex (binario)
              /        |       \
   spectrifex-app         |   spectrifex-platform
              \        |       /
              spectrifex-domain
```

Las flechas solo van hacia abajo. `app` y `platform` no se ven entre sí.

## Reglas

1. Lo que toca hardware, disco, red, reloj o ventana va detrás de un puerto de `domain`, con un nombre por lo que se necesita (`Clock`), no por cómo se hace. El adaptador real vive en `platform`.
2. Receta de una función nueva: reglas en `domain` con tests → puerto → servicio en `app` con un doble → adaptador en `platform` (medido en el PC real) → salida o vista → cableado en el binario.
3. Guardas (`crates/spectrifex-domain/tests/architecture.rs`): dependencias permitidas por crate, ninguna fuente de más de 400 líneas (1000 en `tests.rs`), nada de `println!` salvo excepciones con su motivo, y `unsafe` solo en `platform`.
4. Errores: `Result<_, String>` a través de los puertos; lo que el usuario debe saber sale en la salida de la orden; lo demás, a `log_info!`/`log_warn!`/`log_error!`.
5. Portátil: el crate `windows` solo en `platform`; fuera de Windows el binario dice que aún no tiene adaptadores.

## Dónde va cada cosa

| Quiero… | Va en |
|---|---|
| Una regla de decisión | `domain`, función pura con tests |
| Un tipo que cruza capas (informe, evento, puerto) | `domain` |
| Leer la línea de órdenes | `app::command` |
| Leer un dispositivo, un archivo, el sistema | `platform`, tras un puerto |
| Coordinar varias cosas con estado | un servicio en `app` |
| Crear un objeto real y pasárselo a otro | el binario |

## Estado

- [x] Esqueleto, guardas, log, y la lectura de la línea de órdenes.
- [x] FFmpeg fijado (`tools/ffmpeg.lock`), sus bindings y un sondeo que lista las pistas de un archivo (`examples/probe_open.rs`).
- [x] Sondas de decodificación en la GPU y de presentación (`examples/probe_hwdecode.rs`, `examples/probe_present.rs`).
- [x] Contrato de instalación (`fexarium.json`, su guarda, el zip de una versión y su comprobación) y `--version`.
- [x] El dominio del reproductor: tiempo y pistas, estados, sincronía de fotogramas, encaje del vídeo, colores, atajos, velocidad, tiempo escrito, volumen, lista de dibujo, textos y los puertos, con sus dobles en `spectrifex-app`.
- [x] El servicio de reproducción y `Core` (con su `Rig`), las órdenes de consola y los ajustes y el log en la carpeta de datos.
