//!  Utility functions for Rustup

use std::{
    env,
    ffi::OsStr,
    fs::{self, File, TryLockError},
    io::{self, BufReader, Read, Seek, Write},
    ops::{BitAnd, BitAndAssign},
    path::{Path, PathBuf},
    process::ExitStatus,
};

use anyhow::{Context, anyhow};
use retry::{
    OperationResult,
    delay::{Fibonacci, jitter},
    retry,
};
use tracing::{debug, info, warn};
use url::Url;

use crate::errors::RustupError;
#[cfg(not(windows))]
pub(crate) use crate::utils::raw::find_cmd;
pub(crate) use crate::utils::raw::is_directory;
pub use crate::utils::raw::{is_file, path_exists};

pub(crate) mod notify;
pub mod raw;
pub(crate) mod units;

/// A file that exists only to be locked. Dropping it releases the lock.
pub(crate) struct LockFile {
    file: File,
    path: PathBuf,
}

impl LockFile {
    /// Opens the lock file at `path` without locking it, creating it if needed.
    pub(crate) fn open(path: PathBuf) -> anyhow::Result<Self> {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            // The file exists only to be locked; never touch its contents.
            .truncate(false)
            .open(&path)
            .with_context(|| format!("failed to open lock file '{}'", path.display()))?;
        Ok(Self { file, path })
    }

    /// Takes the exclusive lock, waiting for any other holder to release it.
    pub(crate) fn lock(&self) -> anyhow::Result<()> {
        raw::lock(&self.file).with_context(|| format!("failed to lock '{}'", self.path.display()))
    }

    /// Takes the shared lock, waiting for any exclusive holder to release it.
    pub(crate) fn lock_shared(&self) -> anyhow::Result<()> {
        raw::lock_shared(&self.file)
            .with_context(|| format!("failed to lock '{}'", self.path.display()))
    }

    /// Takes the exclusive lock if nobody else holds it, and returns whether it did.
    pub(crate) fn try_lock(&self) -> anyhow::Result<bool> {
        match raw::try_lock(&self.file) {
            Ok(()) => Ok(true),
            Err(TryLockError::WouldBlock) => Ok(false),
            Err(TryLockError::Error(error)) => {
                Err(error).with_context(|| format!("failed to lock '{}'", self.path.display()))
            }
        }
    }
}

/// A file held under its own exclusive lock while it is read and then rewritten.
///
/// Unlike a [`LockFile`], the lock protects the contents of this very file. It is released when the
/// value is dropped, so that no other process can change the file between [`Self::read()`] and
/// [`Self::write()`].
pub(crate) struct LockedFile {
    file: File,
    name: &'static str,
    path: PathBuf,
}

impl LockedFile {
    /// Opens the file at `path` and takes its exclusive lock, waiting for any other holder.
    ///
    /// A missing file is created empty.
    pub(crate) fn open(name: &'static str, path: PathBuf) -> anyhow::Result<Self> {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            // The contents are only replaced by `write()`, once the lock is held.
            .truncate(false)
            .open(&path)
            .with_context(|| RustupError::WritingFile {
                name,
                path: path.clone(),
            })?;
        raw::lock(&file).with_context(|| format!("failed to lock '{}'", path.display()))?;
        Ok(Self { file, name, path })
    }

    /// Reads the whole file.
    pub(crate) fn read(&mut self) -> anyhow::Result<String> {
        let context = || RustupError::ReadingFile {
            name: self.name,
            path: self.path.clone(),
        };
        let mut contents = String::new();
        self.file.rewind().with_context(context)?;
        self.file
            .read_to_string(&mut contents)
            .with_context(context)?;
        Ok(contents)
    }

    /// Replaces the contents of the file.
    pub(crate) fn write(&mut self, contents: &str) -> anyhow::Result<()> {
        let context = || RustupError::WritingFile {
            name: self.name,
            path: self.path.clone(),
        };
        self.file.set_len(0).with_context(context)?;
        self.file.rewind().with_context(context)?;
        self.file
            .write_all(contents.as_bytes())
            .with_context(context)?;
        self.file.sync_data().with_context(context)
    }
}

#[must_use]
#[derive(Debug, PartialEq, Eq)]
pub struct ExitCode(pub i32);

impl ExitCode {
    /// Successful execution.
    pub const SUCCESS: Self = Self(0);

    /// Generic failure.
    pub const FAILURE: Self = Self(1);

    /// Updates are available.
    pub const UPDATES_AVAILABLE: Self = Self(100);
}

impl BitAnd for ExitCode {
    type Output = Self;

    // If `self` is `0` (success), yield `rhs`.
    fn bitand(self, rhs: Self) -> Self::Output {
        match self.0 {
            0 => rhs,
            _ => self,
        }
    }
}

impl BitAndAssign for ExitCode {
    // If `self` is `0` (success), set `self` to `rhs`.
    fn bitand_assign(&mut self, rhs: Self) {
        if self.0 == 0 {
            *self = rhs
        }
    }
}

impl From<ExitStatus> for ExitCode {
    fn from(status: ExitStatus) -> Self {
        Self(match status.success() {
            true => 0,
            false => status.code().unwrap_or(1),
        })
    }
}

pub fn ensure_dir_exists(name: &'static str, path: &Path) -> anyhow::Result<bool> {
    raw::ensure_dir_exists(path, |_| {
        debug!(name, path = %path.display(), "creating directory");
    })
    .with_context(|| RustupError::CreatingDirectory {
        name,
        path: PathBuf::from(path),
    })
}

pub fn read_file(name: &'static str, path: &Path) -> anyhow::Result<String> {
    fs::read_to_string(path).with_context(|| RustupError::ReadingFile {
        name,
        path: PathBuf::from(path),
    })
}

pub(crate) fn read_locked_file(name: &'static str, path: &Path) -> anyhow::Result<String> {
    raw::read_locked_file(path).with_context(|| RustupError::ReadingFile {
        name,
        path: PathBuf::from(path),
    })
}

pub fn write_file(name: &'static str, path: &Path, contents: &str) -> anyhow::Result<()> {
    raw::write_file(path, contents).with_context(|| RustupError::WritingFile {
        name,
        path: PathBuf::from(path),
    })
}

pub(crate) fn append_file(name: &'static str, path: &Path, line: &str) -> anyhow::Result<()> {
    raw::append_file(path, line).with_context(|| RustupError::WritingFile {
        name,
        path: PathBuf::from(path),
    })
}

pub(crate) fn write_str(
    name: &'static str,
    file: &mut File,
    path: &Path,
    s: &str,
) -> anyhow::Result<()> {
    write!(file, "{s}").with_context(|| RustupError::WritingFile {
        name,
        path: path.to_path_buf(),
    })
}

pub(crate) fn filter_file<F: FnMut(&str) -> bool>(
    name: &'static str,
    src: &Path,
    dest: &Path,
    filter: F,
) -> anyhow::Result<usize> {
    raw::filter_file(src, dest, filter).with_context(|| {
        format!(
            "could not copy {} file from '{}' to '{}'",
            name,
            src.display(),
            dest.display()
        )
    })
}

pub(crate) fn canonicalize_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| {
        warn!("could not canonicalize path {}", path.display());
        PathBuf::from(path)
    })
}

pub(crate) fn parse_url(url: &str) -> anyhow::Result<Url> {
    Url::parse(url).with_context(|| format!("failed to parse url: {url}"))
}

pub(crate) fn assert_is_file(path: &Path) -> anyhow::Result<()> {
    if !is_file(path) {
        Err(anyhow!(format!("not a file: '{}'", path.display())))
    } else {
        Ok(())
    }
}

pub(crate) fn assert_is_directory(path: &Path) -> anyhow::Result<()> {
    if !is_directory(path) {
        Err(anyhow!(format!("not a directory: '{}'", path.display())))
    } else {
        Ok(())
    }
}

pub(crate) fn symlink_dir(src: &Path, dest: &Path) -> anyhow::Result<()> {
    debug!(source = %src.display(), destination = %dest.display(), "linking directory");
    raw::symlink_dir(src, dest).with_context(|| {
        format!(
            "could not create link from '{}' to '{}'",
            src.display(),
            dest.display()
        )
    })
}

#[cfg(windows)]
pub(crate) fn symlink_dir_with_canonicalizer(
    src: &Path,
    dest: &Path,
    canonicalizer: impl FnOnce(&Path) -> io::Result<PathBuf>,
) -> anyhow::Result<()> {
    debug!(source = %src.display(), destination = %dest.display(), "linking directory");
    raw::symlink_dir_with_canonicalizer(src, dest, canonicalizer).with_context(|| {
        format!(
            "could not create link from '{}' to '{}'",
            src.display(),
            dest.display()
        )
    })
}

/// Attempts to symlink a file, falling back to hard linking if that fails.
///
/// If `dest` already exists then it will be replaced.
pub(crate) fn symlink_or_hardlink_file(src: &Path, dest: &Path) -> anyhow::Result<()> {
    let _ = fs::remove_file(dest);
    // Use a relative symlink path if the src and dest are in the same directory.
    let symlink_target = if src.parent() == dest.parent() {
        src.file_name().map(Path::new).unwrap_or(src)
    } else {
        src
    };
    // The error is only used by macos
    let Err(_err) = symlink_file(symlink_target, dest) else {
        return Ok(());
    };

    // Some mac filesystems can do hardlinks to symlinks, some can't.
    // See rust-lang/rustup#3136 for why it's better never to use them.
    #[cfg(target_os = "macos")]
    if fs::symlink_metadata(src)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(_err);
    }

    hardlink_file(src, dest)
}

pub fn hardlink_file(src: &Path, dest: &Path) -> anyhow::Result<()> {
    fs::hard_link(src, dest).with_context(|| RustupError::LinkingFile {
        src: PathBuf::from(src),
        dest: PathBuf::from(dest),
    })
}

#[cfg(unix)]
fn symlink_file(src: &Path, dest: &Path) -> anyhow::Result<()> {
    std::os::unix::fs::symlink(src, dest).with_context(|| RustupError::LinkingFile {
        src: PathBuf::from(src),
        dest: PathBuf::from(dest),
    })
}

#[cfg(windows)]
fn symlink_file(src: &Path, dest: &Path) -> anyhow::Result<()> {
    std::os::windows::fs::symlink_file(src, dest).with_context(|| RustupError::LinkingFile {
        src: PathBuf::from(src),
        dest: PathBuf::from(dest),
    })
}

pub(crate) fn copy_dir(src: &Path, dest: &Path) -> anyhow::Result<()> {
    debug!(source = %src.display(), destination = %dest.display(), "copying directory");
    raw::copy_dir(src, dest).with_context(|| {
        format!(
            "could not copy directory from '{}' to '{}'",
            src.display(),
            dest.display()
        )
    })
}

/// Copy a file from `src` to `dst`, preserving the symlink target if `src` is a symlink.
/// This is the default behavior for component installation.
pub(crate) fn copy_file(src: &Path, dest: &Path) -> anyhow::Result<()> {
    copy_file_impl(src, dest, true)
}

/// Copy a file from `src` to `dst`, or if `src` is a symlink, create a new symlink
/// at `dst` pointing to it.
/// Used for self-update where we want to preserve the symlink to the original location.
pub(crate) fn copy_file_symlink_to_source(src: &Path, dest: &Path) -> anyhow::Result<()> {
    copy_file_impl(src, dest, false)
}

fn copy_file_impl(src: &Path, dest: &Path, preserve_symlink: bool) -> anyhow::Result<()> {
    let metadata = fs::symlink_metadata(src).with_context(|| RustupError::ReadingFile {
        name: "metadata for",
        path: PathBuf::from(src),
    })?;
    if metadata.file_type().is_symlink() {
        let target = if preserve_symlink {
            &fs::read_link(src).with_context(|| RustupError::ReadingFile {
                name: "symlink target for",
                path: PathBuf::from(src),
            })?
        } else {
            src
        };
        symlink_file(target, dest).map(|_| ())
    } else {
        fs::copy(src, dest)
            .with_context(|| {
                format!(
                    "could not copy file from '{}' to '{}'",
                    src.display(),
                    dest.display()
                )
            })
            .map(|_| ())
    }
}

pub(crate) fn remove_dir(name: &'static str, path: &Path) -> anyhow::Result<()> {
    debug!(name, path = %path.display(), "removing directory");
    raw::remove_dir(path).with_context(|| RustupError::RemovingDirectory {
        name,
        path: PathBuf::from(path),
    })
}

pub fn remove_file(name: &'static str, path: &Path) -> anyhow::Result<()> {
    // Most files we go to remove won't ever be in use. Some, like proxies, may
    // be for indefinite periods, and this will mean we are slower to error and
    // have the user fix the issue. Others, like the setup binary, are
    // transiently in use, and this wait loop will fix the issue transparently
    // for a rare performance hit.
    retry(
        Fibonacci::from_millis(1).map(jitter).take(10),
        || match fs::remove_file(path) {
            Ok(()) => OperationResult::Ok(()),
            Err(e) => match e.kind() {
                io::ErrorKind::PermissionDenied => OperationResult::Retry(e),
                _ => OperationResult::Err(e),
            },
        },
    )
    .with_context(|| RustupError::RemovingFile {
        name,
        path: PathBuf::from(path),
    })
}

pub(crate) fn ensure_file_removed(name: &'static str, path: &Path) -> anyhow::Result<()> {
    let result = remove_file(name, path);
    if let Err(err) = &result
        && let Some(retry::Error { error: e, .. }) = err.downcast_ref::<retry::Error<io::Error>>()
        && e.kind() == io::ErrorKind::NotFound
    {
        return Ok(());
    }
    result.with_context(|| RustupError::RemovingFile {
        name,
        path: PathBuf::from(path),
    })
}

pub(crate) fn read_dir(name: &'static str, path: &Path) -> anyhow::Result<fs::ReadDir> {
    fs::read_dir(path).with_context(|| RustupError::ReadingDirectory {
        name,
        path: PathBuf::from(path),
    })
}

pub(crate) fn open_browser(path: impl AsRef<OsStr>) -> anyhow::Result<()> {
    opener::open_browser(path).context("couldn't open browser")
}

#[cfg(not(windows))]
fn set_permissions(path: &Path, perms: fs::Permissions) -> anyhow::Result<()> {
    fs::set_permissions(path, perms).map_err(|e| {
        RustupError::SettingPermissions {
            p: PathBuf::from(path),
            source: e,
        }
        .into()
    })
}

pub fn file_size(path: &Path) -> anyhow::Result<u64> {
    Ok(fs::metadata(path)
        .with_context(|| RustupError::ReadingFile {
            name: "metadata for",
            path: PathBuf::from(path),
        })?
        .len())
}

pub(crate) fn make_executable(path: &Path) -> anyhow::Result<()> {
    #[allow(clippy::unnecessary_wraps)]
    #[cfg(windows)]
    fn inner(_: &Path) -> anyhow::Result<()> {
        Ok(())
    }
    #[cfg(not(windows))]
    fn inner(path: &Path) -> anyhow::Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let metadata = fs::metadata(path).map_err(|e| RustupError::SettingPermissions {
            p: PathBuf::from(path),
            source: e,
        })?;
        let mut perms = metadata.permissions();
        let mode = perms.mode();
        let new_mode = (mode & !0o777) | 0o755;

        // Check if permissions are ok already - #1638
        if mode == new_mode {
            return Ok(());
        }

        perms.set_mode(new_mode);
        set_permissions(path, perms)
    }

    inner(path)
}

pub fn current_exe() -> anyhow::Result<PathBuf> {
    env::current_exe().context(RustupError::LocatingWorkingDir)
}

pub(crate) fn format_path_for_display(path: &str) -> String {
    let unc_present = path.find(r"\\?\");

    match unc_present {
        None => path.to_owned(),
        Some(_) => path[4..].to_owned(),
    }
}

/// Removes `path` if possible, without failing.
///
/// Unlike [`remove_file`], a busy file is left alone instead of retried, since
/// callers use this for cleanup that another process may legitimately still be
/// using. Returns whether `path` is gone afterwards.
pub(crate) fn remove_file_best_effort(name: &str, path: &Path) -> bool {
    match fs::remove_file(path) {
        Ok(()) => {
            debug!(path = %path.display(), "removed {name}");
            true
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => true,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy
            ) =>
        {
            debug!(path = %path.display(), "leaving busy {name}");
            false
        }
        Err(error) => {
            warn!("could not remove {name} {}: {error}", path.display());
            false
        }
    }
}

#[cfg(target_os = "linux")]
fn copy_and_delete(name: &'static str, src: &Path, dest: &Path) -> anyhow::Result<()> {
    // https://github.com/rust-lang/rustup/issues/1239
    // This uses std::fs::copy() instead of the faster std::fs::rename() to
    // avoid cross-device link errors.
    if src.is_dir() {
        copy_dir(src, dest).and_then(|()| {
            fs::remove_dir_all(src).with_context(|| RustupError::RemovingDirectory {
                name,
                path: PathBuf::from(src),
            })
        })
    } else {
        copy_file(src, dest).and_then(|()| remove_file(name, src))
    }
}

pub fn rename(
    name: &'static str,
    src: &Path,
    dest: &Path,
    #[allow(unused_variables)] // Only used on Linux
    permit_copy_rename: bool,
) -> anyhow::Result<()> {
    // https://github.com/rust-lang/rustup/issues/1870
    // 21 fib steps from 1 sums to ~28 seconds, hopefully more than enough
    // for our previous poor performance that avoided the race condition with
    // McAfee and Norton.
    #[cfg(target_os = "linux")]
    use libc::EXDEV;
    retry(
        Fibonacci::from_millis(1).map(jitter).take(26),
        || match fs::rename(src, dest) {
            Ok(()) => OperationResult::Ok(()),
            Err(e) => match e.kind() {
                io::ErrorKind::PermissionDenied => {
                    // Renaming encountered a file in use error and is retrying.
                    // The InUse aspect is a heuristic - the OS specifies
                    // Permission denied, but as we work in users home dirs and
                    // running programs like virus scanner are known to cause this
                    // the heuristic is quite good.
                    info!("retrying renaming {} to {}", src.display(), dest.display());
                    OperationResult::Retry(e)
                }
                #[cfg(target_os = "linux")]
                _ if permit_copy_rename && Some(EXDEV) == e.raw_os_error() => {
                    match copy_and_delete(name, src, dest) {
                        Ok(()) => OperationResult::Ok(()),
                        Err(_) => OperationResult::Err(e),
                    }
                }
                _ => OperationResult::Err(e),
            },
        },
    )
    .map_err(|e| {
        RustupError::RenamingFile {
            name,
            src: PathBuf::from(src),
            dest: PathBuf::from(dest),
            source: e.error,
        }
        .into()
    })
}

pub(crate) fn delete_dir_contents_following_links(dir_path: &Path) {
    match raw::remove_dir_contents(dir_path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            warn!("unable to clean up {}: {e}", dir_path.display());
        }
        _ => {}
    }
}

pub(crate) fn buffered(path: &Path) -> anyhow::Result<BufReader<File>> {
    match File::open(path) {
        Ok(fh) => Ok(BufReader::with_capacity(8 * 1024 * 1024, fh)),
        Err(_) => Err(anyhow!(RustupError::ReadingFile {
            name: "downloaded",
            path: path.to_path_buf(),
        })),
    }
}

pub(crate) fn hex_string(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut hex = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        hex.push(char::from(DIGITS[usize::from(byte >> 4)]));
        hex.push(char::from(DIGITS[usize::from(byte & 0xf)]));
    }
    hex
}

// search user database to get home dir of euid user
#[cfg(unix)]
pub(crate) fn home_dir_from_passwd() -> Option<PathBuf> {
    use std::{
        ffi::{CStr, OsString},
        mem::MaybeUninit,
        os::unix::ffi::OsStringExt,
        ptr,
    };
    unsafe {
        let init_size = match libc::sysconf(libc::_SC_GETPW_R_SIZE_MAX) {
            -1 => 1024,
            n => n as usize,
        };
        let mut buf = Vec::with_capacity(init_size);
        let mut pwd: MaybeUninit<libc::passwd> = MaybeUninit::uninit();
        let mut pwdp = ptr::null_mut();
        match libc::getpwuid_r(
            libc::geteuid(),
            pwd.as_mut_ptr(),
            buf.as_mut_ptr(),
            buf.capacity(),
            &mut pwdp,
        ) {
            0 if !pwdp.is_null() => {
                let pwd = pwd.assume_init();
                let bytes = CStr::from_ptr(pwd.pw_dir).to_bytes().to_vec();
                let pw_dir = OsString::from_vec(bytes);
                Some(PathBuf::from(pw_dir))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;

    #[test]
    fn test_remove_file() {
        let tempdir = tempfile::Builder::new().prefix("rustup").tempdir().unwrap();
        let f_path = tempdir.path().join("f");
        File::create(&f_path).unwrap();

        assert!(f_path.exists());
        assert!(remove_file("f", &f_path).is_ok());

        assert!(!f_path.exists());
        let result = remove_file("f", &f_path);
        let err = result.unwrap_err();

        match err.downcast_ref::<RustupError>() {
            Some(RustupError::RemovingFile { name, path }) => {
                assert_eq!(*name, "f");
                assert_eq!(path.clone(), f_path);
            }
            _ => panic!("Expected an error removing file"),
        }
    }

    #[test]
    fn test_ensure_file_removed() {
        let tempdir = tempfile::Builder::new().prefix("rustup").tempdir().unwrap();
        let f_path = tempdir.path().join("f");
        File::create(&f_path).unwrap();

        assert!(f_path.exists());
        assert!(ensure_file_removed("f", &f_path).is_ok());

        assert!(!f_path.exists());
        assert!(ensure_file_removed("f", &f_path).is_ok());
    }

    #[test]
    fn test_hex_string() {
        assert_eq!(hex_string(&[]), "");
        assert_eq!(hex_string(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
        assert_eq!(
            hex_string(&Sha256::digest(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn locked_file_write_replaces_longer_contents() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut file = LockedFile::open("state", dir.path().join("state.toml"))?;
        assert_eq!(file.read()?, "");

        file.write("last_release_notified_secs = 123456\n")?;
        file.write("version = \"12\"\n")?;

        assert_eq!(file.read()?, "version = \"12\"\n");
        Ok(())
    }
}
