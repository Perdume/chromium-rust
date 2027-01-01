use std::env;
use std::fs::{DirBuilder, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub enum Profile {
    Temporary(tempfile::TempDir),
    Saved(PathBuf),
}

pub fn parse_name(name: &str) -> Result<String, &'static str> {
    if name.is_empty()
        || name.chars().count() > 40
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err("프로필 이름은 문자, 숫자, - 또는 _로 구성된 1~40자여야 합니다.");
    }
    Ok(name.to_owned())
}

impl Profile {
    pub fn open(name: Option<&str>) -> io::Result<Self> {
        let Some(name) = name else {
            return tempfile::Builder::new()
                .prefix("chromium-rust-")
                .tempdir()
                .map(Self::Temporary);
        };
        let base = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(".local/share"))
            })
            .ok_or_else(|| {
                io::Error::other("프로필을 저장할 HOME 또는 XDG_DATA_HOME이 필요합니다.")
            })?;
        let dir = base.join("chromium-rust/profiles").join(name);
        private_dir(&dir)?;
        Ok(Self::Saved(dir))
    }

    pub fn path(&self) -> &Path {
        match self {
            Self::Temporary(dir) => dir.path(),
            Self::Saved(dir) => dir,
        }
    }

    // Seed a new browser profile once. Later edits belong to Chromium and the user.
    pub fn initialize(&self, home: &str) -> io::Result<()> {
        let dir = self.path().join("Default");
        private_dir(&dir)?;
        match File::create_new(dir.join("Preferences")) {
            Ok(mut file) => write!(
                file,
                r#"{{"homepage":"{home}","homepage_is_newtabpage":false,"browser":{{"show_home_button":true}}}}"#
            ),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e),
        }
    }

    pub fn close(self) -> io::Result<()> {
        if let Self::Temporary(dir) = self {
            dir.close()?;
        }
        Ok(())
    }
}

fn private_dir(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(path)
}
