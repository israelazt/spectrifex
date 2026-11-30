//! The settings in a file of the program's data folder, written whole or not at
//! all. The folder is given, so the tests use their own.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use spectrifex_domain::log_warn;
use spectrifex_domain::ports::SettingsStore;
use spectrifex_domain::settings::Settings;

const FILE: &str = "settings.json";

pub struct FileSettingsStore {
    folder: PathBuf,
}

impl FileSettingsStore {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }
}

impl SettingsStore for FileSettingsStore {
    fn load(&self) -> Settings {
        let path = self.folder.join(FILE);
        match fs::read_to_string(&path) {
            Ok(text) => Settings::from_json(&text).unwrap_or_else(|| {
                log_warn!("the settings file is not readable: the defaults are used");
                Settings::default()
            }),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    log_warn!("the settings were not read: {error}");
                }
                Settings::default()
            }
        }
    }

    fn save(&self, settings: &Settings) -> Result<(), String> {
        let path = self.folder.join(FILE);
        let temporary = path.with_extension("json.tmp");
        let fail = |what: &str, error: io::Error| format!("{what}: {error}");
        fs::create_dir_all(&self.folder).map_err(|e| fail("no se pudo crear la carpeta", e))?;
        fs::write(&temporary, settings.to_json())
            .map_err(|e| fail("no se pudieron escribir los ajustes", e))?;
        replace(&temporary, &path)
    }
}

/// Puts `from` where `to` is, in one step.
#[cfg(windows)]
fn replace(from: &Path, to: &Path) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING};

    let (from, to) = (HSTRING::from(from), HSTRING::from(to));
    // SAFETY: both are null terminated strings that live through the call.
    unsafe { MoveFileExW(&from, &to, MOVEFILE_REPLACE_EXISTING) }
        .map_err(|e| format!("no se pudieron guardar los ajustes: {e}"))
}

#[cfg(not(windows))]
fn replace(from: &Path, to: &Path) -> Result<(), String> {
    fs::rename(from, to).map_err(|e| format!("no se pudieron guardar los ajustes: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::TestFolder;

    #[test]
    fn what_is_saved_is_read_back_and_replaces_what_was_there() {
        let folder = TestFolder::new("settings ñ");
        let store = FileSettingsStore::new(folder.path().join("data"));
        assert_eq!(store.load(), Settings::default());
        for volume in [30, 80] {
            let settings = Settings {
                volume,
                muted: true,
            };
            store.save(&settings).unwrap();
            assert_eq!(store.load(), settings);
        }
        let left: Vec<_> = fs::read_dir(folder.path().join("data")).unwrap().collect();
        assert_eq!(left.len(), 1, "the temporary file stayed");
    }

    #[test]
    fn a_broken_settings_file_gives_the_defaults() {
        let folder = TestFolder::new("broken-settings");
        fs::write(folder.path().join(FILE), "{{").unwrap();
        let store = FileSettingsStore::new(folder.path().to_path_buf());
        assert_eq!(store.load(), Settings::default());
    }
}
