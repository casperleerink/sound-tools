//! A file of the support folder that keeps what the composer chose, for every project. Each
//! change reads it again first, as another window may have changed it since.

use std::path::Path;
use std::{fs, io};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// What `file` holds, or nothing yet while it is not there. Why it does not read, if it does not.
pub(crate) fn read<T: DeserializeOwned + Default>(file: &Path) -> Result<T, String> {
    match fs::read_to_string(file) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| error.to_string()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error.to_string()),
    }
}

/// Through a file of its own and a rename, so a crash never leaves half a file, and two windows
/// never write into one temporary file.
pub(crate) fn write<T: Serialize>(file: &Path, value: &T) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut temporary = file.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    fs::write(&temporary, serde_json::to_string_pretty(value)?)?;
    fs::rename(&temporary, file)
}
