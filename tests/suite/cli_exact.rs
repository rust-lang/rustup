//! Yet more cli test cases. These are testing that the output
//! is exactly as expected.

use std::fs;
#[cfg(unix)]
use std::{io, os::unix::process::CommandExt, path::PathBuf};

use rustup::{
    test::{CROSS_ARCH1, CROSS_ARCH2, CliTestContext, MULTI_ARCH1, Scenario, this_host_tuple},
    utils::raw,
};

#[tokio::test]
async fn update_once() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] installed - 1.3.0 (hash-nightly-2)


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.3.0 (hash-nightly-2)
info: downloading 4 components
info: default toolchain set to nightly

"#]]);
    cx.config
        .expect(["rustup", "+nightly", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rust-docs-[HOST_TUPLE]
rust-std-[HOST_TUPLE]
rustc-[HOST_TUPLE]

"#]]);
}

#[tokio::test]
async fn update_once_and_check_self_update() {
    let test_version = "2.0.0";
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    let _dist_guard = cx.with_update_server(test_version);
    cx.config
        .expect(["rustup-init", "-y", "--no-modify-path"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "set", "auto-self-update", "check-only"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .extend_redactions([("[TEST_VERSION]", test_version)])
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] installed - 1.3.0 (hash-nightly-2)

rustup - update available : [CURRENT_VERSION] -> [TEST_VERSION]

"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.3.0 (hash-nightly-2)
info: downloading 4 components

"#]]);
    cx.config
        .expect(["rustup", "+nightly", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rust-docs-[HOST_TUPLE]
rust-std-[HOST_TUPLE]
rustc-[HOST_TUPLE]

"#]]);
}

#[tokio::test]
async fn update_once_and_self_update() {
    let test_version = "2.0.0";
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    let _dist_guard = cx.with_update_server(test_version);
    cx.config
        .expect(["rustup-init", "-y", "--no-modify-path"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "set", "auto-self-update", "enable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .extend_redactions([("[TEST_VERSION]", test_version)])
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] installed - 1.3.0 (hash-nightly-2)


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.3.0 (hash-nightly-2)
info: downloading 4 components
info: checking for self-update (current version: [CURRENT_VERSION])
info: downloading self-update (new version: [TEST_VERSION])

"#]]);
    cx.config
        .expect(["rustup", "+nightly", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rust-docs-[HOST_TUPLE]
rust-std-[HOST_TUPLE]
rustc-[HOST_TUPLE]

"#]]);
}

#[tokio::test]
async fn update_again() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "upgrade", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] unchanged - 1.3.0 (hash-nightly-2)


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]

"#]]);
    cx.config
        .expect(["rustup", "upgrade", "nightly"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] unchanged - 1.3.0 (hash-nightly-2)


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]

"#]]);
}

#[tokio::test]
async fn check_updates_none() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "toolchain", "add", "stable", "beta", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "check"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
stable-[HOST_TUPLE] - up to date: 1.1.0 (hash-stable-1.1.0)
beta-[HOST_TUPLE] - up to date: 1.2.0 (hash-beta-1.2.0)
nightly-[HOST_TUPLE] - up to date: 1.3.0 (hash-nightly-2)

"#]]);
}

#[tokio::test]
async fn check_updates_some() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
        cx.config
            .expect(["rustup", "toolchain", "add", "stable", "beta", "nightly"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::SimpleV2);
    cx.config
        .expect(["rustup", "check"])
        .await
        .has_code(100)
        .with_stdout(snapbox::str![[r#"
stable-[HOST_TUPLE] - update available: 1.0.0 (hash-stable-1.0.0) -> 1.1.0 (hash-stable-1.1.0)
beta-[HOST_TUPLE] - update available: 1.1.0 (hash-beta-1.1.0) -> 1.2.0 (hash-beta-1.2.0)
nightly-[HOST_TUPLE] - update available: 1.2.0 (hash-nightly-1) -> 1.3.0 (hash-nightly-2)

"#]]);
}

#[tokio::test]
async fn check_updates_self() {
    let test_version = "2.0.0";
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    let _dist_guard = cx.with_update_server(test_version);

    // We are checking an update to rustup itself in this test.
    cx.config
        .expect(["rustup", "set", "auto-self-update", "enable"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "check"])
        .await
        .extend_redactions([("[TEST_VERSION]", test_version)])
        .has_code(100)
        .with_stdout(snapbox::str![[r#"
rustup - update available : [CURRENT_VERSION] -> [TEST_VERSION]

"#]]);
}

#[tokio::test]
async fn check_updates_self_no_change() {
    let current_version = env!("CARGO_PKG_VERSION");
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    let _dist_guard = cx.with_update_server(current_version);

    // We are checking an update to rustup itself in this test.
    cx.config
        .expect(["rustup", "set", "auto-self-update", "enable"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "check"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
rustup - up to date : [CURRENT_VERSION]

"#]]);
}

#[tokio::test]
async fn check_updates_with_update() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
        cx.config
            .expect(["rustup", "toolchain", "add", "stable", "beta", "nightly"])
            .await
            .is_ok();
        cx.config
            .expect(["rustup", "check"])
            .await
            .is_ok()
            .with_stdout(snapbox::str![[r#"
stable-[HOST_TUPLE] - up to date: 1.0.0 (hash-stable-1.0.0)
beta-[HOST_TUPLE] - up to date: 1.1.0 (hash-beta-1.1.0)
nightly-[HOST_TUPLE] - up to date: 1.2.0 (hash-nightly-1)

"#]]);
    }

    let cx = cx.with_dist_dir(Scenario::SimpleV2);
    cx.config
        .expect(["rustup", "check"])
        .await
        .has_code(100)
        .with_stdout(snapbox::str![[r#"
stable-[HOST_TUPLE] - update available: 1.0.0 (hash-stable-1.0.0) -> 1.1.0 (hash-stable-1.1.0)
beta-[HOST_TUPLE] - update available: 1.1.0 (hash-beta-1.1.0) -> 1.2.0 (hash-beta-1.2.0)
nightly-[HOST_TUPLE] - update available: 1.2.0 (hash-nightly-1) -> 1.3.0 (hash-nightly-2)

"#]]);
    cx.config.expect(["rustup", "update", "beta"]).await.is_ok();
    cx.config
        .expect(["rustup", "check"])
        .await
        .has_code(100)
        .with_stdout(snapbox::str![[r#"
stable-[HOST_TUPLE] - update available: 1.0.0 (hash-stable-1.0.0) -> 1.1.0 (hash-stable-1.1.0)
beta-[HOST_TUPLE] - up to date: 1.2.0 (hash-beta-1.2.0)
nightly-[HOST_TUPLE] - update available: 1.2.0 (hash-nightly-1) -> 1.3.0 (hash-nightly-2)

"#]]);
}

#[tokio::test]
async fn default_already_installed() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
info: using existing install for nightly-[HOST_TUPLE]
info: default toolchain set to nightly
info: nightly remains unchanged on `1.3.0 (hash-nightly-2)`

"#]]);
}

#[tokio::test]
async fn default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] installed - 1.3.0 (hash-nightly-2)


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.3.0 (hash-nightly-2)
info: downloading 4 components
info: default toolchain set to nightly

"#]]);
    cx.config
        .expect(["rustup", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rust-docs-[HOST_TUPLE]
rust-std-[HOST_TUPLE]
rustc-[HOST_TUPLE]

"#]]);
}

#[tokio::test]
async fn override_again() {
    let cx = &CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "override", "add", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "override", "add", "nightly"])
        .await
        .extend_redactions([("[CWD]", cx.config.current_dir())])
        .is_ok()
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
info: override toolchain for [CWD] set to nightly
info: nightly remains unchanged on `1.3.0 (hash-nightly-2)`

"#]]);
}

#[tokio::test]
async fn remove_override() {
    for keyword in &["remove", "unset"] {
        let cx = CliTestContext::new(Scenario::SimpleV2).await;
        let cwd = cx.config.current_dir();
        cx.config
            .expect(["rustup", "override", "add", "nightly"])
            .await
            .is_ok();
        cx.config
            .expect(["rustup", "override", keyword])
            .await
            .extend_redactions([("[CWD]", cwd)])
            .is_ok()
            .with_stdout(snapbox::str![[""]])
            .with_stderr(snapbox::str![[r#"
info: override toolchain for '[CWD]' removed

"#]]);
    }
}

#[tokio::test]
async fn remove_override_none() {
    for keyword in &["remove", "unset"] {
        let cx = CliTestContext::new(Scenario::SimpleV2).await;
        let cwd = cx.config.current_dir();
        cx.config
            .expect(["rustup", "override", keyword])
            .await
            .extend_redactions([("[CWD]", cwd)])
            .is_ok()
            .with_stdout(snapbox::str![[""]])
            .with_stderr(snapbox::str![[r#"
info: no override toolchain for '[CWD]'
info: you may use `--path <path>` option to remove override toolchain for a specific path
warn: no toolchain installed and no default toolchain set
help: run 'rustup default stable' to download the latest stable release of Rust and set it as your default toolchain.

"#]]);
    }
}

#[tokio::test]
async fn remove_override_with_path() {
    for keyword in &["remove", "unset"] {
        let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
        let dir = tempfile::Builder::new()
            .prefix("rustup-test")
            .tempdir()
            .unwrap();

        {
            let cx = cx.change_dir(dir.path());
            cx.config
                .expect(["rustup", "override", "add", "nightly"])
                .await
                .is_ok();
        }

        cx.config
            .expect([
                "rustup",
                "override",
                keyword,
                "--path",
                dir.path().to_str().unwrap(),
            ])
            .await
            .extend_redactions([("[PATH]", dir.path().to_owned())])
            .is_ok()
            .with_stdout(snapbox::str![[""]])
            .with_stderr(snapbox::str![[r#"
info: override toolchain for '[PATH]' removed

"#]]);
    }
}

#[tokio::test]
async fn remove_override_with_path_deleted() {
    for keyword in &["remove", "unset"] {
        let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
        let path = {
            let dir = tempfile::Builder::new()
                .prefix("rustup-test")
                .tempdir()
                .unwrap();
            let path = fs::canonicalize(dir.path()).unwrap();
            let cx = cx.change_dir(&path);
            cx.config
                .expect(["rustup", "override", "add", "nightly"])
                .await
                .is_ok();
            path
        };
        cx.config
            .expect([
                "rustup",
                "override",
                keyword,
                "--path",
                path.to_str().unwrap(),
            ])
            .await
            .extend_redactions([("[PATH]", path)])
            .is_ok()
            .with_stdout(snapbox::str![[""]])
            .with_stderr(snapbox::str![[r#"
info: override toolchain for '[PATH]' removed

"#]]);
    }
}

#[tokio::test]
#[cfg_attr(target_os = "windows", ignore)] // FIXME #1103
async fn remove_override_nonexistent() {
    for keyword in &["remove", "unset"] {
        let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
        let path = {
            let dir = tempfile::Builder::new()
                .prefix("rustup-test")
                .tempdir()
                .unwrap();
            let path = fs::canonicalize(dir.path()).unwrap();
            let cx = cx.change_dir(&path);
            cx.config
                .expect(["rustup", "override", "add", "nightly"])
                .await
                .is_ok();
            path
        };
        // FIXME TempDir seems to succumb to difficulties removing dirs on windows
        let _ = raw::remove_dir(&path);
        assert!(!path.exists());
        cx.config
            .expect(["rustup", "override", keyword, "--nonexistent"])
            .await
            .extend_redactions([("[PATH]", path)])
            .is_ok()
            .with_stdout(snapbox::str![[""]])
            .with_stderr(snapbox::str![[r#"
info: override toolchain for '[PATH]' removed

"#]]);
    }
}

#[tokio::test]
async fn list_overrides() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "override", "add", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .extend_redactions([("[CWD]", cx.config.current_dir())])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
[CWD]	nightly             

"#]])
        .with_stderr(snapbox::str![[""]]);
}

#[tokio::test]
async fn list_overrides_with_nonexistent() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;

    let nonexistent_path = {
        let dir = tempfile::Builder::new()
            .prefix("rustup-test")
            .tempdir()
            .unwrap();
        let cx = cx.change_dir(dir.path());
        cx.config
            .expect(["rustup", "override", "add", "nightly"])
            .await
            .is_ok();
        dir.path().to_owned()
    };
    // FIXME TempDir seems to succumb to difficulties removing dirs on windows
    let _ = raw::remove_dir(&nonexistent_path);
    assert!(!nonexistent_path.exists());

    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .extend_redactions([("[PATH]", nonexistent_path)])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
[PATH] (not a directory)	nightly             


"#]])
        .with_stderr(snapbox::str![[r#"
info: you may remove overrides for non-existent directories with
`rustup override unset --nonexistent`

"#]]);
}

#[tokio::test]
#[cfg(unix)]
async fn override_applies_to_dir_moved_behind_symlink() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    let (old, _new) = override_moved_behind_symlink(&cx).await;

    // The override is stored under the directory's old path, which still
    // leads to the directory itself.
    let cx = cx.change_dir(&old);
    cx.config
        .expect(["rustc", "--version"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]]);
}

#[tokio::test]
#[cfg(unix)]
async fn directory_override_lookup_stays_within_open_file_limit() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    let special_path = cx.config.customdir.join("custom-1");
    cx.config
        .expect([
            "rustup",
            "toolchain",
            "link",
            "special",
            special_path.to_str().unwrap(),
        ])
        .await
        .is_ok();

    let settings_path = cx.config.rustupdir.join("settings.toml");
    let mut settings: toml::Table =
        toml::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
    let overrides = settings["overrides"].as_table_mut().unwrap();
    let mut selected = None;
    // Exceed the child limit on both axes: valid override paths and ancestors.
    for index in 0..160 {
        let mut dir = cx.config.current_dir().join(format!("override-{index:03}"));
        let toolchain = if index == 150 {
            for _ in 0..300 {
                dir.push("d");
            }
            selected = Some(dir.clone());
            "special"
        } else {
            "stable"
        };
        fs::create_dir_all(&dir).unwrap();
        overrides.insert(
            dir.into_os_string().into_string().unwrap(),
            toolchain.into(),
        );
    }
    fs::write(settings_path, toml::to_string(&settings).unwrap()).unwrap();

    let selected = selected.unwrap();
    let cx = cx.change_dir(&selected);
    let mut cmd = cx.config.cmd("rustup", ["show", "active-toolchain"]);
    // SAFETY: the closure only invokes resource-limit system calls and changes
    // the child process before it executes rustup.
    unsafe {
        cmd.pre_exec(|| {
            let mut limit = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
                return Err(io::Error::last_os_error());
            }
            limit.rlim_cur = limit.rlim_max.min(128);
            if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }

    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "rustup failed with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .starts_with("special ")
    );
}

#[tokio::test]
#[cfg(unix)]
async fn list_overrides_with_dir_moved_behind_symlink() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let (old, _new) = override_moved_behind_symlink(&cx).await;

    // The symlink leads to a directory, so the override is not nonexistent.
    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .extend_redactions([("[OLD]", old)])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
[OLD]	nightly             

"#]])
        .with_stderr(snapbox::str![[""]]);
    cx.config
        .expect(["rustup", "override", "unset", "--nonexistent"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
info: no nonexistent paths detected

"#]]);
}

#[tokio::test]
#[cfg(unix)]
async fn remove_override_with_path_moved_behind_symlink() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let (old, _new) = override_moved_behind_symlink(&cx).await;

    // The symlink leads to the directory the override was stored for.
    cx.config
        .expect([
            "rustup",
            "override",
            "unset",
            "--path",
            old.to_str().unwrap(),
        ])
        .await
        .extend_redactions([("[OLD]", old.clone())])
        .is_ok()
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
info: override toolchain for '[OLD]' removed

"#]]);
    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
no overrides

"#]])
        .with_stderr(snapbox::str![[""]]);
}

#[tokio::test]
#[cfg(unix)]
async fn remove_override_with_path_symlink() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let (old, new) = override_moved_behind_symlink(&cx).await;

    // `old` and `new` are the same directory, so this replaces its override.
    cx.config
        .expect([
            "rustup",
            "override",
            "set",
            "nightly",
            "--path",
            new.to_str().unwrap(),
        ])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .extend_redactions([("[OLD]", old.clone()), ("[NEW]", new.clone())])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
[NEW]	nightly             

"#]])
        .with_stderr(snapbox::str![[""]]);

    // The symlink leads to the same directory, so this removes that override.
    cx.config
        .expect([
            "rustup",
            "override",
            "unset",
            "--path",
            old.to_str().unwrap(),
        ])
        .await
        .extend_redactions([("[OLD]", old.clone())])
        .is_ok()
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
info: override toolchain for '[OLD]' removed

"#]]);
    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
no overrides

"#]])
        .with_stderr(snapbox::str![[""]]);
}

/// Sets an override on `old`, then moves that directory to `new` and leaves a
/// symlink to it behind at `old`.
#[cfg(unix)]
async fn override_moved_behind_symlink(cx: &CliTestContext) -> (PathBuf, PathBuf) {
    let cwd = fs::canonicalize(cx.config.current_dir()).unwrap();
    let old = cwd.join("old");
    let new = cwd.join("new");
    fs::create_dir(&old).unwrap();
    cx.config
        .expect([
            "rustup",
            "override",
            "set",
            "nightly",
            "--path",
            old.to_str().unwrap(),
        ])
        .await
        .is_ok();
    fs::rename(&old, &new).unwrap();
    raw::symlink_dir(&new, &old).unwrap();
    (old, new)
}

#[tokio::test]
#[cfg(unix)]
async fn override_set_with_path_symlink() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    let cwd = fs::canonicalize(cx.config.current_dir()).unwrap();
    let target = cwd.join("target");
    let link = cwd.join("link");
    fs::create_dir(&target).unwrap();
    raw::symlink_dir(&target, &link).unwrap();
    cx.config
        .expect([
            "rustup",
            "override",
            "set",
            "nightly",
            "--path",
            link.to_str().unwrap(),
        ])
        .await
        .is_ok();

    // The override is stored under the path as given, and applies to the
    // directory however it is reached.
    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .extend_redactions([("[LINK]", link.clone()), ("[TARGET]", target.clone())])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
[LINK]	nightly             

"#]])
        .with_stderr(snapbox::str![[""]]);
    for dir in [&target, &link] {
        let cx = cx.change_dir(dir);
        cx.config
            .expect(["rustc", "--version"])
            .await
            .is_ok()
            .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]]);
    }
}

#[tokio::test]
async fn override_set_with_path_relative_nonexistent() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "override", "set", "nightly", "--path", "later"])
        .await
        .is_ok();

    // The relative path is made absolute, so it matches the directory once
    // that exists.
    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .extend_redactions([("[CWD]", cx.config.current_dir())])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
[CWD]/later (not a directory)	nightly             


"#]])
        .with_stderr(snapbox::str![[r#"
info: you may remove overrides for non-existent directories with
`rustup override unset --nonexistent`

"#]]);
    let later = cx.config.current_dir().join("later");
    fs::create_dir(&later).unwrap();
    let cx = cx.change_dir(&later);
    cx.config
        .expect(["rustc", "--version"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]]);
}

#[tokio::test]
async fn update_no_manifest() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "update", "nightly-2016-01-01"])
        .await
        .is_err()
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-2016-01-01-[HOST_TUPLE]
error: no release found for 'nightly-2016-01-01'

"#]]);
}

#[tokio::test]
async fn update_missing_undated_nightly_manifest() {
    let cx = CliTestContext::new(Scenario::Empty).await;
    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .has_code(1)
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
error: manifest date not found for toolchain `nightly-[HOST_TUPLE]`

"#]]);
}

// Issue #111
#[tokio::test]
async fn update_custom_toolchain() {
    let cx = CliTestContext::new(Scenario::None).await;
    // installable toolchains require 2 digits in the DD and MM fields, so this is
    // treated as a custom toolchain, which can't be used with update.
    cx.config
        .expect(["rustup", "update", "nightly-2016-03-1"])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
...
error: [..]invalid toolchain name: 'nightly-2016-03-1'
...
"#]]);
}

#[tokio::test]
async fn default_custom_not_installed_toolchain() {
    let cx = CliTestContext::new(Scenario::None).await;
    // installable toolchains require 2 digits in the DD and MM fields, so this is
    // treated as a custom toolchain, which isn't installed.
    cx.config
        .expect(["rustup", "default", "nightly-2016-03-1"])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: toolchain 'nightly-2016-03-1' is not installed
...
"#]]);
}

#[tokio::test]
async fn default_none() {
    let cx = CliTestContext::new(Scenario::None).await;
    cx.config
        .expect(["rustup", "default", "none"])
        .await
        .is_ok()
        .with_stderr(snapbox::str![[r#"
info: default toolchain unset
warn: no toolchain installed and no default toolchain set
help: run 'rustup default stable' to download the latest stable release of Rust and set it as your default toolchain.

"#]]);

    cx.config
        .expect(["rustup", "default"])
        .await
        .is_err()
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
error: no default toolchain is configured

"#]]);

    cx.config
        .expect(["rustc", "--version"])
        .await
        .is_err()
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
error: rustup could not choose a version of rustc to run, because one wasn't specified explicitly, and no default is configured.
help: run 'rustup default stable' to download the latest stable release of Rust and set it as your default toolchain.

"#]]);
}

#[tokio::test]
async fn default_config_with_category_mode_enabled() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let config_home = cx.config.current_dir().join("relative/config");
    let config_home_env = config_home.to_str().unwrap();
    fs::remove_file(cx.config.rustupdir.join("settings.toml")).unwrap();

    cx.config
        .expect_with_env(
            ["rustup", "default", "stable"],
            [
                ("RUSTUP_CONFIG_HOME", config_home_env),
                ("RUSTUP_USE_CATEGORY_HOME", "1"),
            ],
        )
        .await
        .is_ok();

    assert!(config_home.join("settings.toml").is_file());
}

#[tokio::test]
async fn default_config_with_category_mode_disabled() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let config_home = cx.config.current_dir().join("relative/config");
    let config_home_env = config_home.to_str().unwrap();
    fs::remove_file(cx.config.rustupdir.join("settings.toml")).unwrap();

    cx.config
        .expect_with_env(
            ["rustup", "default", "stable"],
            [
                ("RUSTUP_CONFIG_HOME", config_home_env),
                ("RUSTUP_USE_CATEGORY_HOME", "0"),
            ],
        )
        .await
        .is_ok();

    assert!(cx.config.rustupdir.join("settings.toml").is_file());
}

#[tokio::test]
async fn list_targets() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let trip = this_host_tuple();
    let mut sorted = [
        format!("{} (installed)", &*trip),
        format!("{CROSS_ARCH1} (installed)"),
        CROSS_ARCH2.to_string(),
    ];
    sorted.sort();

    let expected = format!("{}\n{}\n{}\n", sorted[0], sorted[1], sorted[2]);

    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH1])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "list"])
        .await
        .extend_redactions([("[EXPECTED]", expected)])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
[EXPECTED]"#]])
        .with_stderr(snapbox::str![[""]]);
}

#[tokio::test]
async fn list_targets_quiet() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let trip = this_host_tuple();
    let mut sorted = [trip, CROSS_ARCH1.to_string(), CROSS_ARCH2.to_string()];
    sorted.sort();

    let expected = format!("{}\n{}\n{}\n", sorted[0], sorted[1], sorted[2]);

    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH1])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "list", "--quiet"])
        .await
        .extend_redactions([("[EXPECTED]", expected)])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
[EXPECTED]"#]])
        .with_stderr(snapbox::str![[""]]);
}

#[tokio::test]
async fn list_installed_targets() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let trip = this_host_tuple();
    let mut sorted = [trip, CROSS_ARCH1.to_string(), CROSS_ARCH2.to_string()];
    sorted.sort();

    let expected = format!("{}\n{}\n{}\n", sorted[0], sorted[1], sorted[2]);

    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH1])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH2])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "list", "--installed"])
        .await
        .extend_redactions([("[EXPECTED]", expected)])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
[EXPECTED]"#]])
        .with_stderr(snapbox::str![[""]]);
}

#[tokio::test]
async fn cross_install_indicates_target() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    // TODO error 'nightly-x86_64-apple-darwin' is not installed
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH1])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[""]]);
    cx.config
        .expect(["rustup", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
...
rust-std-[CROSS_ARCH_I]
...
"#]]);
}

// issue #3573
#[tokio::test]
async fn show_suggestion_for_missing_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect_with_env(["cargo", "+nightly", "fmt"], [("RUSTUP_AUTO_INSTALL", "0")])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: toolchain 'nightly-[HOST_TUPLE]' is not installed
help: run `rustup toolchain install nightly-[HOST_TUPLE]` to install it

"#]]);
}

// issue #4212
#[tokio::test]
async fn show_suggestion_for_missing_toolchain_with_components() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain.toml");
    raw::write_file(
        &toolchain_file,
        r#"
[toolchain]
channel = "stable"
components = [ "rust-src" ]
"#,
    )
    .unwrap();
    cx.config
        .expect_with_env(["cargo", "fmt"], [("RUSTUP_AUTO_INSTALL", "0")])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: toolchain 'stable-[HOST_TUPLE]' is not installed
help: run `rustup toolchain install` to install it

"#]]);
}

// issue #927
#[tokio::test]
async fn undefined_linked_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["cargo", "+bogus", "test"])
        .await
        .is_err()
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
error: toolchain 'bogus' is not installed
...
"#]]);
}

#[tokio::test]
async fn install_by_version_number() {
    let cx = CliTestContext::new(Scenario::ArchivesV2TwoVersions).await;
    cx.config
        .expect(["rustup", "toolchain", "add", "0.100.99"])
        .await
        .is_ok();
}

// issue #2191
#[tokio::test]
async fn install_unreleased_component() {
    let cx = CliTestContext::new(Scenario::MissingComponentMulti).await;
    // Initial channel content is host + rls + multiarch-std
    cx.config.set_current_dist_date("2019-09-12");
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "component", "add", "rls"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", MULTI_ARCH1])
        .await
        .is_ok();

    // Next channel variant should have host + rls but not multiarch-std
    cx.config.set_current_dist_date("2019-09-13");
    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] unchanged - 1.37.0 (hash-nightly-1)


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2019-09-13 for version 1.37.0 (hash-nightly-2)
info: skipping nightly with missing component: rust-std-[MULTI_ARCH_I]
info: syncing channel updates for nightly-2019-09-12-[HOST_TUPLE]

"#]]);

    // Next channel variant should have host + multiarch-std but have rls missing
    cx.config.set_current_dist_date("2019-09-14");
    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] unchanged - 1.37.0 (hash-nightly-1)


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2019-09-14 for version 1.37.0 (hash-nightly-3)
info: skipping nightly with missing component: rls
info: syncing channel updates for nightly-2019-09-13-[HOST_TUPLE]
info: latest update on 2019-09-13 for version 1.37.0 (hash-nightly-2)
info: skipping nightly with missing component: rust-std-[MULTI_ARCH_I]
info: syncing channel updates for nightly-2019-09-12-[HOST_TUPLE]

"#]]);
}
