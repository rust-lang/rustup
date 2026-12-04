//! Tests for rustup's proxy executables.

use std::{env::consts::EXE_SUFFIX, fs};

use rustup::{
    DUP_TOOLS, TOOLS,
    env_var::RUST_RECURSION_COUNT_MAX,
    test::{CliTestContext, Scenario, SelfUpdateTestContext, mock_bin, output_release_file},
    utils::{self, raw},
};

#[tokio::test]
async fn proxies_use_default_toolchain_and_forward_args() {
    let cx = setup_with_default_custom_1().await;
    assert_proxy_invocation("custom-1", None, &cx).await;
}

#[tokio::test]
async fn proxies_use_override_toolchain_and_forward_args() {
    let cx = setup_with_default_custom_1().await;

    let another = "custom-2";
    install_custom_toolchain(another, &cx).await;
    assert_proxy_invocation(another, Some(&format!("+{another}")), &cx).await;
}

async fn assert_proxy_invocation(toolchain: &str, override_arg: Option<&str>, cx: &CliTestContext) {
    for &tool in TOOLS.iter().chain(DUP_TOOLS) {
        let exe_path = format!("bin/{tool}{EXE_SUFFIX}");
        let proxy = cx.config.cargodir.join(&exe_path);
        let mut args = vec![proxy.to_str().unwrap()];
        args.extend(override_arg);
        // Cargo passes the subcommand name to cargo-* executables.
        args.extend(tool.strip_prefix("cargo-"));

        let mut exe_args = args.clone();
        exe_args.push("--echo-current-exe");
        let output = cx.config.expect(exe_args).await;
        output.is_ok().with_stdout("");
        let curr_exe = output.output.stderr.trim();

        let target_exe = &cx.config.customdir.join(toolchain).join(&exe_path);
        assert!(
            same_file::is_same_file(curr_exe, target_exe).unwrap(),
            "{} should forward to {}",
            proxy.display(),
            target_exe.display(),
        );

        let extra_args = r#"first

two words
"quoted"
back\slash
+not-a-toolchain
--
--flag
"#;

        args.push("--echo-args");
        args.extend(extra_args.lines());
        let mut assert = cx.config.expect(args).await;
        assert
            .extend_redactions([("[EXTRA_ARGS]", extra_args)])
            .is_ok()
            .with_stderr(snapbox::str!["[EXTRA_ARGS]"]);
    }
}

#[tokio::test]
async fn proxies_report_missing_tools() {
    let cx = setup_with_default_custom_1().await;
    let toolchain_bin = cx.config.customdir.join("custom-1/bin");
    let bin_dir = cx.config.cargodir.join("bin");

    // Skip most recursions to save us some time.
    let recursion_count = (RUST_RECURSION_COUNT_MAX - 1).to_string();
    for tool in TOOLS.iter().chain(DUP_TOOLS) {
        fs::remove_file(toolchain_bin.join(format!("{tool}{EXE_SUFFIX}"))).unwrap();
        let proxy = bin_dir.join(format!("{tool}{EXE_SUFFIX}"));
        cx.config
            .expect_with_env(
                [proxy.to_str().unwrap(), "--version"],
                [
                    // Prevent fallbacks to tools installed on the test host.
                    ("PATH", bin_dir.to_str().unwrap()),
                    ("RUST_RECURSION_COUNT", &recursion_count),
                ],
            )
            .await
            .extend_redactions([("[TOOL]", *tool)])
            .is_err()
            .with_stdout("")
            .with_stderr(snapbox::str![[r#"
...
error: '[TOOL][EXE]' is not installed for the custom toolchain 'custom-1'
...
"#]]);
    }
}

/// A proxy whose tool is missing must not re-run itself through `PATH` (#4355).
///
/// Each proxy run logs "read metadata version" once, so the snapshot shows a
/// single run.
#[tokio::test]
async fn proxies_report_missing_tools_without_recursing() {
    let cx = setup_with_default_custom_1().await;
    let toolchain_bin = cx.config.customdir.join("custom-1/bin");
    let bin_dir = cx.config.cargodir.join("bin");

    let tool = "rustfmt";
    fs::remove_file(toolchain_bin.join(format!("{tool}{EXE_SUFFIX}"))).unwrap();
    let proxy = bin_dir.join(format!("{tool}{EXE_SUFFIX}"));
    let recursion_count = (RUST_RECURSION_COUNT_MAX - 2).to_string();
    cx.config
        .expect_with_env(
            [proxy.to_str().unwrap(), "--version"],
            [
                // Prevent fallbacks to tools installed on the test host.
                ("PATH", bin_dir.to_str().unwrap()),
                ("RUST_RECURSION_COUNT", &recursion_count),
                ("RUSTUP_LOG", "info,rustup::config=debug"),
            ],
        )
        .await
        .is_err()
        .with_stdout("")
        .with_stderr(snapbox::str![[r#"
[..] DEBUG rustup::config: read metadata version: 12
[..] ERROR rustup::cli::common: 'rustfmt[EXE]' is not installed for the custom toolchain 'custom-1'
...
"#]]);
}

/// Initializes `rustup` with the default toolchain set to a custom toolchain named `custom-1`.
async fn setup_with_default_custom_1() -> CliTestContext {
    let cx = CliTestContext::new(Scenario::None).await;
    cx.config
        .expect([
            "rustup-init",
            "-y",
            "--no-modify-path",
            "--default-toolchain=none",
        ])
        .await
        .is_ok();

    let name = "custom-1";
    install_custom_toolchain(name, &cx).await;
    cx.config.expect(["rustup", "default", name]).await.is_ok();
    cx
}

/// Installs a custom toolchain with the given name, containing all tools in `TOOLS` and `DUP_TOOLS`.
async fn install_custom_toolchain(name: &str, cx: &CliTestContext) {
    let path = cx.config.customdir.join(name);
    for tool in TOOLS.iter().chain(DUP_TOOLS) {
        for file in mock_bin(tool, "1.0.0", name) {
            file.build(&path);
        }
    }
    cx.config
        .expect(["rustup", "toolchain", "link", name, path.to_str().unwrap()])
        .await
        .is_ok();
}

#[tokio::test]
async fn update_does_not_overwrite_dup_tools() {
    let cx = SelfUpdateTestContext::new("1.1.1").await;
    cx.config
        .expect(["rustup-init", "-y", "--no-modify-path"])
        .await
        .is_ok();
    output_release_file(cx.path(), "1", env!("CARGO_PKG_VERSION"));

    for tool in DUP_TOOLS {
        // Replace the installed proxy with a file that is not managed by rustup.
        let tool_path = cx.config.cargodir.join(format!("bin/{tool}{EXE_SUFFIX}"));
        assert!(tool_path.exists());
        fs::remove_file(&tool_path).unwrap();
        raw::write_file(&tool_path, "").unwrap();
        assert_eq!(utils::file_size(&tool_path).unwrap(), 0);

        // Updating must preserve the user's tool and explain how to replace it.
        cx.config
            .expect(["rustup", "self", "update"])
            .await
            .extend_redactions([("[TOOL]", *tool)])
            .with_stderr(snapbox::str![[r#"
info: checking for self-update (current version: [CURRENT_VERSION])
warn: tool `[TOOL]` is already installed, remove it from `[..]`, then run `rustup update` to have rustup manage this tool.

"#]])
            .is_ok();
        assert!(tool_path.exists());
        assert_eq!(utils::file_size(&tool_path).unwrap(), 0);

        // Once the user removes the tool, updating installs its proxy. Use the
        // installed rustup to also exercise updating while that file is open.
        fs::remove_file(&tool_path).unwrap();
        let installed_rustup = cx.config.cargodir.join(format!("bin/rustup{EXE_SUFFIX}"));
        cx.config
            .expect([installed_rustup.to_str().unwrap(), "self", "update"])
            .await
            .is_ok();
        assert!(same_file::is_same_file(&tool_path, &installed_rustup).unwrap());
    }
}
