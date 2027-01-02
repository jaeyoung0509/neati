use crate::models::SelectedApplication;
use std::path::Path;

pub struct ApplicationPicker;

impl ApplicationPicker {
    #[cfg(target_os = "macos")]
    pub fn pick() -> Result<Option<SelectedApplication>, String> {
        let chosen = neati_platform::dialogs::choose_one(
            neati_platform::dialogs::Choice::Application,
            "Choose an application for Keep Awake",
        )?;
        chosen
            .map(|path| Self::selection_from_app(&path))
            .transpose()
    }

    #[cfg(target_os = "windows")]
    pub fn pick() -> Result<Option<SelectedApplication>, String> {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Choose an application for Keep Awake")
            .add_filter("Executable files (*.exe)", &["exe"]);
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            dialog = dialog.set_directory(pf);
        }
        let Some(path) = dialog.pick_file() else {
            return Ok(None);
        };
        if !path.is_file() {
            return Err("The selected application no longer exists".into());
        }
        Self::selection_from_windows_exe(&path).map(Some)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub fn pick() -> Result<Option<SelectedApplication>, String> {
        Err("Application selection is currently available on macOS and Windows only".into())
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn selection_from_app(path: &Path) -> Result<SelectedApplication, String> {
        if path.extension().and_then(|extension| extension.to_str()) != Some("app") {
            return Err("Please choose a macOS .app bundle".into());
        }
        let name = path
            .file_stem()
            .and_then(|value| value.to_str())
            .ok_or_else(|| "The selected application has an invalid name".to_string())?
            .to_string();
        // The same answer the list of open apps gives.
        let executable_pattern = super::open_apps::read_facts(path)
            .and_then(|facts| facts.executable)
            .unwrap_or_else(|| name.clone());

        Ok(SelectedApplication {
            name,
            executable_pattern,
            path: path.to_string_lossy().into_owned(),
        })
    }

    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    pub(crate) fn selection_from_windows_exe(path: &Path) -> Result<SelectedApplication, String> {
        if !path
            .extension()
            .is_some_and(|value| value.eq_ignore_ascii_case("exe"))
        {
            return Err("Please choose a Windows .exe application".into());
        }
        let name = path
            .file_stem()
            .and_then(|value| value.to_str())
            .ok_or_else(|| "The selected application has an invalid name".to_string())?
            .to_string();
        let file_name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or(&name)
            .to_string();

        Ok(SelectedApplication {
            name,
            executable_pattern: file_name,
            path: path.to_string_lossy().into_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ApplicationPicker;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn rejects_non_application_paths() {
        let dir = tempdir().unwrap();
        assert!(ApplicationPicker::selection_from_app(dir.path()).is_err());
    }

    #[test]
    fn falls_back_to_bundle_name_without_an_info_plist() {
        let dir = tempdir().unwrap();
        let app = dir.path().join("Render Worker.app");
        fs::create_dir(&app).unwrap();
        let selection = ApplicationPicker::selection_from_app(&app).unwrap();
        assert_eq!(selection.name, "Render Worker");
        assert_eq!(selection.executable_pattern, "Render Worker");
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn takes_the_program_the_bundle_names() {
        let dir = tempdir().unwrap();
        let app = dir.path().join("Warp.app");
        fs::create_dir_all(app.join("Contents")).unwrap();
        let info = [(
            "CFBundleExecutable".to_owned(),
            plist::Value::from("stable"),
        )]
        .into_iter()
        .collect();
        plist::Value::Dictionary(info)
            .to_file_xml(app.join("Contents/Info.plist"))
            .unwrap();
        let selection = ApplicationPicker::selection_from_app(&app).unwrap();
        assert_eq!(selection.name, "Warp");
        assert_eq!(selection.executable_pattern, "stable");
        assert_eq!(selection.path, app.to_string_lossy());
    }

    #[test]
    fn parses_windows_executable_selection() {
        let dir = tempdir().unwrap();
        let exe = dir.path().join("code.exe");
        fs::write(&exe, "binary").unwrap();
        let selection = ApplicationPicker::selection_from_windows_exe(&exe).unwrap();
        assert_eq!(selection.name, "code");
        assert_eq!(selection.executable_pattern, "code.exe");
        assert_eq!(selection.path, exe.to_string_lossy());

        let korean = dir.path().join("한글 도구.EXE");
        fs::write(&korean, "binary").unwrap();
        let selection = ApplicationPicker::selection_from_windows_exe(&korean).unwrap();
        assert_eq!(selection.executable_pattern, "한글 도구.EXE");
    }
}
