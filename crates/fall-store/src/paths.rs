//! Where Fall keeps its files: in `%APPDATA%\Fall`.

use std::path::{Path, PathBuf};

use fall_model::{FallError, Result};

use crate::convert::io_error;

/// The app identifier of the real Fall, as in `tauri.conf.json`.
pub const APP_IDENTIFIER: &str = "app.fall.miner";
/// Its folder name under the roaming application data folder.
pub const DATA_FOLDER: &str = "Fall";
/// Database file name.
pub const DATABASE_FILE: &str = "fall.sqlite";
/// Log folder name.
pub const LOG_FOLDER: &str = "logs";

/// Resolved paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataPaths {
    pub root: PathBuf,
}

impl DataPaths {
    /// `%APPDATA%\Fall` (via `dirs::config_dir`) for the real Fall, created when missing. A build
    /// with another `identifier` gets the folder [`name_for`] names.
    pub fn discover(identifier: &str) -> Result<Self> {
        Self::under(dirs::config_dir(), identifier)
    }

    /// The folder of `identifier` in `config_dir`, created when missing.
    fn under(config_dir: Option<PathBuf>, identifier: &str) -> Result<Self> {
        let base = config_dir
            .ok_or_else(|| FallError::Store("Windows did not report an application data folder".to_owned()))?;
        let paths = Self::at(base.join(name_for(identifier)));
        paths.create()?;
        Ok(paths)
    }

    /// Creates the root folder when missing.
    pub fn create(&self) -> Result<()> {
        std::fs::create_dir_all(&self.root).map_err(|error| io_error("the data folder could not be created", &error))
    }

    /// Paths under an explicit root (a portable run).
    pub fn at(root: impl AsRef<Path>) -> Self {
        Self { root: root.as_ref().to_path_buf() }
    }

    pub fn database(&self) -> PathBuf {
        self.root.join(DATABASE_FILE)
    }

    pub fn logs(&self) -> PathBuf {
        self.root.join(LOG_FOLDER)
    }
}

/// The name under which the app with `identifier` keeps things on this computer: its data folder
/// and its entry among the programs Windows starts. Only the real Fall owns [`DATA_FOLDER`]: a
/// test build runs beside it, and a shared folder would hand it the user's sign-in and move
/// their database to a schema the installed version refuses.
pub fn name_for(identifier: &str) -> &str {
    if identifier == APP_IDENTIFIER { DATA_FOLDER } else { identifier }
}
