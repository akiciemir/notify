use std::path::PathBuf;

/// `%USERPROFILE%\.config\aea\.notify`
pub fn data_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").map_or_else(|| PathBuf::from("."), PathBuf::from);
    home.join(".config").join("aea").join(".notify")
}

pub fn config() -> PathBuf {
    data_dir().join("config.json")
}

pub fn db() -> PathBuf {
    data_dir().join("notify.db")
}

pub fn log() -> PathBuf {
    data_dir().join("notify.log")
}
