//! The raw FFmpeg API (avformat, avcodec, avutil, swresample and avfilter), as
//! bindgen wrote it from the headers of the build named in `tools/ffmpeg.lock`.
//! Nothing here is safe to call; `spectrifex-platform` wraps what it uses.

// Generated code follows the names and shapes of the C headers, not our lints.
// `too_many_lines` is not part of `clippy::all`: bindgen's bitfield helpers pass it.
#![allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    clippy::all,
    clippy::too_many_lines
)]

include!("bindings.rs");
