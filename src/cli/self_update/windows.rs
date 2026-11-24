use std::{
    borrow::Cow,
    env::split_paths,
    ffi::{OsStr, OsString},
    fmt,
    fs::{File, OpenOptions},
    io::{self, Write},
    mem,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr, thread,
    time::Duration,
};

use anyhow::{Context, anyhow};
use cc::windows_registry::{find_tool, find_vs_version};
use itertools::Itertools;
use tracing::{info, warn};
#[cfg(any(test, feature = "test"))]
use windows_registry::Value;
use windows_registry::{CURRENT_USER, HSTRING, Key};
use windows_result::WIN32_ERROR;
use windows_sys::Win32::{
    Foundation::{
        DuplicateHandle, ERROR_FILE_NOT_FOUND, ERROR_INVALID_DATA, INVALID_HANDLE_VALUE, LPARAM,
        WAIT_OBJECT_0, WPARAM,
    },
    Storage::FileSystem::{
        FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_DELETE, FILE_SHARE_READ, SYNCHRONIZE,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32, Process32First, Process32Next,
            TH32CS_SNAPPROCESS,
        },
        Threading::{
            GetCurrentProcess, GetCurrentProcessId, INFINITE, OpenProcess, WaitForSingleObject,
        },
    },
    UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutA, WM_SETTINGCHANGE,
    },
};

use super::{
    InstallOpts, report_error,
    stage::{self, PreparedUpdater, SelfUpdateLock},
};
use crate::{
    cli::{common, errors::CliError, markdown::md},
    dist::TargetTuple,
    download::DownloadOptions,
    process::{ColorableTerminal, Process},
    utils,
};

pub(crate) fn ensure_prompt(process: &Process) -> anyhow::Result<()> {
    writeln!(process.stdout().lock(),)?;
    writeln!(process.stdout().lock(), "Press the Enter key to continue.")?;
    common::read_line(process)?;
    Ok(())
}

fn choice(max: u8, process: &Process) -> anyhow::Result<Option<u8>> {
    write!(process.stdout().lock(), ">")?;

    let _ = io::stdout().flush();
    let input = common::read_line(process)?;

    let r = match str::parse(&input) {
        Ok(n) if n <= max => Some(n),
        _ => None,
    };

    writeln!(process.stdout().lock())?;
    Ok(r)
}

/// Asks the user whether they want to auto-install the Visual Studio Community.
///
/// # Returns
/// - `Some(true)` if the user wants to install automatically.
/// - `Some(false)` if the user wants to install manually.
/// - `None` if the user wants to skip the installation.
pub(crate) fn choose_vs_install(process: &Process) -> anyhow::Result<Option<bool>> {
    writeln!(
        process.stdout().lock(),
        "\n1) Quick install via the Visual Studio Community installer"
    )?;
    writeln!(
        process.stdout().lock(),
        "   (free for individuals, academic uses, and open source)."
    )?;
    writeln!(
        process.stdout().lock(),
        "\n2) Manually install the prerequisites"
    )?;
    writeln!(
        process.stdout().lock(),
        "   (for enterprise and advanced users)."
    )?;
    writeln!(
        process.stdout().lock(),
        "\n3) Don't install the prerequisites"
    )?;
    writeln!(
        process.stdout().lock(),
        "   (if you're targeting the GNU ABI).\n"
    )?;

    let choice = loop {
        if let Some(n) = choice(3, process)? {
            break n;
        }
        writeln!(process.stdout().lock(), "Select option 1, 2 or 3")?;
    };
    Ok(match choice {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    })
}

pub(super) async fn maybe_install_msvc(
    term: &mut ColorableTerminal,
    no_prompt: bool,
    quiet: bool,
    opts: &InstallOpts<'_>,
    process: &Process,
) -> anyhow::Result<()> {
    let Some(plan) = msvc_check(opts, process) else {
        return Ok(());
    };

    if no_prompt {
        warn!("installing msvc toolchain without its prerequisites");
        return Ok(());
    }

    let component = match plan {
        VsInstallPlan::Automatic { component } if !quiet => component,
        VsInstallPlan::Automatic { .. } | VsInstallPlan::Manual => {
            md(term, MSVC_MESSAGE);
            md(term, MSVC_MANUAL_INSTALL_MESSAGE);
            return continue_prompt(process);
        }
    };

    md(term, MSVC_AUTO_INSTALL_MESSAGE);
    match choose_vs_install(process)? {
        None => return Ok(()),
        Some(true) => (),
        Some(false) => {
            md(term, MSVC_MANUAL_INSTALL_MESSAGE);
            return continue_prompt(process);
        }
    };

    match try_install_msvc(component, opts, process).await {
        Err(e) => {
            // Make sure the console doesn't exit before the user can
            // see the error and give the option to continue anyway.
            report_error(&e, process);
            return continue_prompt(process);
        }
        Ok(ContinueInstall::No) => ensure_prompt(process)?,
        _ => {}
    }
    Ok(())
}

fn continue_prompt(process: &Process) -> anyhow::Result<()> {
    if !common::question_bool("\nContinue?", false, process)? {
        info!("aborting installation");
    }
    Ok(())
}

static MSVC_MESSAGE: &str = r#"# Rust Visual C++ prerequisites

Rust requires the Microsoft C++ build tools for Visual Studio 2017 or
later, but they don't seem to be installed.

"#;

static MSVC_MANUAL_INSTALL_MESSAGE: &str = r#"
You can acquire the build tools by installing Microsoft Visual Studio.

    https://visualstudio.microsoft.com/downloads/

Check the box for "Desktop development with C++" which will ensure that the
needed components are installed. If your locale language is not English,
then additionally check the box for English under Language packs.

For more details see:

    https://rust-lang.github.io/rustup/installation/windows-msvc.html

_Install the C++ build tools before proceeding_.

If you will be targeting the GNU ABI or otherwise know what you are
doing then it is fine to continue installation without the build
tools, but otherwise, install the C++ build tools before proceeding.
"#;

static MSVC_AUTO_INSTALL_MESSAGE: &str = r#"# Rust Visual C++ prerequisites

Rust requires a linker and Windows API libraries but they don't seem to be available.

These components can be acquired through a Visual Studio installer.

"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VsInstallPlan {
    Automatic { component: &'static str },
    Manual,
}

impl VsInstallPlan {
    pub(crate) fn new(host_tuple: &str, has_any_vs: bool) -> Self {
        // Only try an automatic install if no Visual Studio is installed at all
        // and we know which MSVC tools component to install for this host.
        if has_any_vs {
            return Self::Manual;
        }
        let component = match host_tuple.split('-').next() {
            Some("x86_64" | "i686") => "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            Some("aarch64") => "Microsoft.VisualStudio.Component.VC.Tools.ARM64",
            _ => return Self::Manual,
        };
        Self::Automatic { component }
    }
}

// Provide guidance about setting up MSVC if it doesn't appear to be
// installed
pub(crate) fn msvc_check(opts: &InstallOpts<'_>, process: &Process) -> Option<VsInstallPlan> {
    // Test suite skips this since it's env dependent
    if process.var("RUSTUP_INIT_SKIP_MSVC_CHECK").is_ok() {
        return None;
    }

    let host_tuple = if let Some(tuple) = opts.default_host_tuple.as_ref() {
        tuple.to_owned()
    } else {
        TargetTuple::from_host_or_build(process).to_string()
    };
    let installing_msvc = host_tuple.contains("msvc");
    let have_msvc = find_tool(&host_tuple, "cl.exe").is_some();
    if installing_msvc && !have_msvc {
        // Visual Studio build tools are required.
        let has_any_vs = find_vs_version().is_ok();
        Some(VsInstallPlan::new(&host_tuple, has_any_vs))
    } else {
        None
    }
}

#[derive(Debug, Eq, PartialEq)]
struct VsInstallError(i32);
impl std::error::Error for VsInstallError {}
impl fmt::Display for VsInstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // See https://docs.microsoft.com/en-us/visualstudio/install/use-command-line-parameters-to-install-visual-studio?view=vs-2022#error-codes
        let message = match self.0 {
            740 => "elevation required",
            1001 => "Visual Studio installer process is running",
            1003 => "Visual Studio is in use",
            1602 => "operation was canceled",
            1618 => "another installation running",
            1641 => "operation completed successfully, and reboot was initiated",
            3010 => {
                "operation completed successfully, but install requires reboot before it can be used"
            }
            5003 => "bootstrapper failed to download installer",
            5004 => "operation was canceled",
            5005 => "bootstrapper command-line parse error",
            5007 => "operation was blocked - the computer does not meet the requirements",
            8001 => "Visual Studio on ARM64 requires Windows 11",
            8002 => "background download precheck failure",
            8003 => "out of support selectable failure",
            8004 => "target directory failure",
            8005 => "verifying source payloads failure",
            8006 => "Visual Studio processes running",
            -1073720687 => "connectivity failure",
            -1073741510 => "Microsoft Visual Studio Installer was terminated",
            _ => "error installing Visual Studio",
        };
        write!(f, "{} (exit code {})", message, self.0)
    }
}
impl VsInstallError {
    const REBOOTING_NOW: Self = Self(1641);
    const REBOOT_REQUIRED: Self = Self(3010);
}

pub(crate) enum ContinueInstall {
    Yes,
    No,
}

/// Tries to install the needed Visual Studio components.
///
/// Returns `Ok(ContinueInstall::No)` if installing Visual Studio was successful
/// but the rustup install should not be continued at this time.
pub(crate) async fn try_install_msvc(
    component: &str,
    opts: &InstallOpts<'_>,
    process: &Process,
) -> anyhow::Result<ContinueInstall> {
    // download the installer
    let visual_studio_url = utils::parse_url("https://aka.ms/vs/18/stable/vs_community.exe")?;

    let tempdir = tempfile::Builder::new()
        .prefix("rustup-visualstudio")
        .tempdir()
        .context("error creating temp directory")?;

    let visual_studio = tempdir.path().join("vs_setup.exe");

    info!("downloading Visual Studio installer");
    DownloadOptions::try_from(process)?
        .start(&visual_studio_url, &visual_studio)
        .download()
        .await?;

    // Run the installer. Arguments are documented at:
    // https://docs.microsoft.com/en-us/visualstudio/install/use-command-line-parameters-to-install-visual-studio
    let mut cmd = Command::new(visual_studio);
    cmd.arg("--wait")
        // Display an interactive GUI focused on installing just the selected components.
        .arg("--focusedUi")
        // Add the English language pack
        .args(["--addProductLang", "En-us"])
        // Add the linker and C runtime libraries for the host architecture.
        .args(["--add", component]);

    // It's possible an earlier or later version of the Windows SDK has been
    // installed separately from Visual Studio so installing it can be skipped.
    if !has_windows_sdk_libs(process) {
        cmd.args([
            "--add",
            "Microsoft.VisualStudio.Component.Windows11SDK.26100",
        ]);
    }
    info!("running the Visual Studio install");
    info!("rustup will continue once Visual Studio installation is complete\n");
    let exit_status = cmd
        .spawn()
        .and_then(|mut child| child.wait())
        .context("error running Visual Studio installer")?;

    if exit_status.success() {
        Ok(ContinueInstall::Yes)
    } else {
        match VsInstallError(exit_status.code().unwrap()) {
            err @ VsInstallError::REBOOT_REQUIRED => {
                // A reboot is required but the user opted to delay it.
                warn!("{}", err);
                Ok(ContinueInstall::Yes)
            }
            err @ VsInstallError::REBOOTING_NOW => {
                // The user is wanting to reboot right now, so we should
                // not continue the install.
                warn!("{}", err);
                info!("\nRun rustup-init after restart to continue install");
                Ok(ContinueInstall::No)
            }
            err => {
                // It's possible that the installer returned a non-zero exit code
                // even though the required components were successfully installed.
                // In that case we warn about the error but continue on.
                let have_msvc = msvc_check(opts, process).is_none();
                let has_libs = has_windows_sdk_libs(process);
                if have_msvc && has_libs {
                    warn!("Visual Studio is installed but a problem occurred during installation");
                    warn!("{}", err);
                    Ok(ContinueInstall::Yes)
                } else {
                    Err(err).context("failed to install Visual Studio")
                }
            }
        }
    }
}

fn has_windows_sdk_libs(process: &Process) -> bool {
    if let Some(paths) = process.var_os("lib") {
        for mut path in split_paths(&paths) {
            path.push("kernel32.lib");
            if path.exists() {
                return true;
            }
        }
    };
    false
}

/// Run by rustup-gc-$num.exe to finish uninstalling after the parent exits.
#[tracing::instrument(level = "trace")]
pub fn complete_windows_uninstall(process: &Process) -> anyhow::Result<utils::ExitCode> {
    let uninstall = wait_for_parent(process).and_then(|()| {
        let no_modify_path = process.var_os(GC_MODIFY_PATH).as_deref() != Some(OsStr::new("1"));
        let cargo_home = process.cargo_home()?;

        remove_uninstall_registry_entry(process)?;
        let rustup_bin = process.bin_home()?;
        let cargo_bin = cargo_home.join("bin");
        for bin_home in [&rustup_bin, &cargo_bin].into_iter().dedup() {
            super::clean_bin_home(bin_home)?;
            if !no_modify_path && !bin_home.try_exists()? {
                remove_from_path(bin_home, process)?;
            }
        }

        if !process.use_category_home() {
            super::clean_cargo_home(&cargo_home)?;
        }

        Ok(())
    });

    // Now, run a *system* binary to inherit the DELETE_ON_CLOSE
    // handle to *this* process, then exit. The OS will delete the gc
    // exe when it exits. Do this even if uninstalling failed.
    // Leave stdin inherited so the standard library passes GC's delete-on-close
    // handle to the cleanup child without raw handle APIs.
    let cleanup = Command::new("net")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context(CliError::WindowsUninstallMadness);

    // Preserve the original uninstall error if starting cleanup also failed.
    uninstall?;
    cleanup?;
    Ok(utils::ExitCode(0))
}

/// Starts a helper that calls `wait_for_parent` before replacing or deleting files.
pub(super) fn spawn_with_parent_handle(command: &mut Command) -> io::Result<Child> {
    let mut parent = ptr::null_mut();
    // SAFETY: GetCurrentProcess is valid for this call, and parent is writable.
    // Duplicate the pseudo-handle into a real, inheritable SYNCHRONIZE handle.
    let duplicated = unsafe {
        let current = GetCurrentProcess();
        DuplicateHandle(current, current, current, &mut parent, SYNCHRONIZE, 1, 0)
    };
    if duplicated == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: DuplicateHandle succeeded and ownership has not been transferred yet.
    let parent = unsafe { OwnedHandle::from_raw_handle(parent) };

    // Keep our handle open until spawn returns; the child then owns its inherited copy.
    command
        .env(PARENT_HANDLE, (parent.as_raw_handle() as usize).to_string())
        .spawn()
}

fn wait_for_parent(process: &Process) -> anyhow::Result<()> {
    let Some(parent) = process.var_opt(PARENT_HANDLE)? else {
        return wait_for_parent_legacy();
    };
    let parent = parent.parse::<usize>()? as RawHandle;
    // SAFETY: spawn_with_parent_handle transfers a dedicated inherited process handle.
    // This is its only Rust owner in the helper, which calls this function once.
    let parent = unsafe { OwnedHandle::from_raw_handle(parent) };
    // SAFETY: parent keeps the inherited SYNCHRONIZE handle open throughout the wait.
    if unsafe { WaitForSingleObject(parent.as_raw_handle(), INFINITE) } != WAIT_OBJECT_0 {
        return Err(io::Error::last_os_error()).context("failed to wait for parent process");
    }
    Ok(())
}

// Compatibility with launchers which do not pass a parent process handle.
// TODO: Delete this when it's suitable.
fn wait_for_parent_legacy() -> anyhow::Result<()> {
    unsafe {
        // Take a snapshot of system processes, one of which is ours
        // and contains our parent's pid
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            let err = io::Error::last_os_error();
            return Err(err).context(CliError::WindowsUninstallMadness);
        }

        let snapshot = OwnedHandle::from_raw_handle(snapshot);

        let mut entry: PROCESSENTRY32 = mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32>() as u32;

        // Iterate over system processes looking for ours
        let success = Process32First(snapshot.as_raw_handle(), &mut entry);
        if success == 0 {
            let err = io::Error::last_os_error();
            return Err(err).context(CliError::WindowsUninstallMadness);
        }

        let this_pid = GetCurrentProcessId();
        while entry.th32ProcessID != this_pid {
            let success = Process32Next(snapshot.as_raw_handle(), &mut entry);
            if success == 0 {
                let err = io::Error::last_os_error();
                return Err(err).context(CliError::WindowsUninstallMadness);
            }
        }

        // FIXME: Using the process ID exposes a race condition
        // wherein the parent process already exited and the OS
        // reassigned its ID.
        let parent_id = entry.th32ParentProcessID;

        // Get a handle to the parent process
        let parent = OpenProcess(SYNCHRONIZE, 0, parent_id);
        if parent.is_null() {
            // This just means the parent has already exited.
            return Ok(());
        }

        let parent = OwnedHandle::from_raw_handle(parent);

        // Wait for our parent to exit
        let res = WaitForSingleObject(parent.as_raw_handle(), INFINITE);

        if res != WAIT_OBJECT_0 {
            let err = io::Error::last_os_error();
            return Err(err).context(CliError::WindowsUninstallMadness);
        }
    }

    Ok(())
}

pub(crate) fn add_to_path(process: &Process) -> anyhow::Result<()> {
    let new_path = _with_path_rustup_bin(_add_to_path, process)?;
    _apply_new_path(new_path, process)
}

fn _apply_new_path(new_path: Option<HSTRING>, process: &Process) -> anyhow::Result<()> {
    let Some(new_path) = new_path else {
        return Ok(()); // No need to set the path
    };

    let environment = process.registry_environment_key()?;

    if new_path.is_empty() {
        environment.remove_value("PATH")?;
    } else {
        environment.set_expand_hstring("PATH", &new_path)?;
    }

    // Tell other processes to update their environment
    #[allow(clippy::unnecessary_cast)]
    unsafe {
        SendMessageTimeoutA(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0 as WPARAM,
            c"Environment".as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            5000,
            ptr::null_mut(),
        );
    }

    Ok(())
}

// Get the windows PATH variable out of the registry as a String. If
// this returns None then the PATH variable is not a string and we
// should not mess with it.
fn get_windows_path_var(process: &Process) -> anyhow::Result<Option<HSTRING>> {
    let environment = process
        .registry_environment_key()
        .context("Failed opening Environment key")?;

    let reg_value = environment.get_hstring("PATH");
    match reg_value {
        Ok(val) => Ok(Some(val)),
        Err(e) if e.code() == WIN32_ERROR(ERROR_INVALID_DATA).to_hresult() => {
            warn!(
                "the registry key HKEY_CURRENT_USER\\Environment\\PATH is not a string. \
                   Not modifying the PATH variable"
            );
            Ok(None)
        }
        Err(e) if e.code() == WIN32_ERROR(ERROR_FILE_NOT_FOUND).to_hresult() => {
            Ok(Some(HSTRING::new()))
        }
        Err(e) => Err(e).context(CliError::WindowsUninstallMadness),
    }
}

// Returns None if the existing old_path does not need changing, otherwise
// prepends the path_str to old_path, handling empty old_path appropriately.
fn _add_to_path(old_path: HSTRING, path_str: HSTRING) -> Option<HSTRING> {
    if old_path.is_empty() {
        Some(path_str)
    } else if old_path
        .split(|&c| c == PATH_SEPARATOR)
        .any(|path| *path == *path_str)
    {
        None
    } else {
        let mut new_path = path_str.to_os_string();
        new_path.push(";");
        new_path.push(old_path.to_os_string());
        Some(HSTRING::from(new_path))
    }
}

// Returns the updated PATH string with empty entries and all entries equal to
// path_str removed, or None if the contents are unchanged.
fn _remove_from_path(old_path: HSTRING, path_str: HSTRING) -> Option<HSTRING> {
    let new_path = Itertools::intersperse(
        old_path
            .split(|&c| c == PATH_SEPARATOR)
            .filter(|path| !path.is_empty() && **path != *path_str),
        &[PATH_SEPARATOR],
    )
    .flatten()
    .copied()
    .collect::<Vec<_>>();
    (new_path != *old_path).then(|| HSTRING::from_wide(&new_path))
}

const PATH_SEPARATOR: u16 = b';' as u16;

fn _with_path_rustup_bin<F>(f: F, process: &Process) -> anyhow::Result<Option<HSTRING>>
where
    F: FnOnce(HSTRING, HSTRING) -> Option<HSTRING>,
{
    let windows_path = get_windows_path_var(process)?;
    let path_str = process.bin_home()?;
    Ok(windows_path.and_then(|old_path| f(old_path, HSTRING::from(path_str.as_path()))))
}

fn remove_from_path(bin_home: &Path, process: &Process) -> anyhow::Result<()> {
    let windows_path = get_windows_path_var(process)?;
    let new_path =
        windows_path.and_then(|old_path| _remove_from_path(old_path, HSTRING::from(bin_home)));
    _apply_new_path(new_path, process)
}

const RUSTUP_UNINSTALL_ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustup";

impl Process {
    fn registry_sub_key_path<'a>(&self, sub_key: &'a str) -> Cow<'a, str> {
        #[cfg(any(test, feature = "test"))]
        if let Ok(test_id) = self.var(RUSTUP_REGISTRY_TEST_ID) {
            return Cow::Owned(format!(r"RustupTest-{test_id}\{sub_key}"));
        }

        Cow::Borrowed(sub_key)
    }

    fn registry_key(&self, sub_key: &str, parent: &Key) -> windows_registry::Result<Key> {
        let mut options = parent.options();
        options.read().write().create();

        #[cfg(any(test, feature = "test"))]
        if self.var(RUSTUP_REGISTRY_TEST_ID).is_ok() {
            options.volatile();
        }

        options.open(self.registry_sub_key_path(sub_key))
    }

    fn registry_environment_key(&self) -> windows_registry::Result<Key> {
        self.registry_key("Environment", CURRENT_USER)
    }
}

fn rustup_uninstall_registry_key(process: &Process) -> anyhow::Result<Key> {
    process
        .registry_key(RUSTUP_UNINSTALL_ENTRY, CURRENT_USER)
        .context("Failed creating uninstall key")
}

pub(crate) fn update_uninstall_registry_display_version(
    version: &str,
    process: &Process,
) -> anyhow::Result<()> {
    rustup_uninstall_registry_key(process)?
        .set_string("DisplayVersion", version)
        .context("Failed to set `DisplayVersion`")
}

pub(crate) fn add_uninstall_registry_entry(process: &Process) -> anyhow::Result<()> {
    let key = rustup_uninstall_registry_key(process)?;

    // Don't overwrite registry if Rustup is already installed
    let prev = key.get_hstring("UninstallString");
    if let Ok(s) = prev {
        let mut path = PathBuf::from(s.to_os_string());
        path.pop();
        if path.exists() {
            return Ok(());
        }
    }

    let path = process.bin_home()?.join("rustup.exe");
    let mut uninstall_cmd = OsString::from("\"");
    uninstall_cmd.push(path);
    uninstall_cmd.push("\" self uninstall");

    key.set_hstring("UninstallString", &HSTRING::from(uninstall_cmd))
        .context("Failed to set `UninstallString`")?;
    key.set_string("DisplayName", "Rustup: the Rust toolchain installer")
        .context("Failed to set `DisplayName`")?;
    update_uninstall_registry_display_version(env!("CARGO_PKG_VERSION"), process)?;

    Ok(())
}

pub(crate) fn remove_uninstall_registry_entry(process: &Process) -> anyhow::Result<()> {
    match CURRENT_USER.remove_tree(process.registry_sub_key_path(RUSTUP_UNINSTALL_ENTRY)) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == WIN32_ERROR(ERROR_FILE_NOT_FOUND).to_hresult() => Ok(()),
        Err(e) => Err(anyhow!(e)),
    }
}

pub(super) fn run_update(
    prepared_updater: PreparedUpdater,
    _process: &Process,
) -> anyhow::Result<utils::ExitCode> {
    prepared_updater.spawn_replacer()?;

    Ok(utils::ExitCode(0))
}

pub(crate) fn self_replace(process: &Process) -> anyhow::Result<utils::ExitCode> {
    wait_for_parent(process)?;
    let self_update_lock = SelfUpdateLock::lock(process)?;
    let result = process
        .bin_home()
        .map_err(anyhow::Error::from)
        .and_then(|bin_home| {
            self_update_lock.install_bins(&bin_home, super::force_hard_links(process))?;
            update_uninstall_registry_display_version(env!("CARGO_PKG_VERSION"), process)
        });
    stage::mark_result(result.is_ok(), process);
    result?;

    Ok(utils::ExitCode(0))
}

// Spawn a temporary rustup-gc-$random.exe to finish Windows uninstall
// after the original rustup.exe process exits. On Unix, the running
// executable can be deleted directly. On Windows you can't delete files
// while they are open, like when they are running.
//
// Here's what we're going to do:
// - Copy the running rustup.exe to a temporary file in
//   the system temporary directory as rustup-gc-$random.exe.
// - Open the gc exe with the FILE_FLAG_DELETE_ON_CLOSE and
//   FILE_SHARE_DELETE flags. This is going to be the last
//   file to remove, and the OS is going to do it for us.
//   Pass this handle as stdin so the standard library manages inheritance.
//   GC does not read stdin; it uses it only to carry the deletion handle.
// - Run the gc exe, which waits for the original rustup.exe
//   process to close, then deletes CARGO_HOME. This process
//   has inherited a FILE_FLAG_DELETE_ON_CLOSE handle to itself.
// - Finally, spawn yet another system binary inheriting stdin,
//   so *it* inherits the FILE_FLAG_DELETE_ON_CLOSE handle to
//   the gc exe. If the gc exe exits before the system exe then at
//   last it will be deleted when the handle closes.
//
// This is the DELETE_ON_CLOSE method from
// https://www.catch22.net/tuts/win32/self-deleting-executables
//
// ... which doesn't actually work because Windows won't really
// delete a FILE_FLAG_DELETE_ON_CLOSE process when it exits.
//
// .. augmented with this SO answer
// https://stackoverflow.com/questions/10319526/understanding-a-self-deleting-program-in-c
pub(crate) fn spawn_uninstall_gc(no_modify_path: bool) -> anyhow::Result<()> {
    // Copy the running executable so GC does not depend on the installed copy.
    let rustup_path = utils::current_exe()?;
    let mut source = File::open(&rustup_path)
        .with_context(|| format!("could not open rustup '{}'", rustup_path.display()))?;
    // Use the system temporary directory so GC creation does not require
    // write access to CARGO_HOME's parent.
    let mut gc_file = tempfile::Builder::new()
        .prefix("rustup-gc-")
        .suffix(".exe")
        .tempfile()
        .context("error creating temporary GC executable")?;
    // `io::copy` writes its contents into this independent regular file,
    // so DELETE_ON_CLOSE applies to the GC copy rather than the source target.
    io::copy(&mut source, gc_file.as_file_mut())
        .with_context(|| format!("could not copy rustup from '{}'", rustup_path.display()))?;
    // Close the write handle before opening the executable for reading.
    let gc_exe = gc_file.into_temp_path();
    // OpenOptions preserves the read, sharing and delete-on-close flags while
    // letting File own the handle until it is passed to Command below.
    let gc_handle = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
        .open(&gc_exe)
        .context(CliError::WindowsUninstallMadness)?;

    // Transfer cleanup to Windows only after the DELETE_ON_CLOSE handle is
    // open. Until then, TempPath attempts cleanup if preparation fails.
    let gc_exe = gc_exe.keep()?;

    let mut command = Command::new(gc_exe);
    command
        .stdin(gc_handle)
        .env(GC_MODIFY_PATH, if no_modify_path { "0" } else { "1" });
    spawn_with_parent_handle(&mut command).context(CliError::WindowsUninstallMadness)?;

    // Command retains the deletion handle after spawn; keep it alive through the sleep.
    // The catch 22 article says we must sleep here to give
    // Windows a chance to bump the processes file reference
    // count. acrichto though is in disbelief and *demanded* that
    // we not insert a sleep. If Windows failed to uninstall
    // correctly it is because of him.

    // (.. and months later acrichto owes me a beer).
    thread::sleep(Duration::from_millis(100));

    Ok(())
}

// The rustup-gc executable cannot accept normal function call here,
// so we use env var here, notifying it if we need to remove $CARGO_HOME/bin from $PATH
const GC_MODIFY_PATH: &str = "RUSTUP_GC_MODIFY_PATH";

// Decimal value of the process handle inherited by GC or the self-replacer.
// Older launchers omit it, so their helpers use PID lookup instead.
const PARENT_HANDLE: &str = "RUSTUP_PARENT_HANDLE";

/// Environment variable carrying the per-test registry ID.
#[cfg(any(test, feature = "test"))]
pub const RUSTUP_REGISTRY_TEST_ID: &str = "RUSTUP_REGISTRY_TEST_ID";

#[cfg(any(test, feature = "test"))]
pub fn get_path(test_id: &str) -> anyhow::Result<Option<Value>> {
    USER_PATH.get(test_id, CURRENT_USER)
}

#[cfg(any(test, feature = "test"))]
pub const USER_PATH: RegistryValueId = RegistryValueId {
    sub_key: "Environment",
    value_name: "PATH",
};

#[cfg(any(test, feature = "test"))]
pub struct RegistryValueId {
    pub sub_key: &'static str,
    pub value_name: &'static str,
}

#[cfg(any(test, feature = "test"))]
impl RegistryValueId {
    pub fn get(&self, test_id: &str, parent: &Key) -> anyhow::Result<Option<Value>> {
        let mut options = parent.options();
        options.read().write().create().volatile();
        let sub_key = options.open(format!(r"RustupTest-{test_id}\{}", self.sub_key))?;
        match sub_key.get_value(self.value_name) {
            Ok(val) => Ok(Some(val)),
            Err(e) if e.code() == WIN32_ERROR(ERROR_FILE_NOT_FOUND).to_hresult() => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn set(&self, new: Option<&Value>, test_id: &str, parent: &Key) -> anyhow::Result<()> {
        let mut options = parent.options();
        options.read().write().create().volatile();
        let sub_key = options.open(format!(r"RustupTest-{test_id}\{}", self.sub_key))?;
        match new {
            Some(new) => Ok(sub_key.set_value(self.value_name, new)?),
            None => match sub_key.remove_value(self.value_name) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == WIN32_ERROR(ERROR_FILE_NOT_FOUND).to_hresult() => Ok(()),
                Err(e) => Err(e.into()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, os::windows::ffi::OsStringExt};

    use windows_registry::Type;

    use super::*;
    use crate::{process::TestProcess, test::test_id};

    fn test_process(test_id: &str) -> TestProcess {
        let vars: HashMap<String, String> = [
            ("HOME".to_string(), "/unused".to_string()),
            (RUSTUP_REGISTRY_TEST_ID.to_string(), test_id.to_owned()),
        ]
        .into_iter()
        .collect();
        TestProcess::with_vars(vars)
    }

    fn clear_path(environment: &Key) {
        match environment.remove_value("PATH") {
            Ok(()) => {}
            Err(e) if e.code() == WIN32_ERROR(ERROR_FILE_NOT_FOUND).to_hresult() => {}
            Err(e) => panic!("failed to clear PATH: {e}"),
        }
    }

    #[test]
    fn vs_install_plan_new() {
        const X64: VsInstallPlan = VsInstallPlan::Automatic {
            component: "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
        };
        const ARM64: VsInstallPlan = VsInstallPlan::Automatic {
            component: "Microsoft.VisualStudio.Component.VC.Tools.ARM64",
        };
        for (host, has_any_vs, expected) in [
            ("x86_64-pc-windows-msvc", false, X64),
            ("x86_64-pc-windows-msvc", true, VsInstallPlan::Manual),
            ("i686-pc-windows-msvc", false, X64),
            ("i686-pc-windows-msvc", true, VsInstallPlan::Manual),
            ("aarch64-pc-windows-msvc", false, ARM64),
            ("aarch64-pc-windows-msvc", true, VsInstallPlan::Manual),
            ("i586-pc-windows-msvc", false, VsInstallPlan::Manual),
            ("thumbv7a-pc-windows-msvc", false, VsInstallPlan::Manual),
        ] {
            assert_eq!(VsInstallPlan::new(host, has_any_vs), expected, "{host}");
        }
    }

    #[test]
    fn legacy_mode_uninstall_uses_cargo_bin() {
        let cwd = std::env::current_dir().unwrap();
        let cargo_home = cwd.join("cargo home");
        let tp = TestProcess::with_vars(HashMap::from([
            (RUSTUP_REGISTRY_TEST_ID.to_owned(), test_id()),
            (
                "CARGO_HOME".to_owned(),
                cargo_home.to_str().unwrap().to_owned(),
            ),
            ("RUSTUP_USE_CATEGORY_HOME".to_owned(), "0".to_owned()),
        ]));
        add_uninstall_registry_entry(&tp.process).unwrap();
        assert_eq!(
            rustup_uninstall_registry_key(&tp.process)
                .unwrap()
                .get_string("UninstallString")
                .unwrap(),
            format!(
                "\"{}\" self uninstall",
                cargo_home.join("bin").join("rustup.exe").display()
            )
        );
    }

    #[test]
    fn category_mode_uninstall_uses_rustup_bin() {
        let cwd = std::env::current_dir().unwrap();
        let cargo_home = cwd.join("cargo home");
        let bin_home = cwd.join("category bin");
        let tp = TestProcess::with_vars(HashMap::from([
            (RUSTUP_REGISTRY_TEST_ID.to_owned(), test_id()),
            (
                "CARGO_HOME".to_owned(),
                cargo_home.to_str().unwrap().to_owned(),
            ),
            (
                "RUSTUP_BIN_HOME".to_owned(),
                bin_home.to_str().unwrap().to_owned(),
            ),
            ("RUSTUP_USE_CATEGORY_HOME".to_owned(), "1".to_owned()),
        ]));
        add_uninstall_registry_entry(&tp.process).unwrap();
        assert_eq!(
            rustup_uninstall_registry_key(&tp.process)
                .unwrap()
                .get_string("UninstallString")
                .unwrap(),
            format!(
                "\"{}\" self uninstall",
                bin_home.join("rustup.exe").display()
            )
        );
    }

    #[test]
    fn windows_registry_isolated_per_test_id() {
        let first_id = test_id();
        let second_id = test_id();
        let first = test_process(&first_id);
        let second = test_process(&second_id);
        let first_value = Value::from("first");
        let second_value = Value::from("second");

        USER_PATH
            .set(Some(&first_value), &first_id, CURRENT_USER)
            .unwrap();
        USER_PATH
            .set(Some(&second_value), &second_id, CURRENT_USER)
            .unwrap();

        assert_eq!(
            first
                .process
                .registry_environment_key()
                .unwrap()
                .get_hstring("PATH")
                .unwrap(),
            HSTRING::from("first")
        );
        assert_eq!(
            second
                .process
                .registry_environment_key()
                .unwrap()
                .get_hstring("PATH")
                .unwrap(),
            HSTRING::from("second")
        );

        let programs_version = RegistryValueId {
            sub_key: RUSTUP_UNINSTALL_ENTRY,
            value_name: "DisplayVersion",
        };
        programs_version
            .set(Some(&first_value), &first_id, CURRENT_USER)
            .unwrap();
        assert_eq!(
            programs_version.get(&first_id, CURRENT_USER).unwrap(),
            Some(first_value)
        );
        assert_eq!(
            programs_version.get(&second_id, CURRENT_USER).unwrap(),
            None
        );
    }

    #[test]
    fn windows_registry_cleanup_is_idempotent() {
        let test_id = test_id();
        let tp = test_process(&test_id);

        remove_uninstall_registry_entry(&tp.process).unwrap();
    }

    #[test]
    fn windows_install_does_not_add_path_twice() {
        assert_eq!(
            None,
            _add_to_path(
                HSTRING::from(r"c:\users\example\.cargo\bin;foo"),
                HSTRING::from(r"c:\users\example\.cargo\bin")
            )
        );
    }

    #[test]
    fn windows_path_does_not_match_similar_entries() {
        let target = HSTRING::from(r"C:\tools\bin");
        let similar_paths = HSTRING::from(r"C:\first;C:\tools\bin-extra;XC:\tools\bin;C:\last");
        assert_eq!(
            Some(HSTRING::from(
                r"C:\tools\bin;C:\first;C:\tools\bin-extra;XC:\tools\bin;C:\last"
            )),
            _add_to_path(similar_paths.clone(), target.clone())
        );
        assert_eq!(
            None,
            _remove_from_path(similar_paths.clone(), target.clone())
        );

        let old_path =
            HSTRING::from(r"C:\first;C:\tools\bin-extra;XC:\tools\bin;C:\tools\bin;C:\last");
        assert_eq!(None, _add_to_path(old_path.clone(), target.clone()));
        assert_eq!(Some(similar_paths), _remove_from_path(old_path, target));
    }

    #[test]
    fn windows_uninstall_removes_empty_path_entries() {
        for (old_path, expected) in [
            ("foo;", Some("")),
            (";foo;bar;", Some("bar")),
            ("first;;foo;;last", Some("first;last")),
            (";bar;", Some("bar")),
            ("", None),
        ] {
            assert_eq!(
                expected.map(HSTRING::from),
                _remove_from_path(HSTRING::from(old_path), HSTRING::from("foo")),
                "PATH: {old_path}"
            );
        }
    }

    #[test]
    fn windows_handle_non_unicode_path() {
        let initial_path = vec![
            0xD800, // leading surrogate
            0x0101, // bogus trailing surrogate
            0x0000, // null
        ];
        let cargo_home = r"c:\users\example\.cargo\bin";
        let mut final_path = OsString::from(cargo_home);
        final_path.push(";");
        final_path.push(OsString::from_wide(&initial_path));

        assert_eq!(
            final_path,
            _add_to_path(HSTRING::from_wide(&initial_path), HSTRING::from(cargo_home)).unwrap()
        );
        assert_eq!(
            HSTRING::from_wide(&initial_path),
            _remove_from_path(HSTRING::from(final_path), HSTRING::from(cargo_home)).unwrap()
        );
    }

    #[test]
    fn windows_path_regkey_type() {
        // per issue #261, setting PATH should use REG_EXPAND_SZ.
        let test_id = test_id();
        let tp = test_process(&test_id);
        let environment = tp.process.registry_environment_key().unwrap();
        clear_path(&environment);

        {
            // Can't compare the Results as Eq isn't derived; thanks error-chain.
            #![allow(clippy::unit_cmp)]
            assert_eq!(
                (),
                _apply_new_path(Some(HSTRING::from("foo")), &tp.process).unwrap()
            );
        }
        let environment = tp.process.registry_environment_key().unwrap();
        let path = environment.get_value("PATH").unwrap();
        let path_hstring = environment.get_hstring("PATH").unwrap();
        assert_eq!(path.ty(), Type::ExpandString);
        assert_eq!(HSTRING::from("foo"), path_hstring);
    }

    #[test]
    fn windows_path_delete_key_when_empty() {
        // during uninstall the PATH key may end up empty; if so we should
        // delete it.
        let test_id = test_id();
        let tp = test_process(&test_id);
        let environment = tp.process.registry_environment_key().unwrap();
        environment
            .set_expand_hstring("PATH", &HSTRING::from("foo"))
            .unwrap();

        {
            // Can't compare the Results as Eq isn't derived; thanks error-chain.
            #![allow(clippy::unit_cmp)]
            assert_eq!(
                (),
                _apply_new_path(Some(HSTRING::new()), &tp.process).unwrap()
            );
        }
        let reg_value = environment.get_value("PATH");
        match reg_value {
            Ok(_) => panic!("key not deleted"),
            Err(e) if e.code() == WIN32_ERROR(ERROR_FILE_NOT_FOUND).to_hresult() => {}
            Err(e) => panic!("error {e}"),
        }
    }

    #[test]
    fn windows_doesnt_mess_with_a_non_string_path() {
        let test_id = test_id();
        // This writes an error, so we want a sink for it.
        let tp = test_process(&test_id);

        let environment = tp.process.registry_environment_key().unwrap();
        environment
            .set_bytes("PATH", Type::Bytes, &[0x12, 0x34])
            .unwrap();
        // Ok(None) signals no change to the PATH setting layer
        assert_eq!(
            None,
            _with_path_rustup_bin(|_, _| panic!("called"), &tp.process).unwrap()
        );

        assert_eq!(
            r"warn: the registry key HKEY_CURRENT_USER\Environment\PATH is not a string. Not modifying the PATH variable
",
            String::from_utf8(tp.stderr()).unwrap()
        );
    }

    #[test]
    fn windows_treat_missing_path_as_empty() {
        // during install the PATH key may be missing; treat it as empty
        let test_id = test_id();
        let tp = test_process(&test_id);
        let environment = tp.process.registry_environment_key().unwrap();
        clear_path(&environment);

        assert_eq!(
            Some(HSTRING::new()),
            get_windows_path_var(&tp.process).unwrap()
        );
    }

    #[test]
    fn windows_uninstall_removes_semicolon_from_path_prefix() {
        assert_eq!(
            HSTRING::from("foo"),
            _remove_from_path(
                HSTRING::from(r"c:\users\example\.cargo\bin;foo"),
                HSTRING::from(r"c:\users\example\.cargo\bin"),
            )
            .unwrap()
        )
    }

    #[test]
    fn windows_uninstall_removes_semicolon_from_path_suffix() {
        assert_eq!(
            HSTRING::from("foo"),
            _remove_from_path(
                HSTRING::from(r"foo;c:\users\example\.cargo\bin"),
                HSTRING::from(r"c:\users\example\.cargo\bin"),
            )
            .unwrap()
        )
    }
}
