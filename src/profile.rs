use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<String>,
    pub active: usize,
    pub dark: bool,
    pub provider: usize,
    pub bookmarks: Vec<(String, String)>,
    pub history: Vec<(String, String)>,
}
pub struct Profile {
    pub data: Session,
    file: Option<PathBuf>,
    _lock: Option<fs::File>,
}
impl Profile {
    pub fn open(name: &str, temporary: bool) -> io::Result<Self> {
        if temporary {
            return Ok(Self {
                data: Session::default(),
                file: None,
                _lock: None,
            });
        }
        if name.is_empty()
            || name.len() > 100
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            return Err(io::Error::other(
                "프로필 이름에는 문자, 숫자, -와 _만 사용할 수 있습니다.",
            ));
        }
        let path = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|v| v.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
            .ok_or_else(|| io::Error::other("HOME이 없습니다."))?
            .join("chromium-rust/rust-engine")
            .join(name);
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&path)?;
        let lock = fs::File::create(path.join("session.lock"))?;
        lock.try_lock().map_err(|_| {
            io::Error::other("사용 중인 프로필입니다. --temporary 또는 --profile을 사용하세요.")
        })?;
        let file = path.join("session.json");
        let mut data: Session = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Session::default(),
            Err(e) => return Err(e),
        };
        data.provider %= 3;
        data.tabs.truncate(24);
        data.bookmarks
            .retain(|(_, url)| crate::web_url(url).is_ok());
        data.history.retain(|(_, url)| crate::web_url(url).is_ok());
        Ok(Self {
            data,
            file: Some(file),
            _lock: Some(lock),
        })
    }
    pub fn save(&self) -> io::Result<()> {
        if let Some(path) = &self.file {
            let temp = path.with_extension("new");
            fs::write(&temp, serde_json::to_vec(&self.data)?)?;
            fs::rename(temp, path)?;
        }
        Ok(())
    }
}
