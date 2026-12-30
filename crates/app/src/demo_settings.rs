//! Demo controller for Settings. Choices live in memory for this session;
//! no settings file is read or written.

use slint::{ModelRc, SharedString, VecModel};

use crate::{MainWindow, SettingKey, SettingSwitch, SettingsView};

pub struct Settings {
    pub theme: i32,
    pub compact: bool,
    pub restore_point: bool,
    sources: Vec<(&'static str, bool)>,
    program_folders: Vec<String>,
    exclusions: Vec<String>,
    project_folders: Vec<String>,
    parallel: i32,
    log_folder: String,
    error: Option<(SettingKey, String)>,
}

impl Settings {
    pub fn new() -> Self {
        Self {
            theme: 0,
            compact: false,
            restore_point: false,
            sources: [
                "Apps registered with Windows",
                "Microsoft Store",
                "Steam",
                "Scoop",
                "Chocolatey",
                "Windows features",
                "Program folders that are not registered",
            ]
            .map(|name| (name, true))
            .to_vec(),
            program_folders: Vec::new(),
            exclusions: vec![r"C:\Users\Sam\Documents\Thesis".to_string()],
            project_folders: vec![r"C:\Code".to_string()],
            parallel: 1,
            log_folder: r"C:\Users\Sam\AppData\Local\UpkeepMe\Logs".to_string(),
            error: None,
        }
    }

    pub fn change(&mut self, key: SettingKey, value: i32) {
        match key {
            SettingKey::Theme => self.theme = value,
            SettingKey::Compact => self.compact = value != 0,
            SettingKey::RestorePoint => self.restore_point = value != 0,
            SettingKey::Parallel => self.parallel = value.clamp(1, 4),
            SettingKey::Source => {
                if let Some(source) = self.sources.get_mut(value as usize) {
                    source.1 = !source.1;
                }
            }
            _ => {}
        }
    }

    fn folders(&mut self, key: SettingKey) -> Option<&mut Vec<String>> {
        match key {
            SettingKey::ProgramFolder => Some(&mut self.program_folders),
            SettingKey::Exclusion => Some(&mut self.exclusions),
            SettingKey::ProjectFolder => Some(&mut self.project_folders),
            _ => None,
        }
    }

    pub fn add_folder(&mut self, key: SettingKey, path: &str) {
        self.error = None;
        let path = match full_path(path) {
            Ok(path) => path,
            Err(problem) => {
                self.error = Some((key, problem.to_string()));
                return;
            }
        };
        if key == SettingKey::LogFolder {
            self.log_folder = path;
            return;
        }
        let taken = self
            .folders(key)
            .is_some_and(|list| list.iter().any(|old| old.eq_ignore_ascii_case(&path)));
        if taken {
            self.error = Some((key, "That folder is already in the list.".to_string()));
        } else if let Some(list) = self.folders(key) {
            list.push(path);
        }
    }

    pub fn remove_folder(&mut self, key: SettingKey, index: i32) {
        self.error = None;
        if let Some(list) = self.folders(key)
            && (index as usize) < list.len()
        {
            list.remove(index as usize);
        }
    }

    pub fn push(&self, window: &MainWindow) {
        let folders = |list: &[String]| -> ModelRc<SharedString> {
            ModelRc::new(VecModel::from(
                list.iter().map(SharedString::from).collect::<Vec<_>>(),
            ))
        };
        let (error_key, error) = self
            .error
            .clone()
            .unwrap_or((SettingKey::Theme, String::new()));
        window.set_settings_view(SettingsView {
            theme: self.theme,
            compact: self.compact,
            sources: ModelRc::new(VecModel::from(
                self.sources
                    .iter()
                    .map(|(name, on)| SettingSwitch {
                        name: (*name).into(),
                        on: *on,
                    })
                    .collect::<Vec<_>>(),
            )),
            program_folders: folders(&self.program_folders),
            exclusions: folders(&self.exclusions),
            project_folders: folders(&self.project_folders),
            parallel: self.parallel,
            restore_point: self.restore_point,
            log_folder: self.log_folder.as_str().into(),
            error_key,
            error: error.into(),
        });
        window.set_compact(self.compact);
    }
}

/// Accepts only a full path on a drive, such as `D:\Games`. Whether the
/// folder exists is checked once settings are real.
fn full_path(text: &str) -> Result<String, &'static str> {
    let text = text.trim().trim_matches('"');
    let mut letters = text.chars();
    let drive = letters.next().is_some_and(|c| c.is_ascii_alphabetic());
    if !drive || letters.next() != Some(':') || letters.next() != Some('\\') {
        return Err("Type the full path, starting with a drive, such as D:\\Games.");
    }
    if text[3..].contains(['<', '>', ':', '"', '/', '|', '?', '*']) {
        return Err("A folder name cannot contain any of < > : \" / | ? *");
    }
    Ok(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_full_paths_are_accepted() {
        assert_eq!(full_path(r#" "D:\Games" "#).unwrap(), r"D:\Games");
        for bad in ["", "Games", r"\Games", "D:Games", r"D:\Ga?mes", "é"] {
            assert!(full_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_folder_is_listed_once() {
        let mut settings = Settings::new();
        settings.add_folder(SettingKey::ProjectFolder, r"c:\code");
        assert_eq!(settings.project_folders.len(), 1);
        assert!(settings.error.is_some());
    }
}
