//! Tcllib, the set of Tcl scripts the OSVVM install needs: checking whether
//! Tcl has it, and downloading our own copy if not.
//!
//! Git for Windows brings Tcl (`tclsh`) but not Tcllib. Without it nvc's
//! OSVVM script stops and suggests `apt-get install tcllib`, which only
//! exists on Linux. So we check first, and the user is offered a download.
//!
//! The download uses the system's `curl` (part of Windows 10 and later),
//! so no network code or extra crates are needed here. Tcllib has a
//! BSD-style licence; its licence file is kept next to the scripts.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::bundle::bundled_tcllib;
use crate::install::Bash;
use crate::runner::{CancelToken, run_process, run_process_with_env};

/// The Tcllib release we download, and what the user is told about it.
pub const TCLLIB_VERSION: &str = "2.0";
pub const TCLLIB_SITE: &str = "core.tcl-lang.org";
pub const TCLLIB_DOWNLOAD_MB: u32 = 19;

const TCLLIB_URL: &str = "https://core.tcl-lang.org/tcllib/uv/tcllib-2.0.tar.gz";
/// From the `tcllib-2.0.SHA256` file published with the release. A file
/// that doesn't match is never unpacked.
const TCLLIB_SHA256: &str = "590263de0832ac801255501d003441a85fb180b8ba96265d50c4a9f92fde2534";

const ARCHIVE_NAME: &str = "tcllib.tar.gz";

/// Our own copy of Tcllib: `~/.cache/nvc-studio/tcllib`.
fn tcllib_home() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".cache").join("nvc-studio").join("tcllib"))
}

/// The packages in our own copy of Tcllib, if we have one: the downloaded
/// one (`~/.cache/nvc-studio/tcllib/modules`), or the one that came with
/// our installer.
pub fn default_tcllib_dir() -> Option<PathBuf> {
    let downloaded = tcllib_home().map(|home| home.join("modules")).filter(|dir| dir.is_dir());
    downloaded.or_else(bundled_tcllib)
}

/// Why Tcllib couldn't be downloaded.
#[derive(Debug)]
pub enum TcllibError {
    NoHomeFolder,
    NoCurl(std::io::Error),
    DownloadFailed,
    WrongChecksum,
    UnpackFailed,
    /// There is a copy already, so it must be incomplete: we only download
    /// when Tcl can't use it. Not deleted for the user, just in case.
    CopyIsDamaged(PathBuf),
    Files(std::io::Error),
    Cancelled,
}

impl fmt::Display for TcllibError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TcllibError::NoHomeFolder => write!(f, "could not find your home folder"),
            TcllibError::NoCurl(error) => write!(f, "could not run curl, which does the download: {error}"),
            TcllibError::DownloadFailed => write!(
                f,
                "could not download Tcllib from {TCLLIB_SITE}. Check the internet connection and try again."
            ),
            TcllibError::WrongChecksum => write!(
                f,
                "the downloaded Tcllib file is damaged or not the expected one, so it wasn't used. Try again."
            ),
            TcllibError::UnpackFailed => write!(f, "could not unpack Tcllib"),
            TcllibError::CopyIsDamaged(dir) => write!(
                f,
                "the copy of Tcllib in {} doesn't work. Delete that folder and try again.",
                dir.display()
            ),
            TcllibError::Files(error) => write!(f, "could not store Tcllib: {error}"),
            TcllibError::Cancelled => write!(f, "download of Tcllib stopped"),
        }
    }
}

impl std::error::Error for TcllibError {}

/// True if Tcl runs but can't find Tcllib's `fileutil`, which is what the
/// OSVVM script asks for. `env` is the environment the script will get.
///
/// If `tclsh` itself is missing this is false: Tcllib wouldn't help, and
/// nvc's script explains that problem well enough.
pub(crate) fn tcllib_is_missing(
    bash: &Bash,
    env: &[(String, OsString)],
    cancel: &CancelToken,
) -> std::io::Result<bool> {
    // An exit code no other failure uses (127 is "command not found").
    const MISSING: i32 = 42;
    let check = format!("echo 'if {{[catch {{package require fileutil}}]}} {{exit {MISSING}}}' | tclsh");
    let args = ["-c".to_string(), check];
    let result = run_process_with_env(&bash.program, &args, env, &std::env::temp_dir(), cancel, &mut |_, _| {})?;
    Ok(result.exit_code == Some(MISSING))
}

/// Downloads Tcllib, checks it and unpacks it where [`default_tcllib_dir`]
/// finds it. Returns that folder.
pub fn download_tcllib(
    bash: &Bash,
    cancel: &CancelToken,
    on_line: &mut dyn FnMut(&str),
) -> Result<PathBuf, TcllibError> {
    let home = tcllib_home().ok_or(TcllibError::NoHomeFolder)?;
    download_to(&home, TCLLIB_URL, TCLLIB_SHA256, bash, cancel, on_line)
}

/// The work is done in a folder next to `home`, which is renamed to `home`
/// at the very end: a download that is stopped or fails part way never
/// looks like a finished one.
fn download_to(
    home: &Path,
    url: &str,
    sha256: &str,
    bash: &Bash,
    cancel: &CancelToken,
    on_line: &mut dyn FnMut(&str),
) -> Result<PathBuf, TcllibError> {
    if home.exists() {
        return Err(TcllibError::CopyIsDamaged(home.to_path_buf()));
    }
    let work = home.with_file_name("tcllib-download");
    let _ = std::fs::remove_dir_all(&work); // left by a download that was cut off
    std::fs::create_dir_all(&work).map_err(TcllibError::Files)?;

    let result = fetch_and_unpack(&work, url, sha256, bash, cancel, on_line)
        .and_then(|()| std::fs::rename(work.join("unpacked"), home).map_err(TcllibError::Files));
    let _ = std::fs::remove_dir_all(&work);
    result.map(|()| home.join("modules"))
}

fn fetch_and_unpack(
    work: &Path,
    url: &str,
    sha256: &str,
    bash: &Bash,
    cancel: &CancelToken,
    on_line: &mut dyn FnMut(&str),
) -> Result<(), TcllibError> {
    on_line(&format!("Downloading Tcllib from {url}"));
    // curl is run directly, not through bash, so that Stop ends it at once
    // (stopping bash would leave the curl it started running).
    let args = ["-fsSL", "--connect-timeout", "20", "--retry", "2", "-o", ARCHIVE_NAME, url].map(String::from);
    let result = run_process(Path::new("curl"), &args, work, cancel, &mut |_, line| on_line(line))
        .map_err(TcllibError::NoCurl)?;
    if result.cancelled {
        return Err(TcllibError::Cancelled);
    }
    if !result.succeeded() {
        return Err(TcllibError::DownloadFailed);
    }

    // Names are relative to `work`: tar takes the `C:` in a full Windows
    // path for the name of another computer. macOS has no `sha256sum`.
    let checksum = format!(
        "sum=sha256sum; command -v sha256sum >/dev/null || sum='shasum -a 256'; \
         echo '{sha256}  {ARCHIVE_NAME}' | $sum -c - >/dev/null 2>&1"
    );
    run_step(&checksum, work, bash, cancel, on_line, TcllibError::WrongChecksum)?;

    on_line("Unpacking Tcllib");
    // Only the scripts and the licence; the rest is documentation.
    let unpack = format!(
        "mkdir unpacked && tar -xzf {ARCHIVE_NAME} -C unpacked --strip-components=1 \
         tcllib-{TCLLIB_VERSION}/modules tcllib-{TCLLIB_VERSION}/license.terms"
    );
    run_step(&unpack, work, bash, cancel, on_line, TcllibError::UnpackFailed)
}

/// Runs one bash command in `work`; `failure` is the error if it fails.
fn run_step(
    command: &str,
    work: &Path,
    bash: &Bash,
    cancel: &CancelToken,
    on_line: &mut dyn FnMut(&str),
    failure: TcllibError,
) -> Result<(), TcllibError> {
    let args = ["-c".to_string(), command.to_string()];
    let result = run_process_with_env(&bash.program, &args, &bash.env, work, cancel, &mut |_, line| on_line(line))
        .map_err(TcllibError::Files)?;
    if result.cancelled {
        Err(TcllibError::Cancelled)
    } else if result.succeeded() {
        Ok(())
    } else {
        Err(failure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::find_bash;

    /// An empty scratch folder and a bash, or `None` (skip) without one.
    fn setup(name: &str) -> Option<(PathBuf, Bash)> {
        let Some(bash) = find_bash() else {
            eprintln!("skipping: no bash");
            return None;
        };
        let dir = std::env::temp_dir().join("nvc-studio-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Some((dir, bash))
    }

    /// Makes a tiny archive laid out like Tcllib's. Returns its `file://`
    /// address and checksum, so nothing is downloaded from the internet.
    fn small_archive(dir: &Path, bash: &Bash) -> (String, String) {
        let script = "mkdir -p tcllib-2.0/modules/fileutil tcllib-2.0/doc && \
                      echo 'package ifneeded fileutil 1.0 {package provide fileutil 1.0}' \
                          > tcllib-2.0/modules/fileutil/pkgIndex.tcl && \
                      echo licence > tcllib-2.0/license.terms && echo text > tcllib-2.0/doc/a.txt && \
                      tar -czf small.tar.gz tcllib-2.0 && \
                      { sha256sum small.tar.gz || shasum -a 256 small.tar.gz; } 2>/dev/null";
        let mut output = Vec::new();
        let args = ["-c".to_string(), script.to_string()];
        let mut on_line = |_, line: &str| output.push(line.to_string());
        let result =
            run_process_with_env(&bash.program, &args, &bash.env, dir, &CancelToken::new(), &mut on_line).unwrap();
        assert!(result.succeeded(), "{output:?}");
        let sha256 = output[0].split_whitespace().next().unwrap().to_string();
        let path = dir.join("small.tar.gz").to_string_lossy().replace('\\', "/");
        (format!("file:///{}", path.trim_start_matches('/')), sha256)
    }

    #[test]
    fn downloads_checks_and_unpacks() {
        let Some((dir, bash)) = setup("downloads_checks_and_unpacks") else { return };
        let (url, sha256) = small_archive(&dir, &bash);
        // A space in the path, and leftovers of a download that was cut off.
        let home = dir.join("my cache").join("tcllib");
        let leftovers = dir.join("my cache").join("tcllib-download");
        std::fs::create_dir_all(leftovers.join("unpacked")).unwrap();

        let mut lines = Vec::new();
        let modules = download_to(&home, &url, &sha256, &bash, &CancelToken::new(), &mut |line| {
            lines.push(line.to_string())
        })
        .unwrap_or_else(|error| panic!("{error}\n{lines:?}"));
        assert_eq!(modules, home.join("modules"));
        assert!(modules.join("fileutil").join("pkgIndex.tcl").is_file());
        assert!(home.join("license.terms").is_file(), "the licence stays with the scripts");
        assert!(!home.join("doc").exists());
        assert!(!leftovers.exists());

        // A copy that is already there is never overwritten.
        let again = download_to(&home, &url, &sha256, &bash, &CancelToken::new(), &mut |_| {});
        assert!(matches!(again, Err(TcllibError::CopyIsDamaged(_))), "{again:?}");
    }

    #[test]
    fn failed_downloads_leave_nothing_behind() {
        let Some((dir, bash)) = setup("failed_downloads_leave_nothing_behind") else { return };
        let (url, sha256) = small_archive(&dir, &bash);
        let home = dir.join("cache").join("tcllib");
        let download = |url: &str, sha256: &str, cancel: &CancelToken| {
            let error = download_to(&home, url, sha256, &bash, cancel, &mut |_| {}).unwrap_err();
            let left: Vec<_> = std::fs::read_dir(dir.join("cache")).unwrap().collect();
            assert!(left.is_empty(), "{left:?}");
            error
        };

        let go = CancelToken::new();
        assert!(matches!(download(&url, TCLLIB_SHA256, &go), TcllibError::WrongChecksum));
        assert!(matches!(download(&format!("{url}.missing"), &sha256, &go), TcllibError::DownloadFailed));
        let stopped = CancelToken::new();
        stopped.cancel();
        assert!(matches!(download(&url, &sha256, &stopped), TcllibError::Cancelled));
    }

    #[test]
    fn notices_when_tcl_has_no_tcllib() {
        let Some((dir, bash)) = setup("notices_when_tcl_has_no_tcllib") else { return };
        // A stand-in for tclsh that exits as the real one would: this
        // doesn't depend on whether the machine has Tcl or Tcllib.
        let missing_if_tclsh_says = |exit_code: i32| {
            std::fs::write(dir.join("env.sh"), format!("tclsh() {{ cat >/dev/null; return {exit_code}; }}\n")).unwrap();
            let mut env = bash.env.clone();
            // bash reads the file named by BASH_ENV before running `-c`.
            let file = dir.join("env.sh").to_string_lossy().replace('\\', "/");
            env.push(("BASH_ENV".to_string(), OsString::from(file)));
            tcllib_is_missing(&bash, &env, &CancelToken::new()).unwrap()
        };
        assert!(missing_if_tclsh_says(42));
        assert!(!missing_if_tclsh_says(0));
        assert!(!missing_if_tclsh_says(127), "no tclsh at all is a different problem");
    }

    /// With the real tclsh, if there is one: a Tcllib given by
    /// `TCLLIBPATH` counts.
    #[test]
    fn finds_tcllib_through_the_environment() {
        let Some((dir, bash)) = setup("finds_tcllib_through_the_environment") else { return };
        small_archive(&dir, &bash);
        let modules = dir.join("tcllib-2.0").join("modules").to_string_lossy().replace('\\', "/");
        let mut env = bash.env.clone();
        env.push(("TCLLIBPATH".to_string(), OsString::from(format!("{{{modules}}}"))));
        assert!(!tcllib_is_missing(&bash, &env, &CancelToken::new()).unwrap());
    }
}
