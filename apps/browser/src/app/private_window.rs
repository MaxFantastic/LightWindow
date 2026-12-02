use std::{fs, io, path::PathBuf, process::Command, thread, time::Duration};
use windows::Win32::{
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KNOWN_FOLDER_FLAG},
};

pub(super) fn open() -> Result<(), String> {
    std::env::current_exe()
        .and_then(|exe| Command::new(exe).arg("--private").spawn())
        .map(|_| ())
        .map_err(|error| format!("无法打开无痕窗口：{error}"))
}

pub(super) fn downloads_folder() -> windows::core::Result<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KNOWN_FOLDER_FLAG(0), None)?;
        let folder = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        folder.map(PathBuf::from).map_err(Into::into)
    }
}

pub(super) struct Data(pub PathBuf);

impl Data {
    pub(super) fn create() -> io::Result<Self> {
        let temp = std::env::temp_dir().canonicalize()?;
        let path = temp.join(format!(
            "LightWindow-private-{}-{}",
            std::process::id(),
            crate::data::now()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        // WebView2 can take a moment to release its temporary profile files.
        for _ in 0..20 {
            if !self.0.canonicalize().is_ok_and(|path| path == self.0) {
                return;
            }
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}
