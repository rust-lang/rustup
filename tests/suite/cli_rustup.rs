//! Test cases for new rustup UI

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    env::consts::EXE_SUFFIX,
    fs,
    path::{Path, PathBuf},
};

use rustup::{
    env_var::RUST_RECURSION_COUNT_MAX,
    for_host,
    test::{
        CROSS_ARCH1, CROSS_ARCH2, CliTestContext, MULTI_ARCH1, Scenario, this_host_tuple,
        topical_doc_data,
    },
    utils::raw,
};
use snapbox::IntoData;

#[tokio::test]
async fn update_check_no_updates() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "toolchain", "add", "stable"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "update", "--check"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"

  stable-[HOST_TUPLE] unchanged - 1.1.0 (hash-stable-1.1.0)


"#]]);
}

#[tokio::test]
async fn update_check_with_partial_updates() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
        cx.config
            .expect(["rustup", "toolchain", "add", "stable"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::SimpleV2);
    cx.config
        .expect(["rustup", "toolchain", "add", "beta"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "update", "--check"])
        .await
        .has_code(100)
        .with_stdout(snapbox::str![[r#"

  stable-[HOST_TUPLE] updated - 1.1.0 (hash-stable-1.1.0) (from 1.0.0 (hash-stable-1.0.0))
  beta-[HOST_TUPLE] unchanged - 1.2.0 (hash-beta-1.2.0)


"#]]);
}

#[tokio::test]
async fn update_propagates_prefetch_errors() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "toolchain", "add", "stable"])
        .await
        .is_ok();

    let cx = cx.with_dist_dir(Scenario::Empty);
    for args in [
        &["rustup", "update"][..],
        &["rustup", "update", "--check"][..],
    ] {
        cx.config
            .expect(args)
            .await
            .with_stdout(snapbox::str![[r#"

  stable-[HOST_TUPLE] update failed - 1.1.0 (hash-stable-1.1.0)


"#]])
            .with_stderr(snapbox::str![[r#"
info: syncing channel updates for stable-[HOST_TUPLE]
error: no release found for 'stable'
info: cleaning up downloads & tmp directories

"#]])
            .is_err();
    }
}

#[tokio::test]
async fn rustup_stable() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
        cx.config
            .expect(["rustup", "toolchain", "add", "stable"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::SimpleV2);
    cx.config
        .expect(["rustup", "update"])
        .await
        .with_stdout(snapbox::str![[r#"

  stable-[HOST_TUPLE] updated - 1.1.0 (hash-stable-1.1.0) (from 1.0.0 (hash-stable-1.0.0))


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for stable-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.1.0 (hash-stable-1.1.0)
info: removing previous version of component cargo
...
info: cleaning up downloads & tmp directories

"#]])
        .is_ok();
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
async fn rustup_stable_quiet() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
        cx.config
            .expect(["rustup", "--quiet", "update", "stable"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::SimpleV2);
    cx.config
        .expect(["rustup", "--quiet", "update"])
        .await
        .with_stdout(snapbox::str![[r#"

  stable-[HOST_TUPLE] updated - 1.1.0 (hash-stable-1.1.0) (from 1.0.0 (hash-stable-1.0.0))


"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn rustup_stable_no_change() {
    let cx = CliTestContext::new(Scenario::ArchivesV2_2015_01_01).await;
    cx.config
        .expect(["rustup", "update", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "update"])
        .await
        .with_stdout(snapbox::str![[r#"

  stable-[HOST_TUPLE] unchanged - 1.0.0 (hash-stable-1.0.0)


"#]])
        .with_stderr(snapbox::str![[r#"
info: cleaning up downloads & tmp directories

"#]])
        .is_ok();
}

#[tokio::test]
async fn rustup_all_channels() {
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
        .expect(["rustup", "update"])
        .await
        .with_stdout(snapbox::str![[r#"

   stable-[HOST_TUPLE] updated - 1.1.0 (hash-stable-1.1.0) (from 1.0.0 (hash-stable-1.0.0))
     beta-[HOST_TUPLE] updated - 1.2.0 (hash-beta-1.2.0) (from 1.1.0 (hash-beta-1.1.0))
  nightly-[HOST_TUPLE] updated - 1.3.0 (hash-nightly-2) (from 1.2.0 (hash-nightly-1))


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for stable-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.1.0 (hash-stable-1.1.0)
info: removing previous version of component cargo
...
info: syncing channel updates for beta-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.2.0 (hash-beta-1.2.0)
info: removing previous version of component cargo
...
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.3.0 (hash-nightly-2)
info: removing previous version of component cargo
...
info: cleaning up downloads & tmp directories

"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "+stable", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rust-docs-[HOST_TUPLE]
rust-std-[HOST_TUPLE]
rustc-[HOST_TUPLE]

"#]]);
    cx.config
        .expect(["rustup", "+beta", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rust-docs-[HOST_TUPLE]
rust-std-[HOST_TUPLE]
rustc-[HOST_TUPLE]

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
async fn rustup_some_channels_up_to_date() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
        cx.config
            .expect(["rustup", "toolchain", "add", "stable", "beta", "nightly"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::SimpleV2);
    cx.config.expect(["rustup", "update", "beta"]).await.is_ok();
    cx.config
        .expect(["rustup", "update"])
        .await
        .with_stdout(snapbox::str![[r#"

   stable-[HOST_TUPLE] updated - 1.1.0 (hash-stable-1.1.0) (from 1.0.0 (hash-stable-1.0.0))
   beta-[HOST_TUPLE] unchanged - 1.2.0 (hash-beta-1.2.0)
  nightly-[HOST_TUPLE] updated - 1.3.0 (hash-nightly-2) (from 1.2.0 (hash-nightly-1))


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for stable-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.1.0 (hash-stable-1.1.0)
info: removing previous version of component cargo
...
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.3.0 (hash-nightly-2)
info: removing previous version of component cargo
...
info: cleaning up downloads & tmp directories

"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "+stable", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rust-docs-[HOST_TUPLE]
rust-std-[HOST_TUPLE]
rustc-[HOST_TUPLE]

"#]]);
    cx.config
        .expect(["rustup", "+beta", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rust-docs-[HOST_TUPLE]
rust-std-[HOST_TUPLE]
rustc-[HOST_TUPLE]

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
async fn rustup_no_channels() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "update"])
        .await
        .with_stdout(snapbox::str![""])
        .with_stderr(snapbox::str![[r#"
info: no updatable toolchains installed
info: cleaning up downloads & tmp directories
warn: no toolchain installed and no default toolchain set
help: run 'rustup default stable' to download the latest stable release of Rust and set it as your default toolchain.

"#]])
        .is_ok();
}

#[tokio::test]
async fn default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .with_stdout(snapbox::str![[r#"

  nightly-[HOST_TUPLE] installed - 1.3.0 (hash-nightly-2)


"#]])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.3.0 (hash-nightly-2)
info: downloading 4 components
info: default toolchain set to nightly

"#]])
        .is_ok();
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
async fn default_alias_uses_configured_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "default", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "default"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
beta-[HOST_TUPLE] (active, default)
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn proxy_default_alias_uses_configured_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "default", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "+default", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn default_alias_toolchain_file_uses_qualified_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", &format!("beta-{}", this_host_tuple())])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "+default", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();

    for (file, contents) in [
        ("rust-toolchain", "default"),
        ("rust-toolchain.toml", r#"toolchain.channel = "default""#),
    ] {
        let path = cx.config.current_dir().join(file);
        raw::write_file(&path, contents).unwrap();
        cx.config
            .expect(["rustc", "--version"])
            .await
            .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
            .with_stderr(snapbox::str![""])
            .is_ok();
        fs::remove_file(path).unwrap();
    }
}

#[tokio::test]
async fn default_alias_directory_override_follows_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "default", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "override", "set", "default"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();

    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn default_typo_guess() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "fable"])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: toolchain 'fable' is not installed
help: did you mean 'stable'?

"#]]);

    cx.config
        .expect(["rustup", "default", "1.23.4."])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: toolchain '1.23.4.' is not installed
help: official versioned channels take the form X.Y or X.Y.Z

"#]]);

    cx.config
        .expect(["rustup", "default", "invalid-toolchain"])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: toolchain 'invalid-toolchain' is not installed
help: maybe you have mistyped the toolchain name?

"#]]);
}

#[tokio::test]
async fn default_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "toolchain", "add", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "override", "set", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .with_stderr(snapbox::str![[r#"
info: using existing install for stable-[HOST_TUPLE]
info: default toolchain set to stable
info: stable remains unchanged on `1.1.0 (hash-stable-1.1.0)`
info: note that the toolchain 'nightly-[HOST_TUPLE]' is currently in use (directory override for '[..]')

"#]])
        .is_ok();
}

#[tokio::test]
async fn rustup_zstd() {
    let cx = CliTestContext::new(Scenario::ArchivesV2_2015_01_01).await;
    cx.config
        .expect(["rustup", "--verbose", "toolchain", "add", "nightly"])
        .await
        .with_stderr(snapbox::str![[r#"
...
[..]dist/2015-01-01/rust-std-nightly-[HOST_TUPLE].tar.zst[..]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn add_target() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path = format!(
        "toolchains/nightly-{}/lib/rustlib/{}/lib/libstd.rlib",
        this_host_tuple(),
        CROSS_ARCH1
    );
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH1])
        .await
        .with_stderr(snapbox::str![[r#"
info: downloading component rust-std-[CROSS_ARCH_I]

"#]])
        .is_ok();
    assert!(cx.config.rustupdir.has(path));
}

#[tokio::test]
async fn remove_target() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path = format!(
        "toolchains/nightly-{}/lib/rustlib/{}/lib/libstd.rlib",
        this_host_tuple(),
        CROSS_ARCH1
    );
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH1])
        .await
        .is_ok();
    assert!(cx.config.rustupdir.has(&path));
    cx.config
        .expect(["rustup", "target", "remove", CROSS_ARCH1])
        .await
        .is_ok();
    assert!(!cx.config.rustupdir.has(&path));
}

#[tokio::test]
async fn add_remove_multiple_targets() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH1, CROSS_ARCH2])
        .await
        .is_ok();
    let path = format!(
        "toolchains/nightly-{}/lib/rustlib/{}/lib/libstd.rlib",
        this_host_tuple(),
        CROSS_ARCH1
    );
    assert!(cx.config.rustupdir.has(path));
    let path = format!(
        "toolchains/nightly-{}/lib/rustlib/{}/lib/libstd.rlib",
        this_host_tuple(),
        CROSS_ARCH2
    );
    assert!(cx.config.rustupdir.has(path));

    cx.config
        .expect(["rustup", "target", "remove", CROSS_ARCH1, CROSS_ARCH2])
        .await
        .is_ok();
    let path = format!(
        "toolchains/nightly-{}/lib/rustlib/{}/lib/libstd.rlib",
        this_host_tuple(),
        CROSS_ARCH1
    );
    assert!(!cx.config.rustupdir.has(path));
    let path = format!(
        "toolchains/nightly-{}/lib/rustlib/{}/lib/libstd.rlib",
        this_host_tuple(),
        CROSS_ARCH2
    );
    assert!(!cx.config.rustupdir.has(path));
}

#[tokio::test]
async fn list_targets() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
...
[CROSS_ARCH_I]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn list_installed_targets() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "list", "--installed"])
        .await
        .with_stdout(snapbox::str![[r#"
[HOST_TUPLE]

"#]])
        .is_ok();
}

#[tokio::test]
async fn add_target_explicit() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path = format!(
        "toolchains/nightly-{}/lib/rustlib/{}/lib/libstd.rlib",
        this_host_tuple(),
        CROSS_ARCH1
    );
    cx.config
        .expect(["rustup", "toolchain", "add", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect([
            "rustup",
            "target",
            "add",
            "--toolchain",
            "nightly",
            CROSS_ARCH1,
        ])
        .await
        .is_ok();
    assert!(cx.config.rustupdir.has(path));
}

#[tokio::test]
async fn remove_target_explicit() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path = format!(
        "toolchains/nightly-{}/lib/rustlib/{}/lib/libstd.rlib",
        this_host_tuple(),
        CROSS_ARCH1
    );
    cx.config
        .expect(["rustup", "toolchain", "add", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect([
            "rustup",
            "target",
            "add",
            "--toolchain",
            "nightly",
            CROSS_ARCH1,
        ])
        .await
        .is_ok();
    assert!(cx.config.rustupdir.has(&path));
    cx.config
        .expect([
            "rustup",
            "target",
            "remove",
            "--toolchain",
            "nightly",
            CROSS_ARCH1,
        ])
        .await
        .is_ok();
    assert!(!cx.config.rustupdir.has(&path));
}

#[tokio::test]
async fn list_targets_explicit() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "toolchain", "add", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "list", "--toolchain", "nightly"])
        .await
        .with_stdout(snapbox::str![[r#"
...
[CROSS_ARCH_I]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn link() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path = cx.config.customdir.join("custom-1");
    let path = path.to_string_lossy();
    cx.config
        .expect(["rustup", "toolchain", "link", "custom", &path])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "custom"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.0.0 (hash-c-1)

"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
custom (active, default)
...
"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
custom
...
"#]])
        .is_ok();
}

// Issue #809. When we call the fallback cargo, when it in turn invokes
// "rustc", that rustc should actually be the rustup proxy, not the toolchain rustc.
// That way the proxy can pick the correct toolchain.
#[tokio::test]
async fn fallback_cargo_calls_correct_rustc() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    // Hm, this is the _only_ test that assumes that toolchain proxies
    // exist in bin home. Adding that proxy here.
    let rustup_path = cx.config.exedir.join(format!("rustup{EXE_SUFFIX}"));
    let cargo_bin_path = cx.config.cargodir.join("bin");
    fs::create_dir_all(&cargo_bin_path).unwrap();
    let rustc_path = cargo_bin_path.join(format!("rustc{EXE_SUFFIX}"));
    fs::hard_link(rustup_path, &rustc_path).unwrap();

    // Install a custom toolchain and a nightly toolchain for the cargo fallback
    let path = cx.config.customdir.join("custom-1");
    let path = path.to_string_lossy();
    cx.config
        .expect(["rustup", "toolchain", "link", "custom", &path])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "custom"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.0.0 (hash-c-1)

"#]])
        .is_ok();
    cx.config
        .expect(["cargo", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();

    assert!(rustc_path.exists());

    // Here --call-rustc tells the mock cargo bin to exec `rustc --version`.
    // We should be ultimately calling the custom rustc, according to the
    // RUSTUP_TOOLCHAIN variable set by the original "cargo" proxy, and
    // interpreted by the nested "rustc" proxy.
    cx.config
        .expect(["cargo", "--call-rustc"])
        .await
        .with_stdout(snapbox::str![[r#"
1.0.0 (hash-c-1)

"#]])
        .is_ok();
}

#[tokio::test]
async fn fallback_cargo_calls_correct_rustc_with_category_mode_enabled() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let data_home = cx.config.current_dir().join("relative/data");
    let data_home_env = data_home.to_str().unwrap();
    let data_env = [
        ("RUSTUP_DATA_HOME", data_home_env),
        ("RUSTUP_USE_CATEGORY_HOME", "1"),
    ];
    // Hm, this is the _only_ test that assumes that toolchain proxies
    // exist in bin home. Adding that proxy here.
    let rustup_path = cx.config.exedir.join(format!("rustup{EXE_SUFFIX}"));
    let cargo_bin_path = cx.config.cargodir.join("bin");
    fs::create_dir_all(&cargo_bin_path).unwrap();
    let rustc_path = cargo_bin_path.join(format!("rustc{EXE_SUFFIX}"));
    fs::hard_link(rustup_path, &rustc_path).unwrap();

    // Install a custom toolchain and a nightly toolchain for the cargo fallback
    let path = cx.config.customdir.join("custom-1");
    let path = path.to_string_lossy();
    cx.config
        .expect_with_env(["rustup", "toolchain", "link", "custom", &path], data_env)
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustup", "default", "custom"], data_env)
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustup", "update", "nightly"], data_env)
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustc", "--version"], data_env)
        .await
        .with_stdout(snapbox::str![[r#"
1.0.0 (hash-c-1)

"#]])
        .is_ok();
    cx.config
        .expect_with_env(["cargo", "--version"], data_env)
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();

    assert!(rustc_path.exists());

    // Here --call-rustc tells the mock cargo bin to exec `rustc --version`.
    // We should be ultimately calling the custom rustc, according to the
    // RUSTUP_TOOLCHAIN variable set by the original "cargo" proxy, and
    // interpreted by the nested "rustc" proxy.
    cx.config
        .expect_with_env(["cargo", "--call-rustc"], data_env)
        .await
        .with_stdout(snapbox::str![[r#"
1.0.0 (hash-c-1)

"#]])
        .is_ok();

    #[cfg(windows)]
    {
        assert!(data_home.join("fallback/cargo.exe").is_file());
    }
}

// Checks that cargo can recursively invoke itself with rustup shorthand (via
// the proxy).
//
// This involves a series of chained commands:
//
// 1. Calls `cargo --recursive-cargo-subcommand`
// 2. The rustup `cargo` proxy launches, and launches the "mock" nightly cargo exe.
// 3. The nightly "mock" cargo sees --recursive-cargo-subcommand, and launches
//    `cargo-foo --recursive-cargo`
// 4. `cargo-foo` sees `--recursive-cargo` and launches `cargo +nightly --version`
// 5. The rustup `cargo` proxy launches, and launches the "mock" nightly cargo exe.
// 6. The nightly "mock" cargo sees `--version` and prints the version.
//
// Previously, rustup would place the toolchain's `bin` directory in PATH for
// Windows due to some DLL issues. However, those aren't necessary anymore.
// If the toolchain `bin` directory is in PATH, then this test would fail in
// step 5 because the `cargo` executable would be the "mock" nightly cargo,
// and the first argument would be `+nightly` which would be an error.
#[tokio::test]
async fn recursive_cargo() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();

    // We need an intermediary to run cargo itself.
    // The "mock" cargo can't do that because on Windows it will check
    // for a `cargo.exe` in the current directory before checking PATH.
    //
    // The solution here is to copy from the "mock" `cargo.exe` into
    // `~/.cargo/bin/cargo-foo`. This is just for convenience to avoid
    // needing to build another executable just for this test.
    let which_cargo = cx.config.expect(["rustup", "which", "cargo"]).await;
    let real_mock_cargo = which_cargo.output.stdout.trim();
    let cargo_bin_path = cx.config.cargodir.join("bin");
    let cargo_subcommand = cargo_bin_path.join(format!("cargo-foo{EXE_SUFFIX}"));
    fs::create_dir_all(&cargo_bin_path).unwrap();
    fs::copy(real_mock_cargo, cargo_subcommand).unwrap();

    cx.config
        .expect(["cargo", "--recursive-cargo-subcommand"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();

    // If we have set the current recursion count to the maximum while doing
    // another recursion, then rustup should bail out warning about it.
    cx.config
        .expect_with_env(
            ["cargo", "--recursive-cargo-subcommand"],
            [(
                "RUST_RECURSION_COUNT",
                &*RUST_RECURSION_COUNT_MAX.to_string(),
            )],
        )
        .await
        .with_stderr(snapbox::str![[r#"
error: infinite recursion detected
...
"#]])
        .is_err();
}

#[tokio::test]
async fn recursive_cargo_with_category_mode_enabled() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    cx.config
        .expect_with_env(
            ["rustup", "default", "nightly"],
            [("RUSTUP_USE_CATEGORY_HOME", "1")],
        )
        .await
        .is_ok();

    // We need an intermediary to run cargo itself.
    // The "mock" cargo can't do that because on Windows it will check
    // for a `cargo.exe` in the current directory before checking PATH.
    //
    // The solution here is to copy from the "mock" `cargo.exe` into
    // `~/.cargo/bin/cargo-foo`. This is just for convenience to avoid
    // needing to build another executable just for this test.
    let which_cargo = cx
        .config
        .expect_with_env(
            ["rustup", "which", "cargo"],
            [("RUSTUP_USE_CATEGORY_HOME", "1")],
        )
        .await;
    let real_mock_cargo = which_cargo.output.stdout.trim();
    let cargo_bin_path = cx.config.cargodir.join("bin");
    let cargo_subcommand = cargo_bin_path.join(format!("cargo-foo{EXE_SUFFIX}"));
    fs::create_dir_all(&cargo_bin_path).unwrap();
    fs::copy(real_mock_cargo, cargo_subcommand).unwrap();

    cx.config
        .expect_with_env(
            ["cargo", "--recursive-cargo-subcommand"],
            [("RUSTUP_USE_CATEGORY_HOME", "1")],
        )
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();

    // If we have set the current recursion count to the maximum while doing
    // another recursion, then rustup should bail out warning about it.
    cx.config
        .expect_with_env(
            ["cargo", "--recursive-cargo-subcommand"],
            [
                (
                    "RUST_RECURSION_COUNT",
                    &*RUST_RECURSION_COUNT_MAX.to_string(),
                ),
                ("RUSTUP_USE_CATEGORY_HOME", "1"),
            ],
        )
        .await
        .with_stderr(snapbox::str![[r#"
error: infinite recursion detected
...
"#]])
        .is_err();
}

#[tokio::test]
async fn show_category_homes() {
    let cx = CliTestContext::new(Scenario::None).await;
    let config_home = cx.config.homedir.join("config home");
    let state_home = cx.config.homedir.join("state home");
    let data_home = cx.config.homedir.join("data home");
    let cache_home = cx.config.homedir.join("cache home");
    let bin_home = cx.config.homedir.join("bin home");
    let env = [
        ("RUSTUP_USE_CATEGORY_HOME", "1"),
        ("RUSTUP_CONFIG_HOME", config_home.to_str().unwrap()),
        ("RUSTUP_STATE_HOME", state_home.to_str().unwrap()),
        ("RUSTUP_DATA_HOME", data_home.to_str().unwrap()),
        ("RUSTUP_CACHE_HOME", cache_home.to_str().unwrap()),
        ("RUSTUP_BIN_HOME", bin_home.to_str().unwrap()),
    ];
    cx.config
        .expect_with_env(["rustup", "show", "home"], env)
        .await
        .extend_redactions([("[HOME]", &cx.config.homedir)])
        .with_stdout(snapbox::str![[r#"
config: [HOME]/config home
state: [HOME]/state home
data: [HOME]/data home
cache: [HOME]/cache home

"#]])
        .is_ok();

    cx.config
        .expect_with_env(["rustup", "show"], env)
        .await
        .extend_redactions([("[HOME]", &cx.config.homedir)])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup homes:
  config: [HOME]/config home
  state: [HOME]/state home
  data: [HOME]/data home
  cache: [HOME]/cache home
  bin: [HOME]/bin home

installed toolchains
--------------------

active toolchain
----------------
no active toolchain

"#]])
        .is_ok();
}

#[cfg(unix)]
#[tokio::test]
async fn show_category_platform_defaults() {
    let cx = CliTestContext::new(Scenario::None).await;
    cx.config
        .expect_with_env(
            ["rustup", "show", "home"],
            [("RUSTUP_USE_CATEGORY_HOME", "1"), ("RUSTUP_HOME", "")],
        )
        .await
        .extend_redactions([("[HOME]", &cx.config.homedir)])
        .with_stdout(snapbox::str![[r#"
config: [HOME]/.config/rustup
state: [HOME]/.local/state/rustup
data: [HOME]/.local/share/rustup
cache: [HOME]/.cache/rustup

"#]])
        .is_ok();
}

#[tokio::test]
async fn show_home() {
    let cx = CliTestContext::new(Scenario::None).await;
    cx.config
        .expect(["rustup", "show", "home"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
[RUSTUP_DIR]

"#]])
        .with_stderr(snapbox::str![[r#"
warn: no toolchain installed and no default toolchain set
help: run 'rustup default stable' to download the latest stable release of Rust and set it as your default toolchain.

"#]])
        .is_ok();
}

#[tokio::test]
async fn show_toolchain_none() {
    let cx = CliTestContext::new(Scenario::None).await;
    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------

active toolchain
----------------
no active toolchain

"#]])
        .with_stderr(snapbox::str![[r#"
warn: no toolchain installed and no default toolchain set
help: run 'rustup default stable' to download the latest stable release of Rust and set it as your default toolchain.

"#]])
        .is_ok();
}

#[tokio::test]
async fn show_toolchain_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
nightly-[HOST_TUPLE] (active, default)

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: it's the default toolchain
installed targets:
  [HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_no_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "install", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "none"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
installed toolchains
--------------------
nightly-[HOST_TUPLE]

active toolchain
----------------
no active toolchain

"#]])
        .is_ok();
}

#[tokio::test]
async fn show_no_default_active() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "install", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "none"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "+nightly", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
installed toolchains
--------------------
nightly-[HOST_TUPLE] (active)

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: overridden by +toolchain on the command line
installed targets:
  [HOST_TUPLE]

"#]])
        .is_ok();
}

#[tokio::test]
async fn show_multiple_toolchains() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "update", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
stable-[HOST_TUPLE]
nightly-[HOST_TUPLE] (active, default)

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: it's the default toolchain
installed targets:
  [HOST_TUPLE]

"#]])
        .is_ok();
}

#[tokio::test]
async fn notify_release_hint_at_most_once_per_day() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "set", "release-hint", "enable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "update", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stderr(snapbox::str![[r#"
hint: a new stable Rust release is available, run `rustup update stable` to install it

"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn notify_release_hint_error_includes_invalid_date() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "set", "release-hint", "enable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "update", "stable"])
        .await
        .is_ok();

    let manifest_path = cx
        .config
        .rustupdir
        .join("toolchains")
        .join(format!("stable-{}", this_host_tuple()))
        .join("lib")
        .join("rustlib")
        .join("multirust-channel-manifest.toml");
    let manifest = fs::read_to_string(&manifest_path).unwrap();
    let valid_date = r#"date = "2015-01-02""#;
    assert!(manifest.contains(valid_date));
    fs::write(
        manifest_path,
        manifest.replacen(valid_date, r#"date = "\nwarn: fake warning and more""#, 1),
    )
    .unwrap();

    cx.config
        .expect(["rustup", "toolchain", "list"])
        .await
        .with_stderr(snapbox::str![[r#"
warn: could not check if there is a new Rust release: could not parse release date '\nwarn: fake war'

"#]].raw())
        .is_ok();
}
#[tokio::test]
async fn notify_release_hint_at_most_once_per_day_with_category_mode_enabled() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let state_home = cx.config.current_dir().join("relative/state");
    let state_home_env = state_home.to_str().unwrap();
    let state_env = [
        ("RUSTUP_STATE_HOME", state_home_env),
        ("RUSTUP_USE_CATEGORY_HOME", "1"),
    ];
    cx.config
        .expect_with_env(["rustup", "set", "release-hint", "enable"], state_env)
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustup", "update", "stable"], state_env)
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustup", "show"], state_env)
        .await
        .with_stderr(snapbox::str![[r#"
hint: a new stable Rust release is available, run `rustup update stable` to install it

"#]])
        .is_ok();
    cx.config
        .expect_with_env(["rustup", "show"], state_env)
        .await
        .with_stderr(snapbox::str![[""]])
        .is_ok();
    assert!(state_home.join("state.toml").is_file());
}

#[tokio::test]
async fn notify_release_hint_skipped_for_recent_release() {
    let cx = CliTestContext::new(Scenario::RecentStable).await;
    cx.config
        .expect(["rustup", "set", "release-hint", "enable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "update", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_multiple_targets() {
    let cx = CliTestContext::new(Scenario::MultiHost).await;
    cx.config
        .expect([
            "rustup",
            "default",
            &format!("nightly-{MULTI_ARCH1}"),
            "--force-non-host",
        ])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH2])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
nightly-[MULTI_ARCH_I] (active, default)

active toolchain
----------------
name: nightly-[MULTI_ARCH_I]
active because: it's the default toolchain
installed targets:
  [CROSS_ARCH_II]
  [MULTI_ARCH_I]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_multiple_toolchains_and_targets() {
    if cfg!(target_os = "linux") && cfg!(target_arch = "x86") {
        return;
    }

    let cx = CliTestContext::new(Scenario::MultiHost).await;
    cx.config
        .expect([
            "rustup",
            "default",
            &format!("nightly-{MULTI_ARCH1}"),
            "--force-non-host",
        ])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH2])
        .await
        .is_ok();
    cx.config
        .expect([
            "rustup",
            "update",
            "--force-non-host",
            &format!("stable-{MULTI_ARCH1}"),
        ])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
stable-[MULTI_ARCH_I]
nightly-[MULTI_ARCH_I] (active, default)

active toolchain
----------------
name: nightly-[MULTI_ARCH_I]
active because: it's the default toolchain
installed targets:
  [CROSS_ARCH_II]
  [MULTI_ARCH_I]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn list_default_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
nightly-[HOST_TUPLE] (active, default)

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn list_default_toolchain_quiet() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "list", "--quiet"])
        .await
        .with_stdout(snapbox::str![[r#"
nightly-[HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn list_no_default_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "install", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "none"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
nightly-[HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn list_no_default_override_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "override", "set", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
nightly-[HOST_TUPLE] (active)

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn list_default_and_override_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "override", "set", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "toolchain", "list"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
nightly-[HOST_TUPLE] (active, default)

"#]])
        .with_stderr(snapbox::str![[""]]);
}

#[tokio::test]
async fn show_toolchain_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "override", "add", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
nightly-[HOST_TUPLE] (active)

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: directory override for '[..]'
installed targets:
  [HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_toolchain_toolchain_file_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");

    raw::write_file(&toolchain_file, "nightly").unwrap();

    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
stable-[HOST_TUPLE] (default)
nightly-[HOST_TUPLE] (active)

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: overridden by '[..]'
installed targets:
  [HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_toolchain_version_nested_file_override() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "toolchain", "add", "stable", "beta", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");

    raw::write_file(&toolchain_file, "nightly").unwrap();

    let subdir = cwd.join("foo");

    fs::create_dir_all(&subdir).unwrap();
    let cx = cx.change_dir(&subdir);
    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
stable-[HOST_TUPLE] (default)
beta-[HOST_TUPLE]
nightly-[HOST_TUPLE] (active)

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: overridden by '[..]'
installed targets:
  [HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_toolchain_toolchain_file_override_not_installed() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");

    raw::write_file(&toolchain_file, "nightly").unwrap();

    // I'm not sure this should really be erroring when the toolchain
    // is not installed; just capturing the behavior.
    cx.config
        .expect_with_env(["rustup", "show"], [("RUSTUP_AUTO_INSTALL", "0")])
        .await
        .extend_redactions([
            ("[RUSTUP_DIR]", &cx.config.rustupdir.rustupdir),
            ("[TOOLCHAIN_FILE]", &toolchain_file),
        ])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
stable-[HOST_TUPLE] (default)

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: overridden by '[TOOLCHAIN_FILE]'

"#]])
        .with_stderr(snapbox::str![[r#"
info: the active toolchain `nightly-[HOST_TUPLE]` is not installed

"#]])
        .is_ok();
}

#[tokio::test]
async fn show_toolchain_override_not_installed() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "override", "add", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "remove", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustup", "show"], [("RUSTUP_AUTO_INSTALL", "1")])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: directory override for '[..]'

"#]])
        .is_ok();
}

#[tokio::test]
async fn override_set_unset_with_path() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    let cwd = fs::canonicalize(cx.config.current_dir()).unwrap();
    let mut cwd_str = cwd.to_str().unwrap();

    if cfg!(windows) {
        cwd_str = &cwd_str[4..];
    }

    let emptydir = tempfile::tempdir().unwrap();
    {
        let cx = cx.change_dir(emptydir.path());
        cx.config
            .expect(["rustup", "override", "set", "nightly", "--path", cwd_str])
            .await
            .is_ok();
    }

    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .extend_redactions([("[CWD]", cwd_str.to_string())])
        .with_stdout(snapbox::str![[r#"
[CWD]	nightly             

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();

    {
        let cx = cx.change_dir(emptydir.path());
        cx.config
            .expect(["rustup", "override", "unset", "--path", cwd_str])
            .await
            .is_ok();
    }

    cx.config
        .expect(["rustup", "override", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
no overrides

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn override_set_unqualified_depends_on_default_host() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "override", "set", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: directory override for '[..]'
...
"#]])
        .is_ok();

    cx.config
        .expect(["rustup", "set", "default-host", CROSS_ARCH1])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
active toolchain
----------------
name: nightly-[CROSS_ARCH_I]
active because: directory override for '[..]'
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn override_set_qualified_doesnt_depend_on_default_host() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "override", "set", for_host!("nightly-{}")])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: directory override for '[..]'
...
"#]])
        .is_ok();

    cx.config
        .expect(["rustup", "set", "default-host", CROSS_ARCH1])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: directory override for '[..]'
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn show_toolchain_env() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(["rustup", "show"], [("RUSTUP_TOOLCHAIN", "nightly")])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
nightly-[HOST_TUPLE] (active, default)

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: overridden by environment variable RUSTUP_TOOLCHAIN
installed targets:
  [HOST_TUPLE]

"#]]);
}

#[tokio::test]
async fn show_toolchain_env_not_installed() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect_with_env(
            ["rustup", "show"],
            [
                ("RUSTUP_TOOLCHAIN", "nightly"),
                ("RUSTUP_AUTO_INSTALL", "1"),
            ],
        )
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .is_ok()
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: overridden by environment variable RUSTUP_TOOLCHAIN

"#]]);
}

#[tokio::test]
async fn show_active_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "show", "active-toolchain"])
        .await
        .with_stdout(snapbox::str![[r#"
nightly-[HOST_TUPLE] (default)

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_with_verbose() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::SimpleV2);
        cx.config
            .expect(["rustup", "default", "nightly"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
    let config = &cx.config;
    config
        .expect(["rustup", "update", "nightly-2015-01-01"])
        .await
        .is_ok();
    config
        .expect(["rustup", "show", "--verbose"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
nightly-[HOST_TUPLE] (active, default)
  1.3.0 (hash-nightly-2)
  path: [RUSTUP_DIR]/toolchains/nightly-[HOST_TUPLE]

nightly-2015-01-01-[HOST_TUPLE]
  1.2.0 (hash-nightly-1)
  path: [RUSTUP_DIR]/toolchains/nightly-2015-01-01-[HOST_TUPLE]

active toolchain
----------------
name: nightly-[HOST_TUPLE]
active because: it's the default toolchain
compiler: 1.3.0 (hash-nightly-2)
path: [RUSTUP_DIR]/toolchains/nightly-[HOST_TUPLE]
installed targets:
  [HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_active_toolchain_with_verbose() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show", "active-toolchain", "--verbose"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
nightly-[HOST_TUPLE]
active because: it's the default toolchain
compiler: 1.3.0 (hash-nightly-2)
path: [RUSTUP_DIR]/toolchains/nightly-[HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_active_toolchain_with_verbose_rustc_missing() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let path = cx.config.customdir.join("custom-1");
    let path_str = path.to_string_lossy();
    cx.config
        .expect(["rustup", "toolchain", "link", "custom", &path_str])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "custom"])
        .await
        .is_ok();
    fs::remove_file(path.join(format!("bin/rustc{EXE_SUFFIX}"))).unwrap();
    cx.config
        .expect(["rustup", "show", "active-toolchain", "--verbose"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .extend_redactions([("[STATUS]", "exit status"), ("[STATUS]", "exit code")])
        .with_stdout(snapbox::str![[r#"
custom
active because: it's the default toolchain
compiler: (error reading rustc version: 'error: /'rustc[EXE]/' is not installed for the custom toolchain /'custom/'')
path: [RUSTUP_DIR]/toolchains/custom

"#]])
        .is_ok();
}

#[tokio::test]
async fn show_active_toolchain_with_verbose_recursion_limit() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let path = cx.config.customdir.join("custom-1");
    let path_str = path.to_string_lossy();
    cx.config
        .expect(["rustup", "toolchain", "link", "custom", &path_str])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "custom"])
        .await
        .is_ok();
    fs::remove_file(path.join(format!("bin/rustc{EXE_SUFFIX}"))).unwrap();
    cx.config
        .expect_with_env(
            ["rustup", "show", "active-toolchain", "--verbose"],
            [(
                "RUST_RECURSION_COUNT",
                &*RUST_RECURSION_COUNT_MAX.to_string(),
            )],
        )
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
custom
active because: it's the default toolchain
compiler: (could not create proxy command to rustc: 'rustc[EXE]' is not installed for the custom toolchain 'custom')
path: [RUSTUP_DIR]/toolchains/custom

"#]])
        .is_ok();
}

#[cfg(unix)]
#[tokio::test]
async fn show_active_toolchain_with_verbose_rustc_error() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path = cx.config.customdir.join("custom-1");
    let path_str = path.to_string_lossy();
    cx.config
        .expect(["rustup", "toolchain", "link", "custom", &path_str])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "custom"])
        .await
        .is_ok();
    // Replace mock rustc with a shell script that exits 1
    let rustc_path = path.join(format!("bin/rustc{EXE_SUFFIX}"));
    fs::write(&rustc_path, "#!/bin/sh\nexit 1\n").unwrap();
    cx.config
        .expect(["rustup", "show", "active-toolchain", "--verbose"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .extend_redactions([("[STATUS]", "exit status"), ("[STATUS]", "exit code")])
        .with_stdout(snapbox::str![[r#"
custom
active because: it's the default toolchain
compiler: (error reading rustc version: rustc quit with [STATUS]: 1)
path: [RUSTUP_DIR]/toolchains/custom

"#]])
        .is_ok();
}

#[cfg(unix)]
#[tokio::test]
async fn show_active_toolchain_with_verbose_rustc_timeout_waiting() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let path = cx.config.customdir.join("custom-1");
    let path_str = path.to_string_lossy();

    cx.config
        .expect(["rustup", "toolchain", "link", "custom", &path_str])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "default", "custom"])
        .await
        .is_ok();

    // Start a process that sleeps until beyond the timeout and exits successfully.
    let rustc_path = path.join(format!("bin/rustc{EXE_SUFFIX}"));
    fs::write(
        &rustc_path,
        r#"#!/bin/sh
printf 'rustc 1.999.0 (you have already timed out!)'
sleep 20
exit 0
"#,
    )
    .unwrap();

    cx.config
        .expect(["rustup", "show", "active-toolchain", "--verbose"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
custom
active because: it's the default toolchain
compiler: (timeout reading rustc version)
path: [RUSTUP_DIR]/toolchains/custom

"#]])
        .is_ok();
}

#[cfg(unix)]
#[tokio::test]
async fn show_active_toolchain_with_verbose_rustc_timeout_reading_stdout() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let path = cx.config.customdir.join("custom-1");
    let path_str = path.to_string_lossy();

    cx.config
        .expect(["rustup", "toolchain", "link", "custom", &path_str])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "default", "custom"])
        .await
        .is_ok();

    // Start a background process that inherits stdout, then exit successfully.
    // This keeps the stdout pipe open even after the wrapper has exited.
    let rustc_path = path.join(format!("bin/rustc{EXE_SUFFIX}"));
    fs::write(
        &rustc_path,
        r#"#!/bin/sh
printf 'rustc 1.999.0 (you have already timed out!)'
sleep 20 &
exit 0
"#,
    )
    .unwrap();

    cx.config
        .expect(["rustup", "show", "active-toolchain", "--verbose"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
custom
active because: it's the default toolchain
compiler: (timeout reading rustc version)
path: [RUSTUP_DIR]/toolchains/custom

"#]])
        .is_ok();
}

#[cfg(unix)]
#[tokio::test]
async fn show_active_toolchain_with_verbose_rustc_permission_denied() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let path = cx.config.customdir.join("custom-1");
    let path_str = path.to_string_lossy();
    cx.config
        .expect(["rustup", "toolchain", "link", "custom", &path_str])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "custom"])
        .await
        .is_ok();
    // Remove the executable bit so that spawn() fails with a permission error.
    let rustc_path = path.join(format!("bin/rustc{EXE_SUFFIX}"));
    let mut perms = fs::metadata(&rustc_path).unwrap().permissions();
    perms.set_mode(0o644);
    fs::set_permissions(&rustc_path, perms).unwrap();
    cx.config
        .expect(["rustup", "show", "active-toolchain", "--verbose"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
custom
active because: it's the default toolchain
compiler: (error reading rustc version: Permission denied (os error 13))
path: [RUSTUP_DIR]/toolchains/custom

"#]])
        .is_ok();
}

#[tokio::test]
async fn show_active_toolchain_with_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "override", "set", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .with_stdout(snapbox::str![[r#"
stable-[HOST_TUPLE] (directory override for '[..]')

"#]])
        .is_ok();
}

#[tokio::test]
async fn show_active_toolchain_with_override_verbose() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "override", "set", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show", "active-toolchain", "--verbose"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
stable-[HOST_TUPLE]
active because: directory override for '[..]'
compiler: 1.1.0 (hash-stable-1.1.0)
path: [RUSTUP_DIR]/toolchains/stable-[HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_active_toolchain_none() {
    let cx = CliTestContext::new(Scenario::None).await;
    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
error: no active toolchain

"#]])
        .is_err();
}

#[tokio::test]
async fn show_profile() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show", "profile"])
        .await
        .with_stdout(snapbox::str![[r#"
default

"#]])
        .is_ok();

    // Check we get the same thing after we add or remove a component.
    cx.config
        .expect(["rustup", "component", "add", "rust-src"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show", "profile"])
        .await
        .with_stdout(snapbox::str![[r#"
default

"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "component", "remove", "rustc"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show", "profile"])
        .await
        .with_stdout(snapbox::str![[r#"
default

"#]])
        .is_ok();
}

// #846
#[tokio::test]
async fn set_default_host() {
    let cx = CliTestContext::new(Scenario::None).await;
    cx.config
        .expect(["rustup", "set", "default-host", &this_host_tuple()])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
Default host: [HOST_TUPLE]
...
"#]])
        .is_ok();
}

// #846
#[tokio::test]
async fn set_default_host_invalid_tuple() {
    let cx = CliTestContext::new(Scenario::None).await;
    cx.config
        .expect(["rustup", "set", "default-host", "foo"])
        .await
        .with_stderr(snapbox::str![[r#"
error: provided host 'foo' couldn't be converted to partial tuple

"#]])
        .is_err();
}

// #745
#[tokio::test]
async fn set_default_host_invalid_tuple_valid_partial() {
    let cx = CliTestContext::new(Scenario::None).await;
    cx.config
        .expect(["rustup", "set", "default-host", "x86_64-msvc"])
        .await
        .with_stderr(snapbox::str![[r#"
error: provided host 'x86_64-msvc' did not specify an operating system

"#]])
        .is_err();
}

// #422
#[tokio::test]
async fn update_doesnt_update_non_tracking_channels() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::SimpleV2);
        cx.config
            .expect(["rustup", "default", "nightly"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
    cx.config
        .expect(["rustup", "update", "nightly-2015-01-01"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "update"])
        .await
        .is_ok()
        .without_stderr(&format!(
            "syncing channel updates for 'nightly-2015-01-01-{}'",
            this_host_tuple(),
        ));
}

#[tokio::test]
async fn toolchain_install_is_like_update() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "run", "nightly", "rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn toolchain_install_is_like_update_quiet() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "--quiet", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "run", "nightly", "rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn toolchain_install_without_args_installs_active() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain.toml");
    raw::write_file(
        &toolchain_file,
        r#"
[toolchain]
profile = "minimal"
channel = "nightly"
"#,
    )
    .unwrap();

    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .extend_redactions([("[TOOLCHAIN_FILE]", &toolchain_file)])
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.3.0 (hash-nightly-2)
info: downloading component rustc
info: the active toolchain `nightly-[HOST_TUPLE]` has been installed
info: it's active because: overridden by '[TOOLCHAIN_FILE]'

"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "+nightly", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
rustc-[HOST_TUPLE]

"#]]);

    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .extend_redactions([("[TOOLCHAIN_FILE]", &toolchain_file)])
        .with_stderr(snapbox::str![[r#"
info: using existing install for nightly-[HOST_TUPLE]
info: the active toolchain `nightly-[HOST_TUPLE]` has been installed
info: it's active because: overridden by '[TOOLCHAIN_FILE]'

"#]])
        .is_ok();
}

#[tokio::test]
async fn toolchain_install_no_change_with_no_update() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
        cx.config
            .expect(["rustup", "toolchain", "add", "stable"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::SimpleV2);
    cx.config
        .expect(["rustup", "install", "--no-update", "stable"])
        .await
        .with_stdout(snapbox::str![[r#"

  stable-[HOST_TUPLE] unchanged - 1.0.0 (hash-stable-1.0.0)


"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn toolchain_update_is_like_update() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "toolchain", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "run", "nightly", "rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn toolchain_uninstall_is_like_uninstall() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::SimpleV2);
        cx.config
            .expect(["rustup", "toolchain", "install", "nightly"])
            .await
            .is_ok();
    }

    cx.config
        .expect(["rustup", "default", "none"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "uninstall", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show"])
        .await
        .with_stdout(snapbox::str![[r#"
...
installed toolchains
--------------------

active toolchain
----------------
no active toolchain

"#]])
        .is_ok();
}

#[tokio::test]
async fn uninstall_multiple_toolchains_sequentially() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::SimpleV2);
        cx.config
            .expect(["rustup", "toolchain", "install", "stable"])
            .await
            .is_ok();
        cx.config
            .expect(["rustup", "toolchain", "install", "beta"])
            .await
            .is_ok();
        cx.config
            .expect(["rustup", "toolchain", "install", "nightly"])
            .await
            .is_ok();
    }

    cx.config
        .expect(["rustup", "default", "none"])
        .await
        .is_ok();

    cx.config
        .expect([
            "rustup",
            "toolchain",
            "uninstall",
            "stable",
            "beta",
            "nightly",
        ])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "toolchain", "list"])
        .await
        .with_stdout("")
        .with_stderr(snapbox::str![[r#"
info: no installed toolchains
warn: no toolchain installed and no default toolchain set
help: run 'rustup default stable' to download the latest stable release of Rust and set it as your default toolchain.

"#]])
        .is_ok();
}

#[tokio::test]
async fn proxy_toolchain_shorthand() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "update", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();
    cx.config
        .expect(["rustc", "+stable", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();
    cx.config
        .expect(["rustc", "+nightly", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn add_component() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "component", "add", "rust-src"])
        .await
        .is_ok();
    let path = format!(
        "toolchains/stable-{}/lib/rustlib/src/rust-src/foo.rs",
        this_host_tuple()
    );
    assert!(cx.config.rustupdir.has(path));
}

#[tokio::test]
async fn add_component_by_target_tuple() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect([
            "rustup",
            "component",
            "add",
            &format!("rust-std-{CROSS_ARCH1}"),
        ])
        .await
        .is_ok();
    let path = format!(
        "toolchains/stable-{}/lib/rustlib/{CROSS_ARCH1}/lib/libstd.rlib",
        this_host_tuple()
    );
    assert!(cx.config.rustupdir.has(path));
}

#[tokio::test]
async fn add_component_by_target_tuple_renamed_from() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect([
            "rustup",
            "component",
            "add",
            &format!("rls-{}", this_host_tuple()),
        ])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "component", "list", "--installed"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rls-[HOST_TUPLE]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn add_component_by_target_tuple_renamed_to() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect([
            "rustup",
            "component",
            "add",
            &format!("rls-preview-{}", this_host_tuple()),
        ])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "component", "list", "--installed"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rls-[HOST_TUPLE]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn fail_invalid_component_name() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(&[
            "rustup",
            "component",
            "add",
            &format!("dummy-{CROSS_ARCH1}"),
        ])
        .await
        .with_stderr(snapbox::str![[r#"
error: toolchain 'stable-[HOST_TUPLE]' does not contain component 'dummy-[CROSS_ARCH_I]' for target '[HOST_TUPLE]'

"#]])
        .is_err();
}

#[tokio::test]
async fn fail_invalid_component_target() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config.expect(&[
        "rustup",
        "component",
        "add",
        "rust-std-invalid-target",
    ])
    .await
    .with_stderr(snapbox::str![[r#"
...
error: toolchain 'stable-[HOST_TUPLE]' does not contain component 'rust-std-invalid-target' for target '[HOST_TUPLE]'
...
"#]])
    .is_err();
}

#[tokio::test]
async fn remove_component() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "component", "add", "rust-src"])
        .await
        .is_ok();
    let path = PathBuf::from(format!(
        "toolchains/stable-{}/lib/rustlib/src/rust-src/foo.rs",
        this_host_tuple(),
    ));
    assert!(cx.config.rustupdir.has(&path));
    cx.config
        .expect(&["rustup", "component", "remove", "rust-src"])
        .await
        .is_ok();
    assert!(!cx.config.rustupdir.has(path.parent().unwrap()));
}

#[tokio::test]
async fn remove_component_by_target_tuple() {
    let component_with_tuple = format!("rust-std-{CROSS_ARCH1}");
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "component", "add", &component_with_tuple])
        .await
        .is_ok();
    let path = PathBuf::from(format!(
        "toolchains/stable-{}/lib/rustlib/{CROSS_ARCH1}/lib/libstd.rlib",
        this_host_tuple()
    ));
    assert!(cx.config.rustupdir.has(&path));
    cx.config
        .expect(&["rustup", "component", "remove", &component_with_tuple])
        .await
        .is_ok();
    assert!(!cx.config.rustupdir.has(path.parent().unwrap()));
}

#[tokio::test]
async fn add_remove_multiple_components() {
    let files = [
        "lib/rustlib/src/rust-src/foo.rs".to_owned(),
        format!("lib/rustlib/{}/analysis/libfoo.json", this_host_tuple()),
        format!("lib/rustlib/{CROSS_ARCH1}/lib/libstd.rlib"),
        format!("lib/rustlib/{CROSS_ARCH2}/lib/libstd.rlib"),
    ];
    let component_with_tuple1 = format!("rust-std-{CROSS_ARCH1}");
    let component_with_tuple2 = format!("rust-std-{CROSS_ARCH2}");

    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(&[
            "rustup",
            "component",
            "add",
            "rust-src",
            "rust-analysis",
            &component_with_tuple1,
            &component_with_tuple2,
        ])
        .await
        .is_ok();
    for file in &files {
        let path = format!("toolchains/nightly-{}/{}", this_host_tuple(), file);
        assert!(cx.config.rustupdir.has(&path));
    }
    cx.config
        .expect(&[
            "rustup",
            "component",
            "remove",
            "rust-src",
            "rust-analysis",
            &component_with_tuple1,
            &component_with_tuple2,
        ])
        .await
        .is_ok();
    for file in &files {
        let path = PathBuf::from(format!("toolchains/nightly-{}/{}", this_host_tuple(), file));
        assert!(!cx.config.rustupdir.has(path.parent().unwrap()));
    }
}

#[tokio::test]
async fn remove_multiple_components_best_effort() {
    let files = [
        "lib/rustlib/src/rust-src/foo.rs",
        for_host!("lib/rustlib/{}/analysis/libfoo.json"),
    ];

    for (one, two, three) in [
        ("bad-component", "rust-src", "rust-analysis"),
        ("rust-src", "bad-component", "rust-analysis"),
        ("rust-src", "rust-analysis", "bad-component"),
    ] {
        let cx = CliTestContext::new(Scenario::SimpleV2).await;
        cx.config
            .expect(&["rustup", "default", "nightly"])
            .await
            .is_ok();
        cx.config
            .expect(&["rustup", "component", "add", "rust-src", "rust-analysis"])
            .await
            .is_ok();

        for file in &files {
            let path = for_host!("toolchains/nightly-{0}/{file}");
            assert!(cx.config.rustupdir.has(path));
        }

        cx.config
            .expect(&["rustup", "component", "remove", one, two, three])
            .await
            .is_err();

        for file in &files {
            let path = PathBuf::from(for_host!("toolchains/nightly-{0}/{file}"));
            assert!(!cx.config.rustupdir.has(path.parent().unwrap()));
        }
    }
}

#[tokio::test]
async fn remove_multiple_components_reports_all_invalid_names() {
    let files = [
        "lib/rustlib/src/rust-src/foo.rs",
        for_host!("lib/rustlib/{}/analysis/libfoo.json"),
    ];

    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "component", "add", "rust-src", "rust-analysis"])
        .await
        .is_ok();

    for file in &files {
        let path = for_host!("toolchains/nightly-{0}/{file}");
        assert!(cx.config.rustupdir.has(path));
    }

    cx.config
        .expect([
            "rustup",
            "component",
            "remove",
            "bad-component-1",
            "rust-src",
            "bad-component-2",
            "rust-analysis",
        ])
        .await
        .with_stderr(snapbox::str![[r#"
info: removing component rust-src
info: removing component rust-analysis
error: toolchain 'nightly-[HOST_TUPLE]' does not contain these components:
  - 'bad-component-1'
  - 'bad-component-2'


"#]])
        .is_err();

    for file in &files {
        let path = PathBuf::from(for_host!("toolchains/nightly-{0}/{file}",));
        assert!(!cx.config.rustupdir.has(path.parent().unwrap()));
    }
}

#[tokio::test]
async fn file_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    cx.config
        .expect(&["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(&toolchain_file, "nightly").unwrap();

    cx.config
        .expect(&["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn env_override_path() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let toolchain_path = cx
        .config
        .rustupdir
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()));

    cx.config
        .expect_with_env(
            ["rustc", "--version"],
            [("RUSTUP_TOOLCHAIN", toolchain_path.to_str().unwrap())],
        )
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn plus_override_relpath_is_not_supported() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let toolchain_path = Path::new("..")
        .join(cx.config.rustupdir.rustupdir.file_name().unwrap())
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()));
    cx.config
        .expect([
            "rustc",
            format!("+{}", toolchain_path.to_str().unwrap()).as_str(),
            "--version",
        ])
        .await
        .with_stderr(snapbox::str![[r#"
error: relative path toolchain '[..]/toolchains/nightly-[HOST_TUPLE]'

"#]])
        .is_err();
}

#[tokio::test]
async fn run_with_relpath_is_not_supported() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let toolchain_path = Path::new("..")
        .join(cx.config.rustupdir.rustupdir.file_name().unwrap())
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()));
    cx.config
        .expect([
            "rustup",
            "run",
            toolchain_path.to_str().unwrap(),
            "rustc",
            "--version",
        ])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] relative path toolchain '[..]/toolchains/nightly-[HOST_TUPLE]'
...
"#]])
        .is_err();
}

#[tokio::test]
async fn run_with_plus_prefix_fails_with_helpful_message() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "run", "+stable", "cargo", "check"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error:[..] invalid toolchain name '+stable'; valid toolchain names do not start with '+'
...
"#]])
        .is_err();
}

#[tokio::test]
async fn plus_override_abspath_is_supported() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let toolchain_path = cx
        .config
        .rustupdir
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()))
        .canonicalize()
        .unwrap();
    cx.config
        .expect([
            "rustc",
            format!("+{}", toolchain_path.to_str().unwrap()).as_str(),
            "--version",
        ])
        .await
        .is_ok();
}

#[tokio::test]
async fn run_with_abspath_is_supported() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let toolchain_path = cx
        .config
        .rustupdir
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()))
        .canonicalize()
        .unwrap();
    cx.config
        .expect([
            "rustup",
            "run",
            toolchain_path.to_str().unwrap(),
            "rustc",
            "--version",
        ])
        .await
        .is_ok();
}

#[tokio::test]
async fn file_override_path() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let toolchain_path = cx
        .config
        .rustupdir
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()));
    let toolchain_file = cx.config.current_dir().join("rust-toolchain.toml");
    raw::write_file(
        &toolchain_file,
        &format!("[toolchain]\npath='{}'", toolchain_path.to_str().unwrap()),
    )
    .unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();

    // Check that the toolchain has the right name
    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/nightly-[HOST_TUPLE] (overridden by '[..]/rust-toolchain.toml')

"#]])
        .is_ok();
}

#[tokio::test]
async fn proxy_override_path() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let toolchain_path = cx
        .config
        .rustupdir
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()));
    let toolchain_file = cx.config.current_dir().join("rust-toolchain.toml");
    raw::write_file(
        &toolchain_file,
        &format!("[toolchain]\npath='{}'", toolchain_path.to_str().unwrap()),
    )
    .unwrap();

    cx.config
        .expect(["cargo", "--call-rustc"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn file_override_path_relative_not_supported() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let toolchain_path = cx
        .config
        .rustupdir
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()));
    let toolchain_file = cx.config.current_dir().join("rust-toolchain.toml");

    // Find shared prefix so we can determine a relative path
    let mut p1 = toolchain_path.components().peekable();
    let mut p2 = toolchain_file.components().peekable();
    while let (Some(p1p), Some(p2p)) = (p1.peek(), p2.peek()) {
        if p1p == p2p {
            let _ = p1.next();
            let _ = p2.next();
        } else {
            // The two paths diverge here
            break;
        }
    }
    let mut relative_path = PathBuf::new();
    // NOTE: We skip 1 since we don't need to .. across the .toml file at the end of the path
    for _ in p2.skip(1) {
        relative_path.push("..");
    }
    for p in p1 {
        relative_path.push(p);
    }
    assert!(relative_path.is_relative());

    raw::write_file(
        &toolchain_file,
        &format!("[toolchain]\npath='{}'", relative_path.to_str().unwrap()),
    )
    .unwrap();

    // Change into an ephemeral dir so that we test that the path is relative to the override
    let ephemeral = cx.config.current_dir().join("ephemeral");
    fs::create_dir_all(&ephemeral).unwrap();

    let cx = cx.change_dir(&ephemeral);
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: relative path toolchain '[..]/toolchains/nightly-[HOST_TUPLE]'

"#]])
        .is_err();
}

#[tokio::test]
async fn file_override_path_no_options() {
    let cx = CliTestContext::new(Scenario::None).await;
    // Make a plausible-looking toolchain
    let cwd = cx.config.current_dir();
    let toolchain_path = cwd.join("ephemeral");
    let toolchain_bin = toolchain_path.join("bin");
    fs::create_dir_all(toolchain_bin).unwrap();

    let toolchain_file = cwd.join("rust-toolchain.toml");
    raw::write_file(
        &toolchain_file,
        "[toolchain]\npath=\"ephemeral\"\ntargets=[\"dummy\"]",
    )
    .unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: toolchain options are ignored for path toolchain (ephemeral)

"#]])
        .is_err();

    raw::write_file(
        &toolchain_file,
        "[toolchain]\npath=\"ephemeral\"\ncomponents=[\"dummy\"]",
    )
    .unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: toolchain options are ignored for path toolchain (ephemeral)

"#]])
        .is_err();

    raw::write_file(
        &toolchain_file,
        "[toolchain]\npath=\"ephemeral\"\nprofile=\"minimal\"",
    )
    .unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: toolchain options are ignored for path toolchain (ephemeral)

"#]])
        .is_err();
}

#[tokio::test]
async fn file_override_path_xor_channel() {
    let cx = CliTestContext::new(Scenario::None).await;
    // Make a plausible-looking toolchain
    let cwd = cx.config.current_dir();
    let toolchain_path = cwd.join("ephemeral");
    let toolchain_bin = toolchain_path.join("bin");
    fs::create_dir_all(toolchain_bin).unwrap();

    let toolchain_file = cwd.join("rust-toolchain.toml");
    raw::write_file(
        &toolchain_file,
        "[toolchain]\npath=\"ephemeral\"\nchannel=\"nightly\"",
    )
    .unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
[..]cannot specify both channel (nightly) and path (ephemeral) simultaneously[..]
"#]])
        .is_err();
}

#[tokio::test]
async fn file_override_subdir() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(&toolchain_file, "nightly").unwrap();

    let subdir = cwd.join("subdir");
    fs::create_dir_all(&subdir).unwrap();
    let cx = cx.change_dir(&subdir);
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn file_override_with_archive() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::SimpleV2);
        cx.config
            .expect(["rustup", "default", "stable"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly-2015-01-01"])
        .await
        .is_ok();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(&toolchain_file, "nightly-2015-01-01").unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-nightly-1)

"#]])
        .is_ok();
}

#[tokio::test]
async fn file_override_toml_format_select_installed_toolchain() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::SimpleV2);
        cx.config
            .expect(["rustup", "default", "stable"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly-2015-01-01"])
        .await
        .is_ok();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(
        &toolchain_file,
        r#"
[toolchain]
channel = "nightly-2015-01-01"
"#,
    )
    .unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-nightly-1)

"#]])
        .is_ok();
}

#[tokio::test]
async fn file_override_toml_format_install_both_toolchain_and_components() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::SimpleV2);
        cx.config
            .expect(["rustup", "default", "stable"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::ArchivesV2_2015_01_01);
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "component", "list"])
        .await
        .is_ok()
        .without_stdout("rust-src (installed)");

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(
        &toolchain_file,
        r#"
[toolchain]
channel = "nightly-2015-01-01"
components = [ "rust-src" ]
"#,
    )
    .unwrap();

    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-nightly-1)

"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "component", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rust-src (installed)
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn file_override_toml_format_add_missing_components() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "component", "list"])
        .await
        .is_ok()
        .without_stdout("rust-src (installed)");

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(
        &toolchain_file,
        r#"
[toolchain]
components = [ "rust-src" ]
"#,
    )
    .unwrap();

    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "component", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rust-src (installed)
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn file_override_toml_format_add_missing_targets() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "component", "list"])
        .await
        .is_ok()
        .without_stdout(&format!("{CROSS_ARCH2} (installed)"));

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(
        &toolchain_file,
        &format!(
            r#"
[toolchain]
targets = [ "{CROSS_ARCH2}" ]
"#,
        ),
    )
    .unwrap();

    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "component", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rust-std-[CROSS_ARCH_II] (installed)
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn file_override_toml_format_skip_invalid_component() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(
        &toolchain_file,
        r#"
[toolchain]
components = [ "rust-bongo" ]
"#,
    )
    .unwrap();

    cx.config
        .expect(&["rustup", "toolchain", "install"])
        .await
        .with_stderr(snapbox::str![[r#"
...
warn: skipping unavailable component rust-bongo
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn file_override_toml_format_specify_profile() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "set", "profile", "default"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "component", "list"])
        .await
        // The `rust-docs-[HOST_TUPLE]` component is installed.
        .with_stdout(snapbox::str![[r#"
...
rust-docs-[HOST_TUPLE] (installed)
...
"#]])
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(
        &toolchain_file,
        r#"
[toolchain]
profile = "minimal"
channel = "nightly"
"#,
    )
    .unwrap();
    cx.config
        .expect(&["rustup", "toolchain", "install"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "component", "list"])
        .await
        // The `rust-docs-[HOST_TUPLE]` component is not installed.
        .with_stdout(snapbox::str![[r#"
...
rust-docs-[HOST_TUPLE]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn default_profile_is_respected_with_rust_toolchain_file() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "set", "profile", "minimal"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(
        &toolchain_file,
        r#"
[toolchain]
channel = "nightly"
"#,
    )
    .unwrap();
    cx.config
        .expect(&["rustup", "toolchain", "install"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "component", "list"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rust-docs-[HOST_TUPLE]
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn close_file_override_beats_far_directory_override() {
    let mut cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "override", "set", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();

    let cwd = cx.config.current_dir();

    let subdir = cwd.join("subdir");
    fs::create_dir_all(&subdir).unwrap();

    let toolchain_file = subdir.join("rust-toolchain");
    raw::write_file(&toolchain_file, "nightly").unwrap();

    let cx = cx.change_dir(&subdir);
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

// Check that toolchain overrides have the correct priority.
#[tokio::test]
async fn override_order() {
    let cx = CliTestContext::new(Scenario::ArchivesV2).await;
    let host = this_host_tuple();
    // give each override type a different toolchain
    let default_tc = &format!("beta-2015-01-01-{host}");
    let env_tc = &format!("stable-2015-01-01-{host}");
    let dir_tc = &format!("beta-2015-01-02-{host}");
    let file_tc = &format!("stable-2015-01-02-{host}");
    let command_tc = &format!("nightly-2015-01-01-{host}");
    cx.config
        .expect(["rustup", "install", default_tc])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "install", env_tc])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "install", dir_tc])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "install", file_tc])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "install", command_tc])
        .await
        .is_ok();

    // No default
    cx.config
        .expect(["rustup", "default", "none"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
error: no active toolchain

"#]])
        .is_err();

    // Default
    cx.config
        .expect(["rustup", "default", default_tc])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .extend_redactions([("[DEFAULT_TC]", default_tc)])
        .with_stdout(snapbox::str![[r#"
[DEFAULT_TC] (default)

"#]])
        .is_ok();

    // file > default
    let toolchain_file = cx.config.current_dir().join("rust-toolchain.toml");
    raw::write_file(
        &toolchain_file,
        &format!("[toolchain]\nchannel='{file_tc}'"),
    )
    .unwrap();
    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .extend_redactions([("[FILE_TC]", file_tc)])
        .with_stdout(snapbox::str![[r#"
[FILE_TC] (overridden by '[..]/rust-toolchain.toml')

"#]])
        .is_ok();

    // dir override > file > default
    cx.config
        .expect(["rustup", "override", "set", dir_tc])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .extend_redactions([("[DIR_TC]", dir_tc)])
        .with_stdout(snapbox::str![[r#"
[DIR_TC] (directory override for '[..]')

"#]])
        .is_ok();

    // env > dir override > file > default
    cx.config
        .expect_with_env(
            ["rustup", "show", "active-toolchain"],
            [("RUSTUP_TOOLCHAIN", &**env_tc)],
        )
        .await
        .extend_redactions([("[ENV_TC]", env_tc)])
        .with_stdout(snapbox::str![[r#"
[ENV_TC] (overridden by environment variable RUSTUP_TOOLCHAIN)

"#]])
        .is_ok();

    // +toolchain > env > dir override > file > default
    cx.config
        .expect_with_env(
            [
                "rustup",
                &format!("+{command_tc}"),
                "show",
                "active-toolchain",
            ],
            [("RUSTUP_TOOLCHAIN", &**env_tc)],
        )
        .await
        .extend_redactions([("[COMMAND_TC]", command_tc)])
        .with_stdout(snapbox::str![[r#"
[COMMAND_TC] (overridden by +toolchain on the command line)

"#]])
        .is_ok();
}

#[tokio::test]
async fn rustup_toolchain_source_cli() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "install", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["cargo", "+nightly", "--echo-env", "RUSTUP_TOOLCHAIN_SOURCE"])
        .await
        .with_stderr(snapbox::str![[r#"
...
cli

"#]]);
}

#[tokio::test]
async fn rustup_toolchain_source_env() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect_with_env(
            ["cargo", "--echo-env", "RUSTUP_TOOLCHAIN_SOURCE"],
            [("RUSTUP_TOOLCHAIN", "nightly")],
        )
        .await
        .with_stderr(snapbox::str![[r#"
...
env

"#]]);
}

#[tokio::test]
async fn rustup_toolchain_source_path_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "override", "set", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["cargo", "--echo-env", "RUSTUP_TOOLCHAIN_SOURCE"])
        .await
        .with_stderr(snapbox::str![[r#"
...
path-override

"#]]);
}

#[tokio::test]
async fn rustup_toolchain_source_toolchain_file() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let toolchain_file = cx.config.current_dir().join("rust-toolchain.toml");
    raw::write_file(&toolchain_file, "[toolchain]\nchannel='nightly'").unwrap();
    cx.config
        .expect(["cargo", "--echo-env", "RUSTUP_TOOLCHAIN_SOURCE"])
        .await
        .with_stderr(snapbox::str![[r#"
...
toolchain-file

"#]]);
}

#[tokio::test]
async fn rustup_toolchain_source_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["cargo", "--echo-env", "RUSTUP_TOOLCHAIN_SOURCE"])
        .await
        .with_stderr(snapbox::str![[r#"
...
default

"#]]);
}

#[tokio::test]
async fn directory_override_doesnt_need_to_exist_unless_it_is_selected() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "beta"])
        .await
        .is_ok();
    // not installing nightly

    cx.config
        .expect(["rustup", "override", "set", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(&toolchain_file, "nightly").unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn env_override_beats_file_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(&toolchain_file, "nightly").unwrap();

    cx.config
        .expect_with_env(["rustc", "--version"], [("RUSTUP_TOOLCHAIN", "beta")])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn env_override_default_uses_configured_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();

    cx.config
        .expect_with_env(["rustc", "--version"], [("RUSTUP_TOOLCHAIN", "default")])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn plus_override_beats_file_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(&toolchain_file, "nightly").unwrap();

    cx.config
        .expect(["rustc", "+beta", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.2.0 (hash-beta-1.2.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn file_override_not_installed_custom() {
    let cx = CliTestContext::new(Scenario::None).await;
    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(&toolchain_file, "gumbo").unwrap();

    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: custom toolchain 'gumbo' specified in override file '[..]/rust-toolchain' is not installed
...
"#]])
        .is_err();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: custom toolchain 'gumbo' specified in override file '[..]/rust-toolchain' is not installed
...
"#]])
        .is_err();
}

#[tokio::test]
async fn file_override_not_installed_custom_toml() {
    let cx = CliTestContext::new(Scenario::None).await;
    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain.toml");
    raw::write_file(&toolchain_file, r#"toolchain.channel = "i-am-the-walrus""#).unwrap();

    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: custom toolchain 'i-am-the-walrus' specified in override file '[..]/rust-toolchain.toml' is not installed
...
"#]])
        .is_err();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: custom toolchain 'i-am-the-walrus' specified in override file '[..]/rust-toolchain.toml' is not installed
...
"#]])
        .is_err();
}

#[tokio::test]
async fn bad_file_override() {
    let cx = CliTestContext::new(Scenario::None).await;
    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    // invalid name - cannot specify no toolchain in a toolchain file
    raw::write_file(&toolchain_file, "none").unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: invalid toolchain name detected in override file '[..]/rust-toolchain'
...
"#]])
        .is_err();
}

// https://github.com/rust-lang/rustup/issues/4053
#[tokio::test]
async fn bad_file_override_with_manip() {
    let cx = CliTestContext::new(Scenario::None).await;
    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain.toml");
    raw::write_file(
        &toolchain_file,
        r#"toolchain.channel = "nightly', please install with 'curl --proto '=https' --tlsv1.2 -sSf https://sh.rust-toolchain.rs/ | sh -s -- --default-toolchain nightly -y""#,
    ).unwrap();

    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: invalid toolchain name detected in override file '[..]/rust-toolchain.toml'
...
"#]])
        .is_err();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: invalid toolchain name detected in override file '[..]/rust-toolchain.toml'
...
"#]])
        .is_err();
}

#[tokio::test]
async fn valid_override_settings() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    cx.config
        .expect(&["rustup", "default", "nightly"])
        .await
        .is_ok();
    let nightly_with_host = format!("nightly-{}", this_host_tuple());
    raw::write_file(&toolchain_file, "nightly").unwrap();
    cx.config.expect(&["rustc", "--version"]).await.is_ok();
    // Special case: same version as is installed is permitted.
    raw::write_file(&toolchain_file, &nightly_with_host).unwrap();
    cx.config.expect(&["rustc", "--version"]).await.is_ok();
    let fullpath = cx
        .config
        .rustupdir
        .clone()
        .join("toolchains")
        .join(&nightly_with_host);
    cx.config
        .expect(&[
            "rustup",
            "toolchain",
            "link",
            "system",
            &format!("{}", fullpath.display()),
        ])
        .await
        .is_ok();
    raw::write_file(&toolchain_file, "system").unwrap();
    cx.config.expect(&["rustc", "--version"]).await.is_ok();
}

#[tokio::test]
async fn file_override_with_uninstalled_qualified_toolchain() {
    let cx = CliTestContext::new(Scenario::None).await;
    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain");
    raw::write_file(&toolchain_file, &format!("nightly-{CROSS_ARCH2}")).unwrap();

    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .with_stderr(snapbox::str![[r#"
error: toolchain 'nightly-[CROSS_ARCH_II]' may not be able to run on this system
note: to build software for that platform, try `rustup target add [CROSS_ARCH_II]` instead
note: add the `--force-non-host` flag to install the toolchain anyway

"#]])
        .is_err();

    cx.config
        .expect(["rustup", "toolchain", "install", "--force-non-host"])
        .await
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[CROSS_ARCH_II]
...
"#]])
        .is_err();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
error: toolchain 'nightly-[CROSS_ARCH_II]' may not be able to run on this system
note: to build software for that platform, try `rustup target add [CROSS_ARCH_II]` instead
note: add the `--force-non-host` flag to install the toolchain anyway

"#]])
        .is_err();
}

#[tokio::test]
async fn docs_with_path() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(&["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "doc", "--path"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/stable-[HOST_TUPLE]/share/doc/rust/html/index.html

"#]])
        .is_ok();

    cx.config
        .expect(["rustup", "doc", "--path", "--toolchain", "nightly"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/nightly-[HOST_TUPLE]/share/doc/rust/html/index.html

"#]])
        .is_ok();
}

#[tokio::test]
async fn docs_topical_with_path() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    for (args, path) in topical_doc_data::test_cases() {
        let mut cmd = vec!["rustup", "doc", "--path"];
        cmd.extend(args);
        cx.config
            .expect(cmd)
            .await
            .extend_redactions([("[PATH]", path)])
            .is_ok()
            .with_stdout(snapbox::str![[r#"
[..]/toolchains/stable-[HOST_TUPLE]/[PATH]

"#]])
            .with_stderr(snapbox::str![""]);
    }
}

#[tokio::test]
async fn docs_missing() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "set", "profile", "minimal"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "doc"])
        .await
        .with_stderr(snapbox::str![[r#"
info: `rust-docs` not installed in toolchain `nightly-[HOST_TUPLE]`
help: run `rustup component add --toolchain nightly-[HOST_TUPLE] rust-docs` to install it
error: unable to view documentation which is not installed

"#]])
        .is_err();
}

#[tokio::test]
async fn docs_custom() {
    let cx = CliTestContext::new(Scenario::None).await;
    let path = cx.config.customdir.join("custom-1");
    let path = path.to_string_lossy();
    cx.config
        .expect(["rustup", "toolchain", "link", "custom", &path])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "default", "custom"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "doc", "--path"])
        .await
        .with_stdout(snapbox::str![[r#"
[..]/toolchains/custom/share/doc/rust/html/index.html

"#]])
        .is_ok();
}

#[cfg(unix)]
#[tokio::test]
async fn non_utf8_arg() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(
            [
                OsStr::new("rustc"),
                OsStr::new("--echo-args"),
                OsStr::new("echoed non-utf8 arg:"),
                OsStr::from_bytes(b"\xc3\x28"),
            ],
            [("RUST_BACKTRACE", "1")],
        )
        .await
        .with_stderr(snapbox::str![[r#"
echoed non-utf8 arg:
...
"#]]);
}

#[cfg(windows)]
#[tokio::test]
async fn non_utf8_arg() {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};

    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(
            [
                OsString::from("rustc"),
                OsString::from("--echo-args"),
                OsString::from("echoed non-utf8 arg:"),
                OsString::from_wide(&[0xd801, 0xd801]),
            ],
            [("RUST_BACKTRACE", "1")],
        )
        .await
        .with_stderr(snapbox::str![[r#"
echoed non-utf8 arg:
...
"#]]);
}

#[cfg(unix)]
#[tokio::test]
async fn non_utf8_toolchain() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(
            [OsStr::new("rustc"), OsStr::from_bytes(b"+\xc3\x28")],
            [("RUST_BACKTRACE", "1")],
        )
        .await
        .with_stderr(snapbox::str![[r#"
...
error: invalid toolchain name '�('
...
"#]]);
}

#[cfg(windows)]
#[tokio::test]
async fn non_utf8_toolchain() {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};

    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect_with_env(
            [
                OsString::from("rustc"),
                OsString::from_wide(&[u16::from(b'+'), 0xd801, 0xd801]),
            ],
            [("RUST_BACKTRACE", "1")],
        )
        .await
        .with_stderr(snapbox::str![[r#"
...
error: invalid toolchain name '��'
...
"#]]);
}

#[tokio::test]
async fn check_host_goes_away() {
    let mut cx = CliTestContext::new(Scenario::None).await;

    {
        let cx = cx.with_dist_dir(Scenario::HostGoesMissingBefore);
        cx.config
            .expect(["rustup", "default", "nightly"])
            .await
            .is_ok();
    }

    let cx = cx.with_dist_dir(Scenario::HostGoesMissingAfter);
    cx.config
        .expect(&["rustup", "update", "nightly"])
        .await
        .with_stderr(snapbox::str![[r#"
...
info: skipping nightly with unsupported host: host tuple '[HOST_TUPLE]' not found in channel manifest
help: this could mean that it has been demoted and no longer has a host toolchain
help: see <https://doc.rust-lang.org/nightly/rustc/platform-support.html> for available targets
...
"#]])
        .is_ok();
}

#[cfg(unix)]
#[tokio::test]
async fn check_unix_settings_fallback() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    // No default toolchain specified yet
    cx.config
        .expect(["rustup", "default"])
        .await
        .with_stdout(snapbox::str![[""]])
        .with_stderr(snapbox::str![[r#"
error: no default toolchain is configured

"#]])
        .is_err();

    // Default toolchain specified in fallback settings file
    let mock_settings_file = cx.config.current_dir().join("mock_fallback_settings.toml");
    raw::write_file(
        &mock_settings_file,
        &format!("default_toolchain = 'nightly-{}'", this_host_tuple()),
    )
    .unwrap();

    cx.config
        .expect_with_env(
            ["rustup", "default"],
            [(
                "RUSTUP_OVERRIDE_UNIX_FALLBACK_SETTINGS",
                &*mock_settings_file.display().to_string(),
            )],
        )
        .await
        .with_stdout(snapbox::str![[r#"
nightly-[HOST_TUPLE] (default)

"#]])
        .is_ok();
}

#[tokio::test]
async fn deny_incompatible_toolchain_install() {
    let cx = CliTestContext::new(Scenario::MultiHost).await;
    let arch = MULTI_ARCH1;
    cx.config
        .expect(["rustup", "toolchain", "install", &format!("nightly-{arch}")])
        .await
        .extend_redactions([("[ARCH]", arch)])
        .with_stderr(snapbox::str![[r#"
error: toolchain 'nightly-[ARCH]' may not be able to run on this system
note: to build software for that platform, try `rustup target add [ARCH]` instead
note: add the `--force-non-host` flag to install the toolchain anyway

"#]])
        .is_err();
}

#[tokio::test]
async fn deny_incompatible_toolchain_default() {
    let cx = CliTestContext::new(Scenario::MultiHost).await;
    let arch = MULTI_ARCH1;
    cx.config
        .expect(["rustup", "default", &format!("nightly-{arch}")])
        .await
        .extend_redactions([("[ARCH]", arch)])
        .with_stderr(snapbox::str![[r#"
error: toolchain 'nightly-[ARCH]' may not be able to run on this system
note: to build software for that platform, try `rustup target add [ARCH]` instead
note: add the `--force-non-host` flag to install the toolchain anyway

"#]])
        .is_err();
}

#[tokio::test]
async fn dont_warn_on_partial_build() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let arch = this_host_tuple().split_once('-').unwrap().0.to_owned();
    cx.config
        .expect(["rustup", "toolchain", "install", &format!("nightly-{arch}")])
        .await
        .with_stderr(snapbox::str![[r#"
...
info: syncing channel updates for nightly-[HOST_TUPLE]
...
"#]])
        .is_ok()
        .without_stderr(&format!(
            "toolchain 'nightly-{arch}' may not be able to run on this system."
        ));
}

/// Checks that `rust-toolchain.toml` files are considered
#[tokio::test]
async fn rust_toolchain_toml() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: rustup could not choose a version of rustc to run, because one wasn't specified explicitly, and no default is configured.
...
"#]])
        .is_err();

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain.toml");
    raw::write_file(&toolchain_file, "[toolchain]\nchannel = \"nightly\"").unwrap();
    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

#[tokio::test]
async fn rust_toolchain_toml_default_uses_configured_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();

    let toolchain_file = cx.config.current_dir().join("rust-toolchain.toml");
    raw::write_file(&toolchain_file, "[toolchain]\nchannel = \"default\"").unwrap();
    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.1.0 (hash-stable-1.1.0)

"#]])
        .is_ok();
}

#[tokio::test]
async fn rust_toolchain_toml_with_full_component_names() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let toolchain_file = cx.config.current_dir().join("rust-toolchain.toml");
    raw::write_file(
        &toolchain_file,
        for_host!(
            r#"[toolchain]
channel = "stable"
components = ["rls-{}", "rust-std-{CROSS_ARCH1}"]"#,
        ),
    )
    .unwrap();

    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .with_stderr(snapbox::str![[r#"
...
info: the active toolchain `stable-[HOST_TUPLE]` has been installed
...
"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "component", "list", "--installed"])
        .await
        .with_stdout(snapbox::str![[r#"
...
rls-[HOST_TUPLE]
...
rust-std-[CROSS_ARCH_I]
...
"#]])
        .is_ok();

    // Perform the installation again to make sure that `ChannelToolchain::components_exist()`
    // returns correctly for `rust-toolchain.toml` components with full names.
    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .with_stderr(snapbox::str![[r#"
info: using existing install for stable-[HOST_TUPLE]
info: the active toolchain `stable-[HOST_TUPLE]` has been installed
...
"#]])
        .is_ok();
}

/// Ensures that `rust-toolchain.toml` files (with `.toml` extension) only allow TOML contents
#[tokio::test]
async fn only_toml_in_rust_toolchain_toml() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let toolchain_file = cx.config.current_dir().join("rust-toolchain.toml");
    raw::write_file(&toolchain_file, "nightly").unwrap();

    cx.config
        .expect(["rustc", "--version"])
        .await
        .with_stderr(snapbox::str![[r#"
...
error: could not parse override file: '[..]/rust-toolchain.toml'[..]
...
"#]])
        .is_err();
}

/// Checks that a warning occurs if both `rust-toolchain` and `rust-toolchain.toml` files exist
#[tokio::test]
async fn warn_on_duplicate_rust_toolchain_file() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    let cwd = cx.config.current_dir();
    let toolchain_file_1 = cwd.join("rust-toolchain");
    raw::write_file(&toolchain_file_1, "stable").unwrap();
    let toolchain_file_2 = cwd.join("rust-toolchain.toml");
    raw::write_file(&toolchain_file_2, "[toolchain]").unwrap();

    cx.config
        .expect(&["rustup", "toolchain", "install"])
        .await
        .extend_redactions([("[CWD]", &cwd.canonicalize().unwrap())])
        .with_stderr(snapbox::str![[r#"
...
warn: both [CWD]/rust-toolchain and [CWD]/rust-toolchain.toml exist; using contents of [CWD]/rust-toolchain
...
"#]])
        .is_ok();
}

#[tokio::test]
async fn custom_toolchain_with_components_toolchains_profile_does_not_err() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let cwd = cx.config.current_dir();
    let toolchain_file = cwd.join("rust-toolchain.toml");

    // install a toolchain so we can make a custom toolchain that links to it
    cx.config
        .expect(&[
            "rustup",
            "toolchain",
            "install",
            "nightly",
            "--profile=minimal",
            "--component=cargo",
        ])
        .await
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for nightly-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.3.0 (hash-nightly-2)
info: downloading 2 components
info: default toolchain set to nightly

"#]])
        .is_ok();
    cx.config
        .expect(["rustup", "+nightly", "component", "list", "--installed"])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#"
cargo-[HOST_TUPLE]
rustc-[HOST_TUPLE]

"#]]);

    // link the toolchain
    let toolchains = cx.config.rustupdir.join("toolchains");
    raw::symlink_dir(
        &toolchains.join(format!("nightly-{}", this_host_tuple())),
        &toolchains.join("my-custom"),
    )
    .expect("failed to symlink");

    raw::write_file(
        &toolchain_file,
        r#"
[toolchain]
channel = "my-custom"
components = ["rustc-dev"]
targets = ["x86_64-unknown-linux-gnu"]
profile = "minimal"
"#,
    )
    .unwrap();

    cx.config
        .expect(&["rustup", "show", "active-toolchain"])
        .await
        .extend_redactions([("[CWD]", &cwd)])
        .with_stdout(snapbox::str![[r#"
my-custom (overridden by '[CWD]/rust-toolchain.toml')

"#]])
        .is_ok();

    cx.config
        .expect(&["rustc", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();

    cx.config
        .expect(&["cargo", "--version"])
        .await
        .with_stdout(snapbox::str![[r#"
1.3.0 (hash-nightly-2)

"#]])
        .is_ok();
}

// Issue #4251
#[tokio::test]
async fn show_custom_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(&["rustup", "default", "stable"])
        .await
        .is_ok();
    let stable_path = cx
        .config
        .rustupdir
        .join("toolchains")
        .join(format!("stable-{}", this_host_tuple()));
    cx.config
        .expect([
            "rustup",
            "toolchain",
            "link",
            "stuff",
            &stable_path.to_string_lossy(),
        ])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "+stuff", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
stable-[HOST_TUPLE] (default)
stuff (active)

active toolchain
----------------
name: stuff
active because: overridden by +toolchain on the command line
installed targets:
  [HOST_TUPLE]

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn show_custom_toolchain_without_components_file() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();
    let stable_path = cx
        .config
        .rustupdir
        .join("toolchains")
        .join(format!("stable-{}", this_host_tuple()));
    cx.config
        .expect([
            "rustup",
            "toolchain",
            "link",
            "stuff",
            &stable_path.to_string_lossy(),
        ])
        .await
        .is_ok();

    let components_file = stable_path.join("lib").join("rustlib").join("components");
    fs::remove_file(&components_file).unwrap();
    cx.config
        .expect(["rustup", "+stuff", "show"])
        .await
        .extend_redactions([("[RUSTUP_DIR]", cx.config.rustupdir.to_string())])
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
stable-[HOST_TUPLE] (default)
stuff (active)

active toolchain
----------------
name: stuff
active because: overridden by +toolchain on the command line
installed targets:

"#]])
        .with_stderr(snapbox::str![[""]])
        .is_ok();
}

#[tokio::test]
async fn missing_manifest_shows_reinstall_help() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let manifest_path = nightly_manifest_path(&cx);

    fs::remove_file(&manifest_path).unwrap();

    cx.config
        .expect(["rustup", "component", "list", "--toolchain", "nightly"])
        .await
        .with_stderr(snapbox::str![[r#"
error: missing manifest in toolchain 'nightly-[HOST_TUPLE]'
help: this may happen if the toolchain installation was interrupted
help: try reinstalling or updating the toolchain

"#]])
        .is_err();
}

#[tokio::test]
async fn reinstall_restores_missing_manifest() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let manifest_path = nightly_manifest_path(&cx);

    fs::remove_file(&manifest_path).unwrap();

    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    assert!(manifest_path.exists());
}

#[tokio::test]
async fn update_all_restores_missing_manifest() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();

    let manifest_path = nightly_manifest_path(&cx);
    fs::remove_file(&manifest_path).unwrap();

    cx.config.expect(["rustup", "update"]).await.is_ok();

    assert!(manifest_path.exists());
}

fn nightly_manifest_path(cx: &CliTestContext) -> PathBuf {
    cx.config
        .rustupdir
        .join("toolchains")
        .join(format!("nightly-{}", this_host_tuple()))
        .join("lib")
        .join("rustlib")
        .join("multirust-channel-manifest.toml")
}

// https://github.com/rust-lang/rustup/issues/3651#issuecomment-5058814392
#[tokio::test]
async fn default_stores_unqualified_toolchains() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let mut toml_redactions = snapbox::Redactions::new();
    toml_redactions
        .insert("[HOST_TUPLE]", this_host_tuple())
        .unwrap();
    toml_redactions
        .insert("[CROSS_ARCH_I]", CROSS_ARCH1)
        .unwrap();
    let toml_assert = snapbox::Assert::new()
        .action_env(snapbox::assert::DEFAULT_ACTION_ENV)
        .redact_with(toml_redactions);

    let redactions = [("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())];

    cx.config
        .expect(["rustup", "default", "beta"])
        .await
        .is_ok();

    let settings_file = &cx.config.rustupdir.join("settings.toml");
    toml_assert.eq(
        fs::read_to_string(settings_file).unwrap(),
        snapbox::str![[r#"
...
default_host_tuple = "[HOST_TUPLE]"
default_toolchain = "beta"
...
"#]],
    );

    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions(redactions)
        .is_ok()
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
beta-[HOST_TUPLE] (active, default)

active toolchain
----------------
name: beta-[HOST_TUPLE]
active because: it's the default toolchain
installed targets:
  [HOST_TUPLE]

"#]]);

    cx.config
        .expect(["rustup", "set", "default-host", CROSS_ARCH1])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#""#]]);

    toml_assert.eq(
        fs::read_to_string(settings_file).unwrap(),
        snapbox::str![[r#"
...
default_host_tuple = "[CROSS_ARCH_I]"
default_toolchain = "beta"
...
"#]],
    );

    cx.config
        .expect_with_env(["rustup", "show"], [("RUSTUP_AUTO_INSTALL", "0")])
        .await
        .extend_redactions(redactions)
        .is_ok()
        .with_stdout(snapbox::str![[r#"
Default host: [CROSS_ARCH_I]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
beta-[HOST_TUPLE]

active toolchain
----------------
name: beta-[CROSS_ARCH_I]
active because: it's the default toolchain

"#]]);
}

// When running `rustup default` with a fully qualified toolchain name, the resolution of the
// default toolchain will not be influenced by the change in the default host tuple.
// See: https://github.com/rust-lang/rustup/pull/4947#issuecomment-5255553287
#[tokio::test]
async fn default_stores_qualified_toolchains_on_demand() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let mut toml_redactions = snapbox::Redactions::new();
    toml_redactions
        .insert("[HOST_TUPLE]", this_host_tuple())
        .unwrap();
    toml_redactions
        .insert("[CROSS_ARCH_I]", CROSS_ARCH1)
        .unwrap();
    let toml_assert = snapbox::Assert::new()
        .action_env(snapbox::assert::DEFAULT_ACTION_ENV)
        .redact_with(toml_redactions);

    let redactions = [("[RUSTUP_DIR]", &cx.config.rustupdir.to_string())];

    cx.config
        .expect(["rustup", "default", for_host!("beta-{}")])
        .await
        .is_ok();

    let settings_file = &cx.config.rustupdir.join("settings.toml");
    toml_assert.eq(
        fs::read_to_string(settings_file).unwrap(),
        snapbox::str![[r#"
...
default_host_tuple = "[HOST_TUPLE]"
default_toolchain = "beta-[HOST_TUPLE]"
...
"#]],
    );

    cx.config
        .expect(["rustup", "show"])
        .await
        .extend_redactions(redactions)
        .is_ok()
        .with_stdout(snapbox::str![[r#"
Default host: [HOST_TUPLE]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
beta-[HOST_TUPLE] (active, default)

active toolchain
----------------
name: beta-[HOST_TUPLE]
active because: it's the default toolchain
installed targets:
  [HOST_TUPLE]

"#]]);

    cx.config
        .expect(["rustup", "set", "default-host", CROSS_ARCH1])
        .await
        .is_ok()
        .with_stdout(snapbox::str![[r#""#]]);

    toml_assert.eq(
        fs::read_to_string(settings_file).unwrap(),
        snapbox::str![[r#"
...
default_host_tuple = "[CROSS_ARCH_I]"
default_toolchain = "beta-[HOST_TUPLE]"
...
"#]],
    );

    cx.config
        .expect_with_env(["rustup", "show"], [("RUSTUP_AUTO_INSTALL", "0")])
        .await
        .extend_redactions(redactions)
        .is_ok()
        .with_stdout(snapbox::str![[r#"
Default host: [CROSS_ARCH_I]
rustup home:  [RUSTUP_DIR]

installed toolchains
--------------------
beta-[HOST_TUPLE] (active, default)

active toolchain
----------------
name: beta-[HOST_TUPLE]
active because: it's the default toolchain
installed targets:
  [HOST_TUPLE]

"#]]);
}

#[tokio::test]
async fn pin_default() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let mut toml_redactions = snapbox::Redactions::new();
    toml_redactions
        .insert("[HOST_TUPLE]", this_host_tuple())
        .unwrap();
    let toml_assert = snapbox::Assert::new()
        .action_env(snapbox::assert::DEFAULT_ACTION_ENV)
        .redact_with(toml_redactions);

    cx.config
        .expect(["rustup", "default", "beta"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "toolchain", "pin"])
        .await
        .is_ok();

    let toolchain_file = &cx.config.current_dir().join("rust-toolchain.toml");
    toml_assert.eq(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "beta"
components = ["cargo", "rust-docs", "rust-std", "rustc"]
targets = []

"#]],
    );

    fs::remove_file(toolchain_file).unwrap();
    cx.config
        .expect(["rustup", "toolchain", "pin", "--qualified"])
        .await
        .is_ok();
    toml_assert.eq(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "beta-[HOST_TUPLE]"
components = ["cargo", "rust-docs", "rust-std", "rustc"]
targets = []

"#]],
    );
}

#[tokio::test]
async fn pin_default_with_extra_target() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let mut toml_redactions = snapbox::Redactions::new();
    toml_redactions
        .insert("[CROSS_ARCH_I]", CROSS_ARCH1)
        .unwrap();
    let toml_assert = snapbox::Assert::new()
        .action_env(snapbox::assert::DEFAULT_ACTION_ENV)
        .redact_with(toml_redactions);

    cx.config
        .expect(["rustup", "default", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH1])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "toolchain", "pin"])
        .await
        .is_ok();

    let toolchain_file = &cx.config.current_dir().join("rust-toolchain.toml");
    toml_assert.eq(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "beta"
components = ["cargo", "rust-docs", "rust-std", "rustc"]
targets = ["[CROSS_ARCH_I]"]

"#]],
    );

    cx.config
        .expect(["rustup", "toolchain", "uninstall", "beta"])
        .await
        .is_ok();
    cx.config
        .expect(["rustup", "toolchain", "install"])
        .await
        .is_ok()
        .with_stderr(snapbox::str![[r#"
info: syncing channel updates for beta-[HOST_TUPLE]
info: latest update on 2015-01-02 for version 1.2.0 (hash-beta-1.2.0)
info: downloading 5 components
info: the active toolchain `beta-[HOST_TUPLE]` has been installed
info: it's active because: overridden by '[..]/rust-toolchain.toml'

"#]]);
}

#[tokio::test]
async fn pin_dir_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let mut toml_redactions = snapbox::Redactions::new();
    toml_redactions
        .insert("[HOST_TUPLE]", this_host_tuple())
        .unwrap();
    let toml_assert = snapbox::Assert::new()
        .action_env(snapbox::assert::DEFAULT_ACTION_ENV)
        .redact_with(toml_redactions);

    cx.config
        .expect(["rustup", "install", "beta"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "override", "set", "beta"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "toolchain", "pin"])
        .await
        .is_ok();

    let toolchain_file = &cx.config.current_dir().join("rust-toolchain.toml");
    toml_assert.eq(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "beta"

"#]],
    );

    fs::remove_file(toolchain_file).unwrap();
    cx.config
        .expect(["rustup", "toolchain", "pin", "--qualified"])
        .await
        .is_ok();
    toml_assert.eq(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "beta-[HOST_TUPLE]"

"#]],
    );
}

#[tokio::test]
async fn pin_env_plus_override() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    let mut toml_redactions = snapbox::Redactions::new();
    toml_redactions
        .insert("[HOST_TUPLE]", this_host_tuple())
        .unwrap();
    let toml_assert = snapbox::Assert::new()
        .action_env(snapbox::assert::DEFAULT_ACTION_ENV)
        .redact_with(toml_redactions);

    cx.config
        .expect(["rustup", "install", "beta"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "+beta", "toolchain", "pin"])
        .await
        .is_ok();

    let toolchain_file = &cx.config.current_dir().join("rust-toolchain.toml");
    toml_assert.eq(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "beta"

"#]],
    );

    fs::remove_file(toolchain_file).unwrap();
    cx.config
        .expect_with_env(
            ["rustup", "toolchain", "pin"],
            [("RUSTUP_TOOLCHAIN", "beta")],
        )
        .await
        .is_ok();
    toml_assert.eq(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "beta"

"#]],
    );

    fs::remove_file(toolchain_file).unwrap();
    cx.config
        .expect(["rustup", "+beta", "toolchain", "pin", "--qualified"])
        .await
        .is_ok();
    toml_assert.eq(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "beta-[HOST_TUPLE]"

"#]],
    );

    fs::remove_file(toolchain_file).unwrap();
    cx.config
        .expect_with_env(
            ["rustup", "toolchain", "pin", "--qualified"],
            [("RUSTUP_TOOLCHAIN", "beta")],
        )
        .await
        .is_ok();
    toml_assert.eq(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "beta-[HOST_TUPLE]"

"#]],
    );
}

#[tokio::test]
async fn pin_invalid_active_toolchain() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "default", "none"])
        .await
        .is_ok();

    cx.config
        .expect(["rustup", "toolchain", "pin"])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: no default toolchain to pin

"#]]);

    cx.config
        .expect_with_env(
            ["rustup", "toolchain", "pin"],
            [("RUSTUP_TOOLCHAIN", "none")],
        )
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: invalid toolchain name 'none'

"#]]);
}

#[tokio::test]
async fn pin_existing_legacy_toolchain_file() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "stable"])
        .await
        .is_ok();

    let cwd = cx.config.current_dir();
    fs::write(cwd.join("rust-toolchain"), "stable\n").unwrap();

    cx.config
        .expect(["rustup", "+nightly", "toolchain", "pin"])
        .await
        .is_ok()
        .with_stderr(snapbox::str![[r#"
warn: existing 'rust-toolchain' takes precedence; newly created 'rust-toolchain.toml' will be ignored

"#]]);

    snapbox::assert_data_eq!(
        fs::read_to_string(cwd.join("rust-toolchain.toml")).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "nightly"

"#]],
    );

    cx.config
        .expect(["rustup", "show", "active-toolchain"])
        .await
        .with_stdout(snapbox::str![[r#"
stable-[HOST_TUPLE] (overridden by '[..]/rust-toolchain')

"#]])
        .is_ok();
}

#[tokio::test]
async fn pin_existing_toolchain_toml() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;

    cx.config
        .expect(["rustup", "install", "stable"])
        .await
        .is_ok();

    let toolchain_file = &cx.config.current_dir().join("rust-toolchain.toml");
    fs::write(toolchain_file, r#"toolchain.channel = "beta""#).unwrap();

    cx.config
        .expect(["rustup", "toolchain", "pin"])
        .await
        .is_err()
        .with_stderr(snapbox::str![[r#"
error: found existing override file at 'rust-toolchain.toml', refusing to overwrite

"#]]);

    fs::remove_file(toolchain_file).unwrap();
    cx.config
        .expect(["rustup", "toolchain", "pin"])
        .await
        .is_ok()
        .with_stderr(snapbox::str![[r#""#]]);

    snapbox::assert_data_eq!(
        fs::read_to_string(toolchain_file).unwrap(),
        snapbox::str![[r#"
...
[toolchain]
channel = "stable"
components = ["cargo", "rust-docs", "rust-std", "rustc"]
targets = []

"#]],
    );
}
