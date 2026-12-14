use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Interface {
    Gpui,
    #[default]
    #[serde(other)]
    Qt,
}

impl Interface {
    pub fn saved() -> Self {
        super::load_settings().interface
    }

    pub fn other(self) -> Self {
        match self {
            Self::Qt => Self::Gpui,
            Self::Gpui => Self::Qt,
        }
    }

    /// Finds the frontend alongside any of the installed Blockwork programs.
    pub fn program(self) -> Option<PathBuf> {
        let suffix = std::env::consts::EXE_SUFFIX;
        let gpui_name = format!("blockwork-gpui{suffix}");
        if self == Self::Qt {
            // Flatpak and AppImage use a launcher. An editor-started daemon
            // can also inherit the GPUI executable here.
            if let Some(path) = std::env::var_os("BLOCKWORK_UI_EXE").map(PathBuf::from)
                && path
                    .file_name()
                    .is_some_and(|name| name != gpui_name.as_str())
                && path.is_file()
            {
                return Some(path);
            }
        }

        let current = std::env::current_exe().ok()?;
        match self {
            Self::Gpui => Some(current.with_file_name(gpui_name)).filter(|path| path.is_file()),
            Self::Qt => {
                let qt = current.with_file_name(format!("blockwork{suffix}"));
                if qt.is_file() {
                    return Some(qt);
                }
                #[cfg(target_os = "macos")]
                {
                    let qt = current.with_file_name("Blockwork");
                    if qt.is_file() {
                        return Some(qt);
                    }
                }
                None
            }
        }
    }

    pub fn preferred_program(self) -> Option<PathBuf> {
        self.program().or_else(|| self.other().program())
    }
}
