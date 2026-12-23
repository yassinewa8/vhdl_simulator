//! What the installer puts next to our program, so that nothing else needs
//! to be installed:
//!
//! ```text
//! <install folder>/
//!   nvc-studio.exe, nvc-studio-cli.exe
//!   nvc/bin/nvc.exe ...   nvc, a separate program (GPLv3; see CLAUDE.md)
//!   libraries/OSVVM.08 ...  OSVVM and UVVM compiled by that nvc (optional)
//!   tcllib/modules ...    for installing OSVVM again from the app
//! ```
//!
//! When the app is run from source (`cargo run`) none of these folders
//! exist, and nvc is looked for on this computer as usual.

use std::path::{Path, PathBuf};

use crate::install::{default_library_dir, installed_libraries};
use crate::locate::NvcInstall;

/// The folder our own program is in.
fn program_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_path_buf())
}

/// The nvc that came with our installer, if there is one.
pub(crate) fn bundled_nvc() -> Option<PathBuf> {
    let program = nvc_in(&program_dir()?);
    program.is_file().then_some(program)
}

fn nvc_in(program_dir: &Path) -> PathBuf {
    let file_name = format!("nvc{}", std::env::consts::EXE_SUFFIX);
    program_dir.join("nvc").join("bin").join(file_name)
}

/// The Tcllib that came with our installer, if there is one.
pub(crate) fn bundled_tcllib() -> Option<PathBuf> {
    let dir = program_dir()?.join("tcllib").join("modules");
    dir.is_dir().then_some(dir)
}

/// The ready-compiled libraries that came with `install`, if any.
///
/// Found from nvc's own folder, not from our program's: compiled libraries
/// only work with the nvc version that made them, so they must not be used
/// with another nvc the user has chosen.
fn bundled_library_dir(install: &NvcInstall) -> Option<PathBuf> {
    let nvc_folder = install.program.parent()?.parent()?;
    let dir = nvc_folder.parent()?.join("libraries");
    // Another program could have a folder called `libraries` there.
    (!installed_libraries(&dir).is_empty()).then_some(dir)
}

/// Every folder of installed libraries to use with `install`, first one
/// first: `~/.nvc/lib`, where the user's own installs go, then the ones
/// that came with our installer. Only folders that exist.
pub fn library_dirs(install: &NvcInstall) -> Vec<PathBuf> {
    let own = default_library_dir().filter(|dir| dir.is_dir());
    own.into_iter().chain(bundled_library_dir(install)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locate::MINIMUM_VERSION;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("nvc-studio-tests").join("bundle").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn libraries_beside_the_nvc_folder_are_used() {
        let dir = scratch("libraries_beside_the_nvc_folder");
        let install = NvcInstall { program: nvc_in(&dir), version: MINIMUM_VERSION };
        assert_eq!(bundled_library_dir(&install), None);

        // A folder with that name but no compiled libraries isn't ours.
        std::fs::create_dir_all(dir.join("libraries/OSVVM.08")).unwrap();
        assert_eq!(bundled_library_dir(&install), None);

        std::fs::write(dir.join("libraries/OSVVM.08/_NVC_LIB"), "").unwrap();
        assert_eq!(bundled_library_dir(&install), Some(dir.join("libraries")));
        // The bundled ones come last, so the user's own installs win.
        assert_eq!(library_dirs(&install).last(), Some(&dir.join("libraries")));
    }

    #[test]
    fn another_nvc_does_not_get_the_bundled_libraries() {
        let dir = scratch("another_nvc");
        std::fs::create_dir_all(dir.join("app/libraries/OSVVM.08")).unwrap();
        std::fs::write(dir.join("app/libraries/OSVVM.08/_NVC_LIB"), "").unwrap();
        let other = NvcInstall { program: nvc_in(&dir.join("elsewhere")), version: MINIMUM_VERSION };
        assert_eq!(bundled_library_dir(&other), None);
    }

    #[test]
    fn nothing_is_bundled_when_run_from_source() {
        assert_eq!(bundled_nvc(), None);
        assert_eq!(bundled_tcllib(), None);
    }
}
