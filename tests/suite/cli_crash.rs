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
