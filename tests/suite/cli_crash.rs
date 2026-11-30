use rustup::{
    dist::{
        download::CHECKPOINT_DOWNLOAD_BEFORE_RENAME,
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

/// TODO: Two processes that download the same file write to the same `.partial` file. The one
/// that finishes first renames it away, and the other one then fails to find it.
///
/// See: <https://github.com/rust-lang/rustup/issues/4607>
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
    cx.config
        .expect(["rustup", "target", "add", CROSS_ARCH1])
        .await
        .is_ok();

    first
        .resume()
        .with_stderr(snapbox::str![[r#"
...
error: component download failed for [..]: could not rename 'downloaded' file from '[..].partial' to '[..]':[..]
...
"#]])
        .is_err();
}
