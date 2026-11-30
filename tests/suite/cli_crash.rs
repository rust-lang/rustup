use rustup::{
    dist::{
        download::{CHECKPOINT_DOWNLOAD_BEFORE_RENAME, CHECKPOINT_DOWNLOAD_LOCK_WAIT},
        manifestation::CHECKPOINT_UPDATE_BEFORE_METADATA,
    },
    test::{CROSS_ARCH1, CliTestContext, Scenario},
};

#[tokio::test]
async fn interrupted_install_can_be_retried() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.kill_at(
        CHECKPOINT_UPDATE_BEFORE_METADATA,
        ["rustup", "toolchain", "install", "nightly"],
    )
    .is_err();

    cx.config
        .expect(["rustup", "toolchain", "install", "nightly"])
        .await
        .is_ok();
    cx.config
        .expect(["rustc", "+nightly", "--version"])
        .await
        .is_ok();
}

/// TODO: A process that finds another one downloading the same file waits for it instead of
/// sharing its `.partial` file. The install itself is not locked yet though, so it then conflicts
/// with the component that the other one has just installed.
///
/// See: <https://github.com/rust-lang/rustup/issues/3716>
#[tokio::test]
async fn concurrent_downloads_of_same_file() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();

    let first = cx.spawn_at(
        CHECKPOINT_DOWNLOAD_BEFORE_RENAME,
        ["rustup", "target", "add", CROSS_ARCH1],
    );
    let second = cx.spawn_at(
        CHECKPOINT_DOWNLOAD_LOCK_WAIT,
        ["rustup", "target", "add", CROSS_ARCH1],
    );

    first.resume().is_ok();
    second
        .resume()
        .with_stderr(snapbox::str![[r#"
...
info: waiting for another rustup process to finish a download
info: rolling back changes
error: failed to install component: [..], detected conflict: [..]

"#]])
        .is_err();
}

/// TODO: `rustup update` ends by emptying `downloads/` and `tmp/`, including the files that
/// another process is still working on.
///
/// See: <https://github.com/rust-lang/rustup/issues/5287>
#[tokio::test]
async fn update_during_concurrent_download() {
    let cx = CliTestContext::new(Scenario::SimpleV2).await;
    cx.config
        .expect(["rustup", "default", "nightly"])
        .await
        .is_ok();

    let parked = cx.spawn_at(
        CHECKPOINT_DOWNLOAD_BEFORE_RENAME,
        ["rustup", "target", "add", CROSS_ARCH1],
    );
    cx.config
        .expect(["rustup", "update", "--no-self-update"])
        .await
        .with_stderr(snapbox::str![[r#"
...
info: cleaning up downloads & tmp directories

"#]])
        .is_ok();

    parked
        .resume()
        .with_stderr(snapbox::str![[r#"
...
error: component download failed for [..]: could not rename 'downloaded' file from '[..].partial' to '[..]':[..]
...
"#]])
        .is_err();
}
