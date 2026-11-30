//! The kinds of file offered when the user is asked for one. Any file can still
//! be opened: what it has is read from its contents, not from its name.

/// The extensions of the usual video and audio files, without the dot.
pub const EXTENSIONS: [&str; 22] = [
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "flv", "ts", "m2ts", "mts", "mpg", "mpeg",
    "vob", "ogv", "3gp", "mp3", "m4a", "aac", "flac", "wav", "opus",
];

/// The extensions as the pattern of a Windows file filter: `*.mp4;*.mkv`.
pub fn pattern() -> String {
    EXTENSIONS.map(|e| format!("*.{e}")).join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_names_every_extension_once() {
        let pattern = pattern();
        assert!(pattern.starts_with("*.mp4;*.m4v;"), "{pattern}");
        for (i, extension) in EXTENSIONS.iter().enumerate() {
            assert!(!EXTENSIONS[i + 1..].contains(extension), "{extension}");
        }
        assert_eq!(pattern.split(';').count(), EXTENSIONS.len());
    }
}
