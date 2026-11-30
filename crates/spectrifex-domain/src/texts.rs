//! What the user reads. Only in Spanish for now; the strings move to `i18n`
//! when English arrives.

/// With no file open.
pub const DROP_HINT: &str = "Arrastra un vídeo aquí o pulsa Ctrl+O";

/// The reason when the file cannot be read as what it says it is.
pub const DAMAGED_FILE: &str = "El archivo está dañado";

/// The reason when the file is not there.
pub const MISSING_FILE: &str = "No se encuentra el archivo";

/// The reason when there is nothing to play in the file.
pub const NO_TRACKS: &str = "El archivo no tiene vídeo ni audio";

/// The reason when a video is needed and there is none.
pub const NO_VIDEO: &str = "El archivo no tiene vídeo";

/// The two filters of the dialog that asks for a file.
pub const MEDIA_FILTER: &str = "Vídeo y audio";
pub const ALL_FILES_FILTER: &str = "Todos los archivos";

/// The first line when a file cannot be opened.
pub fn cannot_open(name: &str) -> String {
    format!("No se puede abrir {name}")
}

/// The reason when nothing decodes a track.
pub fn unsupported_codec(codec: &str) -> String {
    format!("Códec {codec} sin soporte")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_with_a_name_say_it() {
        assert_eq!(cannot_open("a.mkv"), "No se puede abrir a.mkv");
        assert_eq!(unsupported_codec("hevc"), "Códec hevc sin soporte");
    }
}
