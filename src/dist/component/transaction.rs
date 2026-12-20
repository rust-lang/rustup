//! A transactional interface to file system operations needed by the
//! installer.
//!
//! Installation or uninstallation of a single component is done
//! within a Transaction, which supports a few simple file system
//! operations. If the Transaction is dropped without committing then
//! it will *attempt* to roll back the transaction.
//!
//! FIXME: This uses ensure_dir_exists in some places but rollback
//! does not remove any dirs created by it.

use std::{
    borrow::Cow,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, bail};
use pathdiff::diff_paths;
use tracing::{error, info, warn};

use super::obj::{ObjLock, ObjLocker};
use crate::{
    dist::{
        prefix::{InstallPrefix, InstallPrefixWithOrigin},
        temp,
    },
    errors::RustupError,
    utils::{self, raw},
};

/// A transaction is responsible for spawning a new toolchain in the toolchain directory.
///
/// The whole process of a transaction is described as follows:
/// - A transaction is created to be associated with a to-be-spawned toolchain object.
/// - A lock is acquired on the object to prevent concurrent modifications.
/// - The in-flight reference and the in-flight object is spawned in the temporary directory.
/// - When the in-flight object is fully spawned, it is moved to the heap directory.
/// - The in-flight reference is moved to the toolchain directory.
/// - The lock is released.
pub struct Transaction {
    /// The [`InstallPrefix`] indicating where the new object should be spawned.
    prefix: InstallPrefix,
    /// The original object based on which the new object is spawned.
    /// If set to `None`, it means that this transaction is a fresh installation.
    orig: Option<OsString>,
    /// The final path of the reference to be spawned.
    ref_: PathBuf,
    /// The lock acquired on the object to prevent concurrent modifications.
    /// If this is `None`, it means that the transaction has been committed.
    lock: Option<ObjLock>,
    tmp_cx: Arc<temp::Context>,
    tmp_obj: PathBuf,
    tmp_ref: PathBuf,
    pub(super) permit_copy_rename: bool,
}

impl Transaction {
    pub fn new(
        ref_: PathBuf,
        prefix: InstallPrefixWithOrigin<'_>,
        tmp_cx: Arc<temp::Context>,
        heap: &Path,
        locker: &ObjLocker,
        permit_copy_rename: bool,
    ) -> anyhow::Result<Self> {
        let ref_name = ref_
            .file_name()
            .context("when extracting base name from reference path")?;
        let ref_dir = ref_
            .parent()
            .context("when extracting parent directory from reference path")?;
        let obj = prefix
            .dest
            .path()
            .file_name()
            .context("when extracting base name from installation prefix")?;

        let Some(lock) = locker.lock(obj)? else {
            bail!(
                "object `{}` is already locked by another transaction",
                obj.display(),
            );
        };

        let tmp_dir = heap.join("tmp").join(obj);
        utils::ensure_dir_exists("object initialization directory", &tmp_dir)?;

        let tx_id = raw::random_string(8);
        let tmp_obj = tmp_dir.join(&tx_id);
        let orig = if let Some(orig) = prefix.orig
            && let Ok(true) = orig.path().try_exists()
        {
            utils::copy_dir(orig.path(), &tmp_obj)?;
            orig.path().file_name().map(|o| o.to_owned())
        } else {
            fs::create_dir(&tmp_obj)?;
            None
        };

        let ref_dir = ref_dir
            .canonicalize()
            .map_or_else(|_| Cow::Borrowed(ref_dir), Cow::Owned);
        let tmp_ref = tmp_dir.join([OsStr::new(&tx_id), ref_name].join(OsStr::new("-")));
        let ref_src = diff_paths(heap, &ref_dir)
            .context("when calculating source of toolchain reference")?
            .join(obj);
        cfg_select! {
            unix => utils::symlink_dir(&ref_src, &tmp_ref),
            windows => utils::symlink_dir_with_canonicalizer(&ref_src, &tmp_ref, |_| {
                Ok(heap.canonicalize()?.join(obj))
            }),
        }?;

        Ok(Self {
            lock: Some(lock),
            tmp_obj,
            tmp_ref,
            prefix: prefix.dest,
            orig,
            ref_,
            tmp_cx,
            permit_copy_rename,
        })
    }

    /// Commit must be called for all successful transactions. If not
    /// called the transaction will be rolled back on drop.
    pub fn commit(mut self) -> anyhow::Result<Option<OsString>> {
        let prefix = self.prefix.path();

        // TODO: Consider moving the creation of those parent directories elsewhere?
        utils::ensure_dir_exists("heap", prefix.parent().unwrap())?;
        utils::ensure_dir_exists("refs", self.ref_.parent().unwrap())?;

        // TODO: Currently, if the target object already exists, the transaction will always fail.
        // This is a good thing because we don't want to reclaim a stale object, but we need to add
        // more friendly logs prompting the user to run a manual GC.
        // On the other hand, after we move away from A/B partitioning, we must add an
        // early-returning branch for `Transaction::new()` so that existing objects can be
        // reclaimed.
        // Checking the contents of the `components` file is a solution that works on both stages,
        // but we are not doing it here since it would introduce runtime overhead.
        utils::rename(
            "toolchain object",
            &self.tmp_obj,
            prefix,
            self.permit_copy_rename,
        )?;

        let publish_ref = || {
            let (src, dest) = (&self.tmp_ref, &self.ref_);
            fs::rename(src, dest).map_err(|source| RustupError::RenamingFile {
                name: "toolchain reference",
                src: PathBuf::from(src),
                dest: PathBuf::from(dest),
                source,
            })
        };
        let result = publish_ref();

        // If `self.ref_` is not a reference but an old-style object that needs to be migrated, we
        // move the old-style object close to `self.tmp_obj` so it gets cleaned up later. Note that
        // since the object's path goes missing for a short amount of time, process safety is being
        // intentionally violated here, but it should be a good tradeoff: old-style objects being
        // real directories aren't process-safe, while everything after this migration is.
        let replace_dir_err_kind = cfg_select! {
            windows => io::ErrorKind::PermissionDenied,
            _ => io::ErrorKind::IsADirectory,
        };
        match result {
            Ok(()) => (),
            Err(RustupError::RenamingFile { source: e, .. })
                if e.kind() == replace_dir_err_kind =>
            {
                info!(
                    "retiring outdated legacy toolchain '{}', it will be temporarily unavailable",
                    self.ref_.display(),
                );
                utils::rename(
                    "legacy toolchain object",
                    &self.ref_,
                    &self.tmp_obj.with_extension("old"),
                    self.permit_copy_rename,
                )?;
                publish_ref()?;
            }
            Err(e) => return Err(e.into()),
        }

        self.lock.take();
        Ok(self.orig.take())
    }

    /// Add a file at a relative path to the install prefix. Returns a
    /// `File` that may be used to subsequently write the
    /// contents.
    pub fn add_file(&mut self, component: &str, relpath: PathBuf) -> anyhow::Result<File> {
        let abs_path = self.dest_abs_path(&relpath)?;
        File::create(&abs_path).with_context(|| {
            format!(
                "error creating file '{}' of component '{component}'",
                abs_path.display()
            )
        })
    }

    /// Copy a file to a relative path of the install prefix.
    pub fn copy_file(
        &mut self,
        component: &str,
        relpath: PathBuf,
        src: &Path,
    ) -> anyhow::Result<()> {
        let abs_path = self.dest_abs_path(&relpath)?;
        utils::copy_file(src, &abs_path).with_context(|| {
            format!(
                "error copying file '{}' of component '{component}'",
                abs_path.display()
            )
        })
    }

    /// Recursively copy a directory to a relative path of the install prefix.
    pub fn copy_dir(
        &mut self,
        component: &str,
        relpath: PathBuf,
        src: &Path,
    ) -> anyhow::Result<()> {
        let abs_path = self.dest_abs_path(&relpath)?;
        utils::copy_dir(src, &abs_path).with_context(|| {
            format!(
                "error copying directory '{}' of component '{component}'",
                abs_path.display()
            )
        })
    }

    /// Remove a file from a relative path to the install prefix.
    pub fn remove_file(&mut self, component: &str, relpath: PathBuf) -> anyhow::Result<()> {
        let abs_path = self.dest_abs_path(&relpath)?;
        if !utils::path_exists(&abs_path) {
            // If the file doesn't exist, that's fine, since we would just be deleting it anyway
            warn!(
                "failure removing component '{component}', directory does not exist: '{relpath:?}'",
            );
            return Ok(());
        }
        utils::remove_file("component", &abs_path)
    }

    /// Recursively remove a directory from a relative path of the
    /// install prefix.
    pub fn remove_dir(&mut self, component: &str, relpath: PathBuf) -> anyhow::Result<()> {
        let abs_path = self.dest_abs_path(&relpath)?;
        if !utils::path_exists(&abs_path) {
            // If the dir doesn't exist, that's fine, since we would just be deleting it anyway
            warn!(
                "failure removing component '{component}', directory does not exist: '{relpath:?}'",
            );
            return Ok(());
        }
        utils::remove_dir("component", &abs_path).with_context(|| {
            format!(
                "error removing directory '{}' of component '{component}'",
                abs_path.display()
            )
        })?;
        Ok(())
    }

    /// Create a new file with string contents at a relative path to
    /// the install prefix.
    pub fn write_file(
        &mut self,
        component: &str,
        relpath: PathBuf,
        content: String,
    ) -> anyhow::Result<()> {
        let abs_path = self.dest_abs_path(&relpath)?;
        let mut file = File::create(&abs_path).with_context(|| {
            format!(
                "error creating file '{}' of component '{component}'",
                abs_path.display()
            )
        })?;
        utils::write_str("component", &mut file, &abs_path, &content)?;
        Ok(())
    }

    /// Move a file to a relative path of the install prefix.
    pub(crate) fn move_file(
        &self,
        component: &str,
        relpath: PathBuf,
        src: &Path,
    ) -> anyhow::Result<()> {
        let abs_path = self.dest_abs_path(&relpath)?;
        utils::rename("component", src, &abs_path, self.permit_copy_rename).with_context(|| {
            format!(
                "error moving file '{}' of component '{component}'",
                abs_path.display()
            )
        })?;
        Ok(())
    }

    /// Recursively move a directory to a relative path of the install prefix.
    pub(crate) fn move_dir(
        &self,
        component: &str,
        relpath: PathBuf,
        src: &Path,
    ) -> anyhow::Result<()> {
        let abs_path = self.dest_abs_path(&relpath)?;
        utils::rename("component", src, &abs_path, self.permit_copy_rename).with_context(|| {
            format!(
                "error moving directory '{}' of component '{component}'",
                abs_path.display()
            )
        })?;
        Ok(())
    }

    /// Converts a path relative to this [`Transaction`]'s [`InstallPrefix`].
    ///
    /// # Note
    ///
    /// This function is used to map the input relative path to an absolute path in the
    /// corresponding temporary directory. It should be systematically used when an active
    /// transaction is in progress, to avoid writing files directly to the final installation
    /// prefix.
    ///
    /// However, before using this function, please consider whether you can use other methods of
    /// [`InstallPrefix`] that wrap this function instead, as we have provided some convenience
    /// methods for trivial operations to avoid having to call this function directly.
    pub(crate) fn dest_abs_path(&self, relpath: &Path) -> anyhow::Result<PathBuf> {
        assert!(relpath.is_relative());
        let abs_path = self.tmp_obj.join(relpath);
        if let Some(p) = abs_path.parent() {
            utils::ensure_dir_exists("component", p)?;
        }
        Ok(abs_path)
    }

    pub(crate) fn temp(&self) -> &temp::Context {
        &self.tmp_cx
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        if self.lock.is_none() {
            return;
        };

        info!(
            "abandoning ongoing transaction targeting '{}'",
            self.prefix.path().display()
        );
        for path in [&self.tmp_ref, &self.tmp_obj] {
            if let Err(e) = utils::remove_dir("component", path) {
                error!("{e:#}");
            }
        }
    }
}
