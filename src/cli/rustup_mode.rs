use std::{
    borrow::Cow,
    env::consts::EXE_SUFFIX,
    fmt,
    io::{self, Write},
    path::{self, Path, PathBuf},
    process::ExitStatus,
    str::FromStr,
    sync::Arc,
    time::Duration,
};

use anstream::ColorChoice;
use anstyle::Style;
use anyhow::{Context as _, Error, anyhow};
use clap::{
    Args, CommandFactory, Parser, Subcommand, ValueEnum,
    builder::{PossibleValue, ValueHint},
};
use clap_cargo::style::{CONTEXT, ERROR, GOOD, HEADER, TRANSIENT, WARN};
use clap_complete::Shell;
use futures_util::stream::StreamExt;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use jiff::{Timestamp, ToSpan, civil::Date, tz::TimeZone};
use serde::Serialize;
use tokio::sync::Semaphore;
use tracing::{info, warn};
use tracing_subscriber::{EnvFilter, Registry, reload::Handle};

use crate::{
    cli::{
        common::{
            self, PackageUpdate, list_tracking_channels, report_error, update_console_filter,
        },
        completions, docs,
        errors::CliError,
        help::{
            check_help, completions_help, default_help, default_toolchain_arg_help, doc_help,
            install_help, official_toolchain_arg_help, override_help, override_unset_help,
            resolvable_local_toolchain_arg_help, resolvable_toolchain_arg_help, run_help,
            rustup_help, show_active_toolchain_help, show_help, toolchain_help,
            toolchain_install_help, toolchain_link_help, topic_arg_help, update_help,
        },
        self_update::{self, SelfUpdateMode, check_rustup_update},
    },
    command, component_for_bin,
    config::{ActiveSource, Cfg, OverrideCfg, OverrideFile},
    dist::{
        DistOptions, PartialChannelToolchainName, PartialTargetTuple, Profile, Switch, TargetTuple,
        download::DownloadCfg,
        manifest::{Component, Hashed},
    },
    errors::{DEFAULT_STABLE_HINT, RustupError},
    install::{InstallMethod, UpdateStatus},
    process::{ColorableTerminal, Process},
    settings::MetadataVersion,
    toolchain::{
        ChannelToolchain, CustomToolchainName, Override, PartialToolchainName,
        PartialToolchainNameOrPath, Toolchain, ToolchainName, ToolchainNameOrPath,
    },
    utils::{self, ExitCode},
};

const TOOLCHAIN_OVERRIDE_ERROR: &str = "To override the toolchain using the 'rustup +toolchain' syntax, \
                        make sure to prefix the toolchain override with a '+'";

fn handle_epipe(res: anyhow::Result<ExitCode>) -> anyhow::Result<ExitCode> {
    match res {
        Err(e) => {
            let root = e.root_cause();
            if let Some(io_err) = root.downcast_ref::<io::Error>()
                && io_err.kind() == io::ErrorKind::BrokenPipe
            {
                return Ok(ExitCode::SUCCESS);
            }
            Err(e)
        }
        res => res,
    }
}

/// The Rust toolchain installer
#[derive(Debug, Parser)]
#[command(
    name = "rustup",
    bin_name = "rustup[EXE]",
    version = common::version(),
    before_help = format!("rustup {}", common::version()),
    after_help = rustup_help(),
    styles = clap_cargo::style::CLAP_STYLING,
)]
pub(super) struct Rustup {
    /// Set log level to 'DEBUG' if 'RUSTUP_LOG' is unset
    #[arg(short, long, conflicts_with = "quiet")]
    verbose: bool,

    /// Disable progress output, set log level to 'WARN' if 'RUSTUP_LOG' is unset
    #[arg(short, long, conflicts_with = "verbose")]
    quiet: bool,

    /// Release channel (e.g. +stable) or custom toolchain to set override
    #[arg(
        name = "+toolchain",
        value_parser = plus_toolchain_value_parser,
        value_hint = ValueHint::Other,
    )]
    plus_toolchain: Option<Override<PartialToolchainNameOrPath>>,

    #[command(subcommand)]
    subcmd: Option<RustupSubcmd>,
}

fn plus_toolchain_value_parser(
    s: &str,
) -> clap::error::Result<Override<PartialToolchainNameOrPath>> {
    use clap::{Error, error::ErrorKind};
    if let Some(stripped) = s.strip_prefix('+') {
        Override::<PartialToolchainNameOrPath>::from_str(stripped)
            .map_err(|e| Error::raw(ErrorKind::InvalidValue, e))
    } else {
        Err(Error::raw(
            ErrorKind::InvalidSubcommand,
            format!(
                "\"{s}\" is not a valid subcommand, so it was interpreted as a toolchain name, but it is also invalid. {TOOLCHAIN_OVERRIDE_ERROR}"
            ),
        ))
    }
}

#[derive(Debug, Subcommand)]
#[command(name = "rustup", bin_name = "rustup[EXE]")]
enum RustupSubcmd {
    /// Install or update the given toolchains, or by default the active toolchain
    #[command(after_help = install_help(), aliases = ["add"])]
    Install {
        #[command(flatten)]
        opts: UpdateOpts,
    },

    /// Uninstall the given toolchains
    #[command(aliases = ["remove", "rm", "delete", "del"])]
    Uninstall {
        #[command(flatten)]
        opts: UninstallOpts,
    },

    /// Dump information about the build
    #[command(hide = true)]
    DumpTestament,

    /// Install, uninstall, or list toolchains
    Toolchain {
        #[command(subcommand)]
        subcmd: ToolchainSubcmd,
    },

    /// Set the default toolchain
    #[command(after_help = default_help())]
    Default {
        #[arg(help = default_toolchain_arg_help())]
        toolchain: Option<DefaultToolchain>,

        /// Install toolchains that require an emulator. See https://github.com/rust-lang/rustup/wiki/Non-host-toolchains
        #[arg(long)]
        force_non_host: bool,
    },

    /// Show the active and installed toolchains or profiles
    #[command(after_help = show_help())]
    Show {
        /// Enable verbose output with rustc information for all installed toolchains
        #[arg(short, long)]
        verbose: bool,

        #[command(subcommand)]
        subcmd: Option<ShowSubcmd>,
    },

    /// Update Rust toolchains and rustup
    #[command(
        after_help = update_help(),
        aliases = ["upgrade", "up"],
    )]
    Update {
        /// Toolchain name, such as 'stable', 'nightly', or '1.8.0'. For more information see `rustup help toolchain`
        #[arg(num_args = 1.., value_parser = update_toolchain_value_parser)]
        toolchain: Vec<PartialChannelToolchainName>,

        /// Don't perform self update when running the `rustup update` command
        #[arg(long)]
        no_self_update: bool,

        /// Allow downgrading the toolchain
        #[arg(long)]
        allow_downgrade: bool,

        /// Force an update, even if some components are missing
        #[arg(long)]
        force: bool,

        /// Install toolchains that require an emulator. See https://github.com/rust-lang/rustup/wiki/Non-host-toolchains
        #[arg(long)]
        force_non_host: bool,

        /// Indicate update status via exit code
        #[arg(long)]
        check: bool,
    },

    /// Check for updates to Rust toolchains and rustup
    #[command(after_help = check_help())]
    Check {
        #[command(flatten)]
        opts: CheckOpts,
    },

    /// Modify a toolchain's supported targets
    Target {
        #[command(subcommand)]
        subcmd: TargetSubcmd,
    },

    /// Modify a toolchain's installed components
    Component {
        #[command(subcommand)]
        subcmd: ComponentSubcmd,
    },

    /// Modify toolchain overrides for directories
    Override {
        #[command(subcommand)]
        subcmd: OverrideSubcmd,
    },

    /// Run a command with an environment configured for a given toolchain
    #[command(after_help = run_help(), trailing_var_arg = true)]
    Run {
        #[arg(help = resolvable_local_toolchain_arg_help())]
        toolchain: PartialToolchainNameOrPath,

        #[arg(required = true, num_args = 1..)]
        command: Vec<String>,

        /// Install the requested toolchain if needed
        #[arg(long)]
        install: bool,
    },

    /// Display which binary will be run for a given command
    Which {
        command: String,

        #[arg(long, help = resolvable_toolchain_arg_help())]
        toolchain: Option<PartialToolchainName>,
    },

    /// Open the documentation for the current toolchain
    #[command(
        alias = "docs",
        after_help = doc_help(),
    )]
    Doc {
        /// Only print the path to the documentation
        #[arg(long)]
        path: bool,

        /// Serve the documentation over a local HTTP server instead of
        /// opening it directly as a `file://` URL
        #[arg(long, conflicts_with = "path")]
        serve: bool,

        #[arg(long, help = official_toolchain_arg_help())]
        toolchain: Option<PartialChannelToolchainName>,

        #[arg(help = topic_arg_help())]
        topic: Option<String>,

        #[command(flatten)]
        page: docs::DocPage,
    },

    /// View the man page for a given command
    #[cfg(not(windows))]
    Man {
        command: String,

        #[arg(long, help = official_toolchain_arg_help())]
        toolchain: Option<PartialChannelToolchainName>,
    },

    /// Modify the rustup installation
    Self_ {
        #[command(subcommand)]
        subcmd: SelfSubcmd,
    },

    /// Alter rustup settings
    Set {
        #[command(subcommand)]
        subcmd: SetSubcmd,
    },

    /// Generate tab-completion scripts for your shell
    #[command(after_help = completions_help(), arg_required_else_help = true)]
    Completions {
        shell: Shell,

        #[arg(default_value = "rustup")]
        command: CompletionCommand,
    },
}

fn update_toolchain_value_parser(s: &str) -> anyhow::Result<PartialChannelToolchainName> {
    PartialChannelToolchainName::from_str(s).inspect_err(|_| {
        if s == "self" {
            info!("if you meant to update rustup itself, use `rustup self update`");
        }
    })
}

/// User input to be set as the default toolchain.
///
/// A value of "none" will be parsed into `Self(None)` which means that the user has requested to
/// unset the default toolchain.
#[derive(Debug, Clone)]
struct DefaultToolchain(Option<Override<PartialToolchainName>>);

impl FromStr for DefaultToolchain {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self(match value.trim_end_matches('/') {
            "none" => None,
            _ => Some(Override::from_str(value)?),
        }))
    }
}

impl RustupSubcmd {
    fn allow_auto_install(&self) -> bool {
        match self {
            // These subcommands execute or rely on the active toolchain, so auto-installing it when
            // missing may be reasonable depending on the user's decision.
            #[cfg(not(windows))]
            Self::Man { .. } => true,
            Self::Doc { .. } | Self::Run { .. } => true,

            // These subcommands don't require the active toolchain, so auto-installing it should be
            // disabled to avoid surprises.
            Self::Check { .. }
            | Self::Completions { .. }
            | Self::Component { .. }
            | Self::Default { .. }
            | Self::DumpTestament
            | Self::Install { .. }
            | Self::Override { .. }
            | Self::Self_ { .. }
            | Self::Set { .. }
            | Self::Show { .. }
            | Self::Target { .. }
            | Self::Toolchain { .. }
            | Self::Uninstall { .. }
            | Self::Update { .. }
            | Self::Which { .. } => false,
        }
    }

    /// Returns whether rustup should warn about having no default toolchain and no installed toolchains.
    fn should_warn_empty_setup(&self) -> bool {
        match self {
            // These subcommands are not about toolchains, so the hint would be noise.
            Self::Completions { .. } | Self::DumpTestament | Self::Self_ { .. } => false,

            // For all other subcommands, the hint may be useful if rustup is still unusable after
            // the command has completed.
            Self::Check { .. }
            | Self::Component { .. }
            | Self::Default { .. }
            | Self::Doc { .. }
            | Self::Install { .. }
            | Self::Override { .. }
            | Self::Run { .. }
            | Self::Set { .. }
            | Self::Show { .. }
            | Self::Target { .. }
            | Self::Toolchain { .. }
            | Self::Uninstall { .. }
            | Self::Update { .. }
            | Self::Which { .. } => true,

            #[cfg(not(windows))]
            Self::Man { .. } => true,
        }
    }
}

#[derive(Debug, Subcommand)]
enum ShowSubcmd {
    /// Show the active toolchain
    #[command(after_help = show_active_toolchain_help())]
    ActiveToolchain {
        /// Enable verbose output with rustc information
        #[arg(short, long)]
        verbose: bool,
    },

    /// Display the computed value of RUSTUP_HOME
    Home,

    /// Show the default profile used for the `rustup install` command
    Profile,
}

#[derive(Debug, Subcommand)]
#[command(
    arg_required_else_help = true,
    subcommand_required = true,
    after_help = toolchain_help(),
)]
enum ToolchainSubcmd {
    /// List installed toolchains
    List {
        /// Enable verbose output with toolchain information
        #[arg(short, long)]
        verbose: bool,

        /// Force the output to be a single column
        #[arg(short, long, conflicts_with = "verbose")]
        quiet: bool,
    },

    /// Install or update the given toolchains, or by default the active toolchain
    #[command(aliases = ["update", "up", "add"], after_help = toolchain_install_help())]
    Install {
        #[command(flatten)]
        opts: UpdateOpts,
    },

    /// Uninstall the given toolchains
    #[command(aliases = ["remove", "rm", "delete", "del"])]
    Uninstall {
        #[command(flatten)]
        opts: UninstallOpts,
    },

    /// Create a custom toolchain by symlinking to a directory
    #[command(after_help = toolchain_link_help())]
    Link {
        /// Custom toolchain name
        toolchain: CustomToolchainName,

        /// Path to the directory
        path: PathBuf,
    },

    /// Write the active toolchain as an override file
    Pin {
        /// Write the toolchain name with host tuple
        #[arg(long)]
        qualified: bool,
    },
}

#[derive(Debug, Default, Args)]
struct CheckOpts {
    /// Don't check for self update when running the `rustup check` command
    #[arg(long)]
    no_self_update: bool,
}

#[derive(Debug, Default, Args)]
struct UpdateOpts {
    #[arg(
        help = official_toolchain_arg_help(),
        num_args = 1..,
    )]
    toolchain: Vec<PartialChannelToolchainName>,

    #[arg(long, value_enum)]
    profile: Option<Profile>,

    /// Comma-separated list of components to be added on installation
    #[arg(short, long, value_delimiter = ',')]
    component: Vec<String>,

    /// Comma-separated list of targets to be added on installation
    #[arg(short, long, value_delimiter = ',')]
    target: Vec<String>,

    /// Don't perform self update when running the `rustup toolchain install` command
    #[arg(long)]
    no_self_update: bool,

    /// Don't try to update the installed toolchain
    #[arg(long)]
    no_update: bool,

    /// Force an update, even if some components are missing
    #[arg(long)]
    force: bool,

    /// Allow rustup to downgrade the toolchain to satisfy your component choice
    #[arg(long)]
    allow_downgrade: bool,

    /// Install toolchains that require an emulator. See https://github.com/rust-lang/rustup/wiki/Non-host-toolchains
    #[arg(long)]
    force_non_host: bool,

    /// Set the installed toolchain as the override for the current directory
    #[arg(long)]
    r#override: bool,

    /// Set the installed toolchain as the default toolchain
    #[arg(long)]
    default: bool,

    /// Indicate update status via exit code
    #[arg(long)]
    check: bool,
}

#[derive(Debug, Default, Args)]
struct UninstallOpts {
    #[arg(
        help = resolvable_toolchain_arg_help(),
        required = true,
        num_args = 1..,
    )]
    toolchain: Vec<PartialToolchainName>,
}

#[derive(Debug, Subcommand)]
#[command(arg_required_else_help = true, subcommand_required = true)]
enum TargetSubcmd {
    /// List installed and available targets
    List {
        #[arg(
            long,
            help = official_toolchain_arg_help(),
        )]
        toolchain: Option<PartialChannelToolchainName>,

        /// List only installed targets
        #[arg(long)]
        installed: bool,

        /// Force the output to be a single column
        #[arg(long, short)]
        quiet: bool,
    },

    /// Add a target to a Rust toolchain
    #[command(alias = "install")]
    Add {
        /// List of targets to install; "all" installs all available targets
        #[arg(required = true, num_args = 1..)]
        target: Vec<String>,

        #[arg(long, help = official_toolchain_arg_help())]
        toolchain: Option<PartialChannelToolchainName>,
    },

    /// Remove a target from a Rust toolchain
    #[command(aliases = ["uninstall", "rm", "delete", "del"])]
    Remove {
        /// List of targets to uninstall
        #[arg(required = true, num_args = 1..)]
        target: Vec<TargetTuple>,

        #[arg(long, help = official_toolchain_arg_help())]
        toolchain: Option<PartialChannelToolchainName>,
    },
}

#[derive(Debug, Subcommand)]
#[command(arg_required_else_help = true, subcommand_required = true)]
enum ComponentSubcmd {
    /// List installed and available components
    List {
        #[arg(long, help = official_toolchain_arg_help())]
        toolchain: Option<PartialChannelToolchainName>,

        /// List only installed components
        #[arg(long)]
        installed: bool,

        /// Force the output to be a single column
        #[arg(long, short)]
        quiet: bool,
    },

    /// Add a component to a Rust toolchain
    Add {
        #[arg(required = true, num_args = 1..)]
        component: Vec<String>,

        #[arg(long, help = official_toolchain_arg_help())]
        toolchain: Option<PartialChannelToolchainName>,

        #[arg(long)]
        target: Option<String>,
    },

    /// Remove a component from a Rust toolchain
    #[command(aliases = ["uninstall", "rm", "delete", "del"])]
    Remove {
        #[arg(required = true, num_args = 1..)]
        component: Vec<String>,

        #[arg(long, help = official_toolchain_arg_help())]
        toolchain: Option<PartialChannelToolchainName>,

        #[arg(long)]
        target: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
#[command(
    after_help = override_help(),
    arg_required_else_help = true,
    subcommand_required = true,
)]
enum OverrideSubcmd {
    /// List directory toolchain overrides
    List,

    /// Set the override toolchain for a directory
    #[command(alias = "add")]
    Set {
        #[arg(help = resolvable_toolchain_arg_help())]
        toolchain: Override<PartialToolchainName>,

        /// Path to the directory
        #[arg(long)]
        path: Option<PathBuf>,
    },

    /// Remove the override toolchain for a directory
    #[command(aliases = ["remove", "rm", "delete", "del"], after_help = override_unset_help())]
    Unset {
        /// Path to the directory
        #[arg(long)]
        path: Option<PathBuf>,

        /// Remove override toolchain for all nonexistent directories
        #[arg(long)]
        nonexistent: bool,
    },
}

#[derive(Debug, Subcommand)]
#[command(
    name = "self",
    arg_required_else_help = true,
    subcommand_required = true
)]
enum SelfSubcmd {
    /// Download and install updates to rustup
    #[command(alias = "up")]
    Update,

    /// Uninstall rustup
    Uninstall {
        /// Disable confirmation prompt
        #[arg(short = 'y', long = "yes")]
        no_prompt: bool,

        /// Do not clean up the `PATH` environment variable
        #[arg(long)]
        no_modify_path: bool,
    },

    /// Upgrade the internal data format
    UpgradeData,
}

#[derive(Debug, Subcommand)]
#[command(arg_required_else_help = true, subcommand_required = true)]
enum SetSubcmd {
    /// The tuple used to identify toolchains when not specified
    DefaultHost { host_tuple: String },

    /// The default components installed with a toolchain
    Profile {
        #[arg(value_enum, default_value_t)]
        profile_name: Profile,
    },

    /// The rustup auto self update mode
    AutoSelfUpdate {
        #[arg(value_enum, default_value_t)]
        auto_self_update_mode: SelfUpdateMode,
    },

    /// The auto toolchain install mode
    AutoInstall {
        #[arg(value_enum, default_value_t)]
        auto_install_mode: Switch,
    },

    /// The new stable release hint mode
    ReleaseHint {
        #[arg(value_enum, default_value_t)]
        release_hint_mode: Switch,
    },
}

#[tracing::instrument(level = "trace", fields(args = format!("{:?}", process.args_os().collect::<Vec<_>>())), skip(process, console_filter))]
pub async fn main(
    current_dir: PathBuf,
    process: &Process,
    console_filter: Handle<EnvFilter, Registry>,
) -> anyhow::Result<ExitCode> {
    let args = process.args_os().collect::<Vec<_>>();
    let cfg = &mut Cfg::from_env(current_dir, true, false, process)?;
    clap_complete::CompleteEnv::with_factory(|| completions::rustup_command(cfg, &args))
        .var("RUSTUP_COMPLETE")
        .bin("rustup")
        .complete();

    self_update::cleanup_self_updater(process, &process.cargo_home()?.join("bin"))?;

    use clap::error::ErrorKind::*;
    let matches = match Rustup::try_parse_from(&args) {
        Ok(matches) => matches,
        Err(err) if err.kind() == DisplayHelp => {
            write!(process.stdout().lock(), "{}", err.render().ansi())?;
            return Ok(ExitCode::SUCCESS);
        }
        Err(err) if err.kind() == DisplayVersion => {
            write!(process.stdout().lock(), "{}", err.render().ansi())?;
            display_version(cfg).await?;
            return Ok(ExitCode::SUCCESS);
        }
        Err(err) => {
            if [
                InvalidSubcommand,
                UnknownArgument,
                DisplayHelpOnMissingArgumentOrSubcommand,
            ]
            .contains(&err.kind())
            {
                write!(process.stdout().lock(), "{}", err.render().ansi())?;
            } else {
                write!(process.stderr().lock(), "{}", err.render().ansi())?;
            }
            return Ok(ExitCode::FAILURE);
        }
    };

    update_console_filter(process, &console_filter, matches.quiet, matches.verbose);

    let Some(subcmd) = matches.subcmd else {
        let help = Rustup::command().render_long_help();
        writeln!(process.stderr().lock(), "{}", help.ansi())?;
        return Ok(ExitCode::FAILURE);
    };

    cfg.quiet = matches.quiet;
    cfg.allow_auto_install = subcmd.allow_auto_install();
    cfg.toolchain_override = matches.plus_toolchain;

    let should_warn = subcmd.should_warn_empty_setup();

    let should_notify = !matches.quiet
        && !matches!(
            subcmd,
            RustupSubcmd::Update { .. } | RustupSubcmd::Install { .. }
        );

    let exit_code = match subcmd {
        RustupSubcmd::DumpTestament => common::dump_testament(process),
        RustupSubcmd::Install { opts } => update(cfg, opts, true).await,
        RustupSubcmd::Uninstall { opts } => toolchain_remove(cfg, opts).await,
        RustupSubcmd::Show { verbose, subcmd } => handle_epipe(match subcmd {
            None => show(cfg, verbose).await,
            Some(ShowSubcmd::ActiveToolchain { verbose }) => {
                show_active_toolchain(cfg, verbose).await
            }
            Some(ShowSubcmd::Home) => show_rustup_home(cfg),
            Some(ShowSubcmd::Profile) => {
                writeln!(process.stdout().lock(), "{}", cfg.get_profile()?)?;
                Ok(ExitCode::SUCCESS)
            }
        }),
        RustupSubcmd::Update {
            toolchain,
            no_self_update,
            allow_downgrade,
            force,
            force_non_host,
            check,
        } => {
            update(
                cfg,
                UpdateOpts {
                    toolchain,
                    no_self_update,
                    allow_downgrade,
                    force,
                    force_non_host,
                    check,
                    ..UpdateOpts::default()
                },
                false,
            )
            .await
        }
        RustupSubcmd::Toolchain { subcmd } => match subcmd {
            ToolchainSubcmd::Install { opts } => update(cfg, opts, true).await,
            ToolchainSubcmd::List { verbose, quiet } => {
                handle_epipe(common::list_toolchains(cfg, verbose, quiet).await)
            }
            ToolchainSubcmd::Link { toolchain, path } => {
                toolchain_link(cfg, &toolchain, &path).await
            }
            ToolchainSubcmd::Uninstall { opts } => toolchain_remove(cfg, opts).await,
            ToolchainSubcmd::Pin { qualified } => pin_active_toolchain(qualified, cfg),
        },
        RustupSubcmd::Check { opts } => check_updates(cfg, opts).await,
        RustupSubcmd::Default {
            toolchain,
            force_non_host,
        } => default_(cfg, toolchain, force_non_host).await,
        RustupSubcmd::Target { subcmd } => match subcmd {
            TargetSubcmd::List {
                toolchain,
                installed,
                quiet,
            } => handle_epipe(target_list(cfg, toolchain, installed, quiet).await),
            TargetSubcmd::Add { target, toolchain } => target_add(cfg, target, toolchain).await,
            TargetSubcmd::Remove { target, toolchain } => {
                target_remove(cfg, target, toolchain).await
            }
        },
        RustupSubcmd::Component { subcmd } => match subcmd {
            ComponentSubcmd::List {
                toolchain,
                installed,
                quiet,
            } => handle_epipe(component_list(cfg, toolchain, installed, quiet).await),
            ComponentSubcmd::Add {
                component,
                toolchain,
                target,
            } => component_add(cfg, component, toolchain, target).await,
            ComponentSubcmd::Remove {
                component,
                toolchain,
                target,
            } => component_remove(cfg, component, toolchain, target).await,
        },
        RustupSubcmd::Override { subcmd } => match subcmd {
            OverrideSubcmd::List => handle_epipe(common::list_overrides(cfg)),
            OverrideSubcmd::Set { toolchain, path } => {
                override_add(cfg, toolchain, path.as_deref()).await
            }
            OverrideSubcmd::Unset { path, nonexistent } => {
                override_remove(cfg, path.as_deref(), nonexistent)
            }
        },
        RustupSubcmd::Run {
            toolchain,
            command,
            install,
        } => run(cfg, toolchain, command, install)
            .await
            .map(ExitCode::from),
        RustupSubcmd::Which { command, toolchain } => which(cfg, &command, toolchain).await,
        RustupSubcmd::Doc {
            path,
            serve,
            toolchain,
            topic,
            page,
        } => docs::doc(cfg, path, serve, toolchain, topic.as_deref(), &page).await,
        #[cfg(not(windows))]
        RustupSubcmd::Man { command, toolchain } => docs::man(cfg, &command, toolchain).await,
        RustupSubcmd::Self_ { subcmd } => match subcmd {
            SelfSubcmd::Update => self_update::update(cfg).await,
            SelfSubcmd::Uninstall {
                no_prompt,
                no_modify_path,
            } => self_update::uninstall(no_prompt, no_modify_path, cfg),
            SelfSubcmd::UpgradeData => upgrade_data(cfg).map(|_| ExitCode::SUCCESS),
        },
        RustupSubcmd::Set { subcmd } => match subcmd {
            SetSubcmd::DefaultHost { host_tuple } => cfg
                .set_default_host_tuple(host_tuple)
                .map(|_| ExitCode::SUCCESS),
            SetSubcmd::Profile { profile_name } => {
                cfg.set_profile(profile_name).map(|_| ExitCode::SUCCESS)
            }
            SetSubcmd::AutoSelfUpdate {
                auto_self_update_mode,
            } => set_auto_self_update(cfg, auto_self_update_mode),
            SetSubcmd::AutoInstall { auto_install_mode } => cfg
                .set_auto_install(auto_install_mode)
                .map(|_| ExitCode::SUCCESS),
            SetSubcmd::ReleaseHint { release_hint_mode } => cfg
                .set_release_hint(release_hint_mode)
                .map(|_| ExitCode::SUCCESS),
        },
        RustupSubcmd::Completions { shell, command } => {
            output_completion_script(shell, command, process)
        }
    }?;

    if should_warn && cfg.list_toolchains(true)?.is_empty() && cfg.get_default()?.is_none() {
        warn!("no toolchain installed and no default toolchain set\n{DEFAULT_STABLE_HINT}");
    }

    if should_notify && let Err(e) = notify_release(cfg) {
        warn!("could not check if there is a new Rust release: {e}");
    }

    Ok(exit_code)
}

#[tracing::instrument(level = "trace", skip_all)]
fn upgrade_data(cfg: &Cfg<'_>) -> anyhow::Result<()> {
    let current_version = cfg.settings_file.with(|s| Ok(s.version))?;
    if current_version == MetadataVersion::default() {
        info!("nothing to upgrade: metadata version is already '{current_version}'");
        return Ok(());
    }

    info!(
        "upgrading metadata version from {current_version} to {}",
        MetadataVersion::default()
    );
    match current_version {
        MetadataVersion::V2 => {
            // The toolchain installation format changed. Just delete them all.
            warn!(
                "this upgrade will remove all existing toolchains; you will need to reinstall them"
            );

            let dirs = utils::read_dir("toolchains", &cfg.toolchains_dir)?;
            for dir in dirs {
                let dir = dir.context("IO Error reading toolchains")?;
                utils::remove_dir("toolchain", &dir.path())?;
            }

            // Also delete the update hashes
            let files = utils::read_dir("update hashes", &cfg.update_hash_dir)?;
            for file in files {
                let file = file.context("IO Error reading update hashes")?;
                utils::remove_file("update hash", &file.path())?;
            }

            cfg.settings_file.with_mut(|s| {
                s.version = MetadataVersion::default();
                Ok(())
            })
        }
        MetadataVersion::V12 => unreachable!(),
    }
}

/// Notifies a user with a hint whenever a new Rust release is available.
/// This is only shown at max once per day and only if not in proxy mode.
fn notify_release(cfg: &Cfg<'_>) -> anyhow::Result<()> {
    if cfg.settings_file.with(|s| Ok(s.release_hint))? == Some(Switch::Disable) {
        return Ok(());
    }

    let time_now = Timestamp::now();

    // Limit notifications to at most once per day.
    // This is checked before loading the manifest to avoid unnecessary disk I/O.
    let last_notified = cfg.state_file.with(|s| {
        Ok(Timestamp::from_second(
            s.last_release_notified_secs.unwrap_or(0),
        )?)
    })?;
    if time_now.saturating_sub(NOTIFY_INTERVAL_SECS.seconds())? < last_notified {
        return Ok(());
    }

    let default_host = cfg.default_host_tuple()?;
    let stable_desc = PartialChannelToolchainName::from_str("stable")?.complete(&default_host)?;
    let stable = match ChannelToolchain::new(cfg, stable_desc) {
        Ok(stable) => stable,
        // If the `stable` toolchain is not installed, we don't notify the user.
        Err(RustupError::ToolchainNotInstalled { .. }) => return Ok(()),
        Err(e) => return Err(anyhow!(e).context("while looking for local stable toolchain")),
    };
    let release_date_str = match stable.get_manifestation() {
        Ok(manifestation) => match manifestation.load_manifest_date() {
            Ok(Some(date)) => date,
            Ok(None) | Err(_) => FALLBACK_RELEASE_DATE.to_owned(),
        },
        Err(_) => FALLBACK_RELEASE_DATE.to_owned(),
    };

    let today = time_now.to_zoned_datetime(TimeZone::UTC).date();
    let release_date = Date::strptime("%Y-%m-%d", &release_date_str).map_err(|e| {
        let release_date_str = release_date_str
            .chars()
            .take(15)
            .flat_map(char::escape_default)
            .collect::<String>();
        anyhow!(e).context(format!("could not parse release date '{release_date_str}'"))
    })?;

    // Skip the hint if fewer than 6 weeks have passed since the last known release.
    if (today - release_date).get_days() < RELEASE_CYCLE_DAYS {
        return Ok(());
    }

    cfg.state_file.with_mut(|s| {
        s.last_release_notified_secs = Some((time_now - Timestamp::UNIX_EPOCH).as_secs());
        Ok(())
    })?;

    writeln!(
        cfg.process.stderr().lock(),
        "hint: a new stable Rust release is available, run `rustup update stable` to install it"
    )?;

    Ok(())
}

const RELEASE_CYCLE_DAYS: i32 = 42;
const NOTIFY_INTERVAL_SECS: i64 = 24 * 60 * 60;
const FALLBACK_RELEASE_DATE: &str = "2026-04-17";

async fn default_(
    cfg: &Cfg<'_>,
    toolchain: Option<DefaultToolchain>,
    force_non_host: bool,
) -> anyhow::Result<ExitCode> {
    common::warn_if_host_is_emulated(cfg.process);

    let Some(toolchain) = toolchain else {
        let default_toolchain = cfg
            .get_default()?
            .ok_or_else(|| anyhow!("no default toolchain is configured"))?;
        writeln!(cfg.process.stdout().lock(), "{default_toolchain} (default)")?;
        return Ok(ExitCode::SUCCESS);
    };

    match toolchain.0 {
        None => cfg.set_default(None)?,
        Some(toolchain) => match toolchain.resolve(cfg)? {
            PartialToolchainName::Custom(toolchain_name) => {
                Toolchain::new(cfg, toolchain_name.clone().into())?;
                cfg.set_default(Some(&toolchain_name.into()))?;
            }
            PartialToolchainName::Channel(toolchain) => {
                let desc = toolchain.clone().complete(&cfg.default_host_tuple()?)?;
                let installed = cfg
                    .ensure_installed(&desc, vec![], vec![], None, force_non_host, true)
                    .await?;
                let status = installed.status;

                cfg.set_default(Some(&toolchain.clone().into()))?;

                if matches!(status, UpdateStatus::Unchanged) {
                    info!(
                        "{toolchain} remains unchanged on `{}`",
                        installed.inner.rustc_version().await
                    );
                } else {
                    writeln!(cfg.process.stdout().lock())?;

                    common::show_channel_update(cfg, PackageUpdate::Toolchain(desc), Ok(status))
                        .await?;
                }
            }
        },
    }

    if let Some((toolchain, source)) = cfg.active_toolchain()?
        && !matches!(source, ActiveSource::Default)
    {
        info!(
            "note that the toolchain '{toolchain}' is currently in use ({})",
            source.to_reason()
        );
    }
    Ok(ExitCode::SUCCESS)
}

async fn check_updates(cfg: &Cfg<'_>, opts: CheckOpts) -> anyhow::Result<ExitCode> {
    let t = cfg.process.stdout();
    let use_colors = matches!(t.color_choice(), ColorChoice::Auto | ColorChoice::Always);
    let mut update_available = false;
    let channels = list_tracking_channels(cfg)?;
    let channels_len = channels.len();

    // Check updates for all channels unless `RUSTUP_CONCURRENT_DOWNLOADS` is set to 1,
    // since the overhead of spawning many concurrent tasks here is acceptable.
    let concurrent_downloads = match cfg.process.concurrent_downloads() {
        Some(1) => 1,
        Some(_) | None => channels_len,
    };

    let (bold, transient, error, good, warn) = if use_colors {
        (Style::new().bold(), TRANSIENT, ERROR, GOOD, WARN)
    } else {
        Default::default()
    };

    // Ensure that `.buffered()` is never called with 0 as this will cause a hang.
    // See: https://github.com/rust-lang/futures-rs/pull/1194#discussion_r209501774
    if channels_len > 0 {
        let multi_progress_bars =
            MultiProgress::with_draw_target(cfg.process.progress_draw_target());
        // Help avoid flickering by moving the cursor instead of clearing the line.
        multi_progress_bars.set_move_cursor(true);
        let semaphore = Arc::new(Semaphore::new(concurrent_downloads));
        let channels = tokio_stream::iter(channels).map(|distributable| {
            let msg = format!("{bold}{} - {bold:#}", distributable.desc());
            let status = "Checking...";
            let template = format!(
                "{{msg}}{transient}{status}{transient:#} {transient}{{spinner}}{transient:#}"
            );
            let pb = multi_progress_bars.add(ProgressBar::new(1));
            pb.set_style(
                ProgressStyle::with_template(template.as_str())
                    .unwrap()
                    .tick_chars(r"|/-\ "),
            );
            pb.set_message(msg.clone());
            pb.enable_steady_tick(Duration::from_millis(100));

            let sem = semaphore.clone();
            async move {
                let _permit = sem.acquire().await.unwrap();
                let current_version = distributable.show_version()?;
                let dist_version = match distributable.fetch_dist_manifest().await? {
                    Some(Hashed { inner, .. }) => Some(inner.get_rust_version()?.to_string()),
                    None => None,
                };
                let mut update_a = false;

                let template = match (current_version, dist_version) {
                    (None, None) => {
                        let status = "cannot identify installed or update versions";
                        format!("{msg}{error}{status}{error:#}")
                    }
                    (Some(cv), None) => {
                        let status = "up to date";
                        format!("{msg}{good}{status}{good:#}: {cv}")
                    }
                    (Some(cv), Some(dv)) => {
                        let status = "update available";
                        update_a = true;
                        format!("{msg}{warn}{status}{warn:#}: {cv} -> {dv}")
                    }
                    (None, Some(dv)) => {
                        let status = "update available";
                        update_a = true;
                        format!("{msg}{warn}{status}{warn:#}: (unknown version) -> {dv}")
                    }
                };
                pb.set_style(ProgressStyle::with_template(template.as_str()).unwrap());
                pb.finish();
                Ok::<(bool, String), Error>((update_a, template))
            }
        });

        // If we are running in a TTY, we can use `buffer_unordered` since
        // displaying the output in the correct order is already handled by
        // `indicatif`.
        let has_progress_bars = !multi_progress_bars.is_hidden();
        let channels = if has_progress_bars {
            channels
                .buffer_unordered(channels_len)
                .collect::<Vec<_>>()
                .await
        } else {
            channels
                .buffered(concurrent_downloads)
                .collect::<Vec<_>>()
                .await
        };

        let t = cfg.process.stdout();
        for result in channels {
            let (update_a, message) = result?;
            if update_a {
                update_available = true;
            }
            if !has_progress_bars {
                writeln!(t.lock(), "{message}")?;
            }
        }
        if has_progress_bars {
            // HACK: Add a final newline to avoid possible display issues with `indicatif` in
            // certain terminal emulators. Currently, `indicatif` puts a series of spaces at the end
            // of the line, forcing any output after the progress bar to be on a second line. This
            // might not be desirable in all cases.
            writeln!(t.lock())?;
        }
    }

    let self_update_mode = SelfUpdateMode::from_cfg(cfg)?;
    // Priority: no-self-update feature > self_update_mode > no-self-update args.
    // Check for update only if rustup does **not** have the no-self-update feature,
    // and auto-self-update is configured to **enable** or **check-only**
    // and has **no** no-self-update parameter.
    let self_update = !cfg!(feature = "no-self-update")
        && matches!(
            self_update_mode,
            SelfUpdateMode::Enable | SelfUpdateMode::CheckOnly
        )
        && !opts.no_self_update;

    if self_update && check_rustup_update(&DownloadCfg::new(cfg)?).await? {
        update_available = true;
    }

    Ok(if update_available {
        ExitCode::UPDATES_AVAILABLE
    } else {
        ExitCode::SUCCESS
    })
}

async fn update(
    cfg: &mut Cfg<'_>,
    opts: UpdateOpts,
    ensure_active_toolchain: bool,
) -> anyhow::Result<ExitCode> {
    let mut exit_code = ExitCode::SUCCESS;

    common::warn_if_host_is_emulated(cfg.process);
    let self_update_mode = SelfUpdateMode::from_cfg(cfg)?;
    let should_self_update = !opts.no_self_update;
    let force_non_host = opts.force_non_host;
    cfg.profile_override = opts.profile;

    let cfg = &cfg;
    if cfg.get_profile()? == Profile::Complete {
        warn!("{}", common::WARN_COMPLETE_PROFILE);
    }

    let dl_cfg = DownloadCfg::new(cfg)?;
    let names = opts.toolchain;
    let gc_candidates = if !names.is_empty() {
        let mut candidates = Vec::with_capacity(names.len());
        for name in names {
            // This needs another pass to fix it all up
            if !name.target.is_empty() {
                let host_arch = TargetTuple::from_host_or_build(cfg.process);
                let target_tuple = name.clone().complete(&host_arch)?.target;
                common::check_non_host_toolchain(
                    name.to_string(),
                    &host_arch,
                    &target_tuple,
                    force_non_host,
                )?;
            }
            let desc = name.clone().complete(&cfg.default_host_tuple()?)?;

            let components = opts.component.iter().map(|s| &**s).collect::<Vec<_>>();
            let targets = opts.target.iter().map(|s| &**s).collect::<Vec<_>>();
            let dist_opts = DistOptions::new(
                &components,
                &targets,
                &desc,
                cfg.get_profile()?,
                opts.force,
                cfg,
            )?;

            let status = match ChannelToolchain::new(cfg, desc.clone()) {
                Ok(d) => {
                    if !opts.no_update {
                        InstallMethod::Dist(dist_opts.for_update(&d, opts.allow_downgrade))
                            .install(None)
                            .await?
                    } else {
                        UpdateStatus::Unchanged
                    }
                }
                Err(RustupError::ToolchainNotInstalled { .. }) => {
                    ChannelToolchain::install(dist_opts).await?.status
                }
                Err(e) => Err(e)?,
            };

            writeln!(cfg.process.stdout().lock())?;
            common::show_channel_update(
                cfg,
                PackageUpdate::Toolchain(desc.clone()),
                Ok(status.clone()),
            )
            .await?;

            if opts.r#override {
                cfg.make_override(&cfg.current_dir, &name)?;
            }

            if opts.default
                || (cfg.get_default()?.is_none()
                    && matches!(status, UpdateStatus::Installed { .. }))
            {
                cfg.set_default(Some(&name.into()))?;
            }

            candidates.extend(status.into_obj())
        }
        exit_code &= self_update_mode.update(should_self_update, &dl_cfg).await?;
        Some(candidates)
    } else if ensure_active_toolchain {
        let (toolchain, source) = cfg
            .ensure_active_toolchain(Some(force_non_host), true)
            .await?;
        info!("the active toolchain `{}` has been installed", *toolchain);
        info!("it's active because: {}", source.to_reason());
        exit_code &= self_update_mode.update(should_self_update, &dl_cfg).await?;
        Some(toolchain.status.into_obj().into_iter().collect())
    } else {
        exit_code &= common::update_all_channels(cfg, opts.force, opts.check).await?;
        exit_code &= self_update_mode.update(should_self_update, &dl_cfg).await?;

        if let Err(error) = dl_cfg.clean_all() {
            warn!("unable to clean up downloads & tmp directories: {error:#}");
        }

        None
    };

    cfg.obj_locker()?.gc(
        gc_candidates
            .as_ref()
            .map(|cs| cs.iter().map(|o| o.as_ref())),
        cfg,
    )?;

    Ok(exit_code)
}

async fn run(
    cfg: &Cfg<'_>,
    toolchain: PartialToolchainNameOrPath,
    command: Vec<String>,
    install: bool,
) -> anyhow::Result<ExitStatus> {
    let toolchain = toolchain.complete(&cfg.default_host_tuple()?)?;
    let toolchain = Toolchain::from_local(toolchain, install, cfg).await?;
    let cmd = toolchain.command(&command[0])?;
    command::run_command_for_dir(cmd, &command[0], &command[1..])
}

async fn which(
    cfg: &Cfg<'_>,
    binary: &str,
    toolchain: Option<PartialToolchainName>,
) -> anyhow::Result<ExitCode> {
    let (toolchain, _) = cfg
        .local_toolchain(match toolchain {
            Some(name) => Some((
                name.complete(&cfg.default_host_tuple()?)?.into(),
                ActiveSource::CommandLine, // From --toolchain option
            )),
            None => None,
        })
        .await?;

    let binary_path = toolchain.binary_file(binary);
    if utils::is_file(&binary_path) {
        writeln!(cfg.process.stdout().lock(), "{}", binary_path.display())?;
        return Ok(ExitCode::SUCCESS);
    }

    let toolchain_name = toolchain.name();
    let Some(component_name) = component_for_bin(binary) else {
        return Err(anyhow!(
            "unknown binary '{binary}' in toolchain '{toolchain_name}'",
        ));
    };

    let selector = match cfg.active_toolchain() {
        Ok(Some((t, _))) if &t == toolchain_name => String::new(),
        _ => format!("--toolchain {} ", toolchain.name()),
    };

    Err(anyhow!(
        "'{binary}' is not installed for the toolchain '{toolchain_name}'.\nhelp: run `rustup component add {selector}{component_name}` to install it"
    ))
}

#[tracing::instrument(level = "trace", skip_all)]
async fn show(cfg: &Cfg<'_>, verbose: bool) -> anyhow::Result<ExitCode> {
    common::warn_if_host_is_emulated(cfg.process);

    let t = cfg.process.stdout();

    // Print host tuple
    writeln!(
        t.lock(),
        "{HEADER}Default host: {HEADER:#}{}",
        cfg.default_host_tuple()?
    )?;

    // Print rustup home directory
    {
        let mut t = t.lock();
        writeln!(
            t,
            "{HEADER}rustup home:  {HEADER:#}{}",
            cfg.rustup_dir.display()
        )?;
        writeln!(t)?;
    }

    let mut installed_toolchains = cfg.list_toolchains(cfg.quiet)?;
    installed_toolchains.sort();
    let active_toolchain_and_source: Option<(ToolchainName, ActiveSource)> =
        if let Ok(Some((ToolchainNameOrPath::Named(toolchain_name), source))) =
            cfg.maybe_ensure_active_toolchain().await
        {
            Some((toolchain_name, source))
        } else {
            None
        };

    let (active_toolchain_name, _active_source) = active_toolchain_and_source
        .as_ref()
        .map(|atar| (&atar.0, &atar.1))
        .unzip();

    // show installed toolchains
    print_header(&t, "installed toolchains")?;

    let default_toolchain_name = cfg.get_default()?;
    let last_index = installed_toolchains.len().wrapping_sub(1);
    for (n, toolchain_name) in installed_toolchains.into_iter().enumerate() {
        let is_default_toolchain = default_toolchain_name.as_ref() == Some(&toolchain_name);
        let is_active_toolchain = active_toolchain_name == Some(&toolchain_name);

        let status_str = match (is_active_toolchain, is_default_toolchain) {
            (true, true) => " (active, default)",
            (true, false) => " (active)",
            (false, true) => " (default)",
            (false, false) => "",
        };

        let mut t = t.lock();

        writeln!(t, "{toolchain_name}{CONTEXT}{status_str}{CONTEXT:#}")?;

        if verbose {
            let toolchain = Toolchain::new(cfg, toolchain_name.into())?;
            writeln!(
                t,
                "  {}\n  path: {}",
                toolchain.rustc_version().await,
                toolchain.path().display()
            )?;
            if n != last_index {
                writeln!(t)?;
            }
        }
    }

    // show active toolchain
    writeln!(t.lock())?;

    print_header(&t, "active toolchain")?;

    let Some((active_toolchain_name, active_source)) = active_toolchain_and_source else {
        writeln!(t.lock(), "no active toolchain")?;
        return Ok(ExitCode::SUCCESS);
    };

    writeln!(t.lock(), "name: {active_toolchain_name}")?;
    writeln!(t.lock(), "active because: {}", active_source.to_reason())?;

    let active_toolchain = match Toolchain::new(cfg, active_toolchain_name.clone().into()) {
        Ok(active_toolchain) => active_toolchain,
        Err(
            RustupError::ToolchainNotInstalled { .. } | RustupError::PathToolchainNotInstalled(..),
        ) => {
            info!("the active toolchain `{active_toolchain_name}` is not installed");
            return Ok(ExitCode::SUCCESS);
        }
        Err(e) => return Err(e.into()),
    };

    if verbose {
        writeln!(
            t.lock(),
            "compiler: {}",
            active_toolchain.rustc_version().await
        )?;
        writeln!(t.lock(), "path: {}", active_toolchain.path().display())?;
    }

    // show installed targets for the active toolchain
    writeln!(t.lock(), "installed targets:")?;

    let active_toolchain_targets = match active_toolchain_name {
        ToolchainName::Channel(desc) => ChannelToolchain::new(cfg, desc)?
            .components()?
            .into_iter()
            .filter_map(|c| {
                (c.installed && c.component.is_std())
                    .then(|| c.component.target.expect("rust-std should have a target"))
            })
            .collect(),
        ToolchainName::Custom(name) => {
            Toolchain::new(cfg, ToolchainNameOrPath::Named(name.into()))?.installed_targets()?
        }
    };

    for target in active_toolchain_targets {
        writeln!(t.lock(), "  {target}")?;
    }

    fn print_header(t: &ColorableTerminal, text: &str) -> Result<(), Error> {
        let divider = "-".repeat(text.len());
        let mut term_lock = t.lock();
        writeln!(term_lock, "{HEADER}{text}{HEADER:#}")?;
        writeln!(term_lock, "{HEADER}{divider}{HEADER:#}")?;
        Ok(())
    }

    Ok(ExitCode::SUCCESS)
}

#[tracing::instrument(level = "trace", skip_all)]
async fn show_active_toolchain(cfg: &Cfg<'_>, verbose: bool) -> anyhow::Result<ExitCode> {
    match cfg.maybe_ensure_active_toolchain().await? {
        Some((toolchain_name, source)) => {
            let toolchain = Toolchain::with_source(cfg, toolchain_name, &source)?;
            if verbose {
                writeln!(
                    cfg.process.stdout().lock(),
                    "{}\nactive because: {}\ncompiler: {}\npath: {}",
                    toolchain.name(),
                    source.to_reason(),
                    toolchain.rustc_version().await,
                    toolchain.path().display()
                )?;
            } else {
                writeln!(
                    cfg.process.stdout().lock(),
                    "{} ({})",
                    toolchain.name(),
                    match source {
                        ActiveSource::Default => Cow::Borrowed("default"),
                        _ => Cow::Owned(source.to_reason()),
                    }
                )?;
            }
        }
        None => return Err(anyhow!("no active toolchain")),
    }
    Ok(ExitCode::SUCCESS)
}

#[tracing::instrument(level = "trace", skip_all)]
fn show_rustup_home(cfg: &Cfg<'_>) -> anyhow::Result<ExitCode> {
    writeln!(cfg.process.stdout().lock(), "{}", cfg.rustup_dir.display())?;
    Ok(ExitCode::SUCCESS)
}

async fn target_list(
    cfg: &Cfg<'_>,
    toolchain: Option<PartialChannelToolchainName>,
    installed_only: bool,
    quiet: bool,
) -> anyhow::Result<ExitCode> {
    let toolchain = toolchain.map(|desc| (desc, ActiveSource::CommandLine));

    // If a toolchain is Distributable, we can assume it has a manifest and thus print all possible targets and the installed ones.
    // However, if it is a custom toolchain, we can only print the installed targets.
    // NB: this decision is made based on the absence of a manifest in custom toolchains.
    if let Ok(distributable) = ChannelToolchain::from_partial(toolchain.clone(), cfg).await {
        common::list_items(
            distributable.components()?.into_iter().filter_map(|c| {
                if c.component.is_std() && c.available {
                    c.component.target.map(|target| (target, c.installed))
                } else {
                    None
                }
            }),
            installed_only,
            quiet,
            cfg.process,
        )
    } else {
        let toolchain = cfg.toolchain_from_partial(toolchain).await?.0;
        common::list_items(
            toolchain.installed_targets()?.iter().map(|s| (s, true)),
            installed_only,
            quiet,
            cfg.process,
        )
    }
}

async fn target_add(
    cfg: &Cfg<'_>,
    targets: Vec<String>,
    toolchain: Option<PartialChannelToolchainName>,
) -> anyhow::Result<ExitCode> {
    // XXX: long term move this error to cli ? the normal .into doesn't work
    // because Result here is the wrong sort and expression type ascription
    // isn't a feature yet.
    // list_components *and* add_components would both be inappropriate for
    // custom toolchains.
    let distributable = ChannelToolchain::from_partial(
        toolchain.map(|desc| (desc, ActiveSource::CommandLine)),
        cfg,
    )
    .await?;

    let all = targets.iter().any(|it| it == "all");
    if all && targets.len() != 1 {
        return Err(anyhow!(
            "`rustup target add {}` includes `all`",
            targets.join(" ")
        ));
    }

    let status = if all {
        distributable
            .add_components(distributable.components()?.into_iter().filter_map(|c| {
                (c.available && !c.installed && c.component.is_std()).then_some(Ok(c.component))
            }))
            .await
    } else {
        distributable
            .add_components(
                targets
                    .into_iter()
                    .map(|target| Ok(Component::std(TargetTuple::new(target)))),
            )
            .await
    }?;
    if let Some(obj) = status.into_obj() {
        cfg.obj_locker()?.gc(Some([&*obj]), cfg)?;
    }

    Ok(ExitCode::SUCCESS)
}

async fn target_remove(
    cfg: &Cfg<'_>,
    targets: Vec<TargetTuple>,
    toolchain: Option<PartialChannelToolchainName>,
) -> anyhow::Result<ExitCode> {
    let distributable = ChannelToolchain::from_partial(
        toolchain.map(|desc| (desc, ActiveSource::CommandLine)),
        cfg,
    )
    .await?;

    if targets.contains(&cfg.default_host_tuple()?) {
        warn!(
            "removing the default host target; proc-macros and build scripts might no longer build"
        );
    }

    let mut remaining_targets = distributable.toolchain.installed_targets()?;
    remaining_targets.retain(|it| !targets.contains(it));
    if remaining_targets.is_empty() {
        warn!("removing the last target; no build targets will be available");
    }

    let status = distributable
        .remove_components(targets.into_iter().map(|c| Ok(Component::std(c))))
        .await?;
    if let Some(obj) = status.into_obj() {
        cfg.obj_locker()?.gc(Some([&*obj]), cfg)?;
    }

    Ok(ExitCode::SUCCESS)
}

async fn component_list(
    cfg: &Cfg<'_>,
    toolchain: Option<PartialChannelToolchainName>,
    installed_only: bool,
    quiet: bool,
) -> anyhow::Result<ExitCode> {
    let toolchain = toolchain.map(|desc| (desc, ActiveSource::CommandLine));

    // downcasting required because the toolchain files can name any toolchain
    if let Ok(distributable) = ChannelToolchain::from_partial(toolchain.clone(), cfg).await {
        common::list_items(
            distributable
                .components()?
                .into_iter()
                .filter_map(|c| c.available.then_some((c.name, c.installed))),
            installed_only,
            quiet,
            cfg.process,
        )
    } else {
        let toolchain = cfg.toolchain_from_partial(toolchain).await?.0;
        common::list_items(
            toolchain
                .installed_components()?
                .iter()
                .map(|s| (s.name(), true)),
            installed_only,
            quiet,
            cfg.process,
        )
    }
}

async fn component_add(
    cfg: &Cfg<'_>,
    components: Vec<String>,
    toolchain: Option<PartialChannelToolchainName>,
    target: Option<String>,
) -> anyhow::Result<ExitCode> {
    let distributable = ChannelToolchain::from_partial(
        toolchain.map(|desc| (desc, ActiveSource::CommandLine)),
        cfg,
    )
    .await?;

    let target = get_target(target, &distributable);

    let status = distributable
        .add_components(
            components
                .into_iter()
                .map(|component| Component::try_new(&component, &distributable, target.as_ref())),
        )
        .await?;
    if let Some(obj) = status.into_obj() {
        cfg.obj_locker()?.gc(Some([&*obj]), cfg)?;
    }

    Ok(ExitCode::SUCCESS)
}

fn get_target(target: Option<String>, distributable: &ChannelToolchain<'_>) -> Option<TargetTuple> {
    target
        .map(TargetTuple::new)
        .or_else(|| Some(distributable.desc().target.clone()))
}

async fn component_remove(
    cfg: &Cfg<'_>,
    components: Vec<String>,
    toolchain: Option<PartialChannelToolchainName>,
    target: Option<String>,
) -> anyhow::Result<ExitCode> {
    let toolchain = toolchain.map(|desc| (desc, ActiveSource::CommandLine));
    let distributable = ChannelToolchain::from_partial(toolchain, cfg).await?;
    let target = get_target(target, &distributable);

    let status = distributable
        .remove_components(
            components
                .iter()
                .map(|component| Component::try_new(component, &distributable, target.as_ref())),
        )
        .await?;
    if let Some(obj) = status.into_obj() {
        cfg.obj_locker()?.gc(Some([&*obj]), cfg)?;
    }

    Ok(ExitCode::SUCCESS)
}

async fn toolchain_link(
    cfg: &Cfg<'_>,
    toolchain: &CustomToolchainName,
    src: &Path,
) -> anyhow::Result<ExitCode> {
    utils::ensure_dir_exists("refs", &cfg.refs_dir)?;
    let mut pathbuf = PathBuf::from(src);

    pathbuf.push("lib");
    utils::assert_is_directory(&pathbuf)?;
    pathbuf.pop();
    pathbuf.push("bin");
    utils::assert_is_directory(&pathbuf)?;
    pathbuf.push(format!("rustc{EXE_SUFFIX}"));
    utils::assert_is_file(&pathbuf)?;

    InstallMethod::Link {
        src: &cfg.current_dir.join(src),
        toolchain,
        cfg,
    }
    .install(None)
    .await?;

    Ok(ExitCode::SUCCESS)
}

async fn toolchain_remove(cfg: &Cfg<'_>, opts: UninstallOpts) -> anyhow::Result<ExitCode> {
    let default_toolchain = cfg.get_default().ok().flatten();
    let active_toolchain = match cfg.active_toolchain() {
        Ok(Some((t, _))) => Some(t),
        Ok(None) | Err(_) => None,
    };

    let toolchains = opts.toolchain;
    let mut gc_candidates = Vec::with_capacity(toolchains.len());
    for toolchain_name in toolchains {
        let toolchain_name = toolchain_name.complete(&cfg.default_host_tuple()?)?;

        if active_toolchain
            .as_ref()
            .is_some_and(|n| n == &toolchain_name)
        {
            warn!(
                "removing the active toolchain; a toolchain override will be required for running Rust tools"
            );
        }
        if default_toolchain
            .as_ref()
            .is_some_and(|n| n == &toolchain_name)
        {
            warn!(
                "removing the default toolchain; proc-macros and build scripts might no longer build"
            );
        }

        gc_candidates.extend(Toolchain::ensure_removed(cfg, toolchain_name.into())?);
    }

    if !gc_candidates.is_empty() {
        cfg.obj_locker()?
            .gc(Some(gc_candidates.iter().map(|c| c.as_os_str())), cfg)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn pin_active_toolchain(qualified: bool, cfg: &Cfg<'_>) -> anyhow::Result<ExitCode> {
    let default_host = cfg.default_host_tuple()?;

    let (mut r#override, backfill_components_and_targets) =
        match cfg.find_override_config(cfg.toolchain_override.as_ref())? {
            Some((o, _)) => (o, None),
            None => {
                let default = cfg
                    .get_default_resolvable()?
                    .context("no default toolchain to pin")?;
                let components_and_targets = match &default {
                    PartialToolchainName::Channel(desc) => {
                        let tc = ChannelToolchain::new(cfg, desc.clone().complete(&default_host)?)?;
                        let host = &tc.desc().target;
                        let manifest = tc.get_manifest()?;

                        let (mut components, mut targets) = (vec![], vec![]);
                        for c in tc.components()? {
                            if !(c.available && c.installed) {
                                continue;
                            }

                            match c.component.target {
                                Some(t) if c.component.is_std() && t != *host => {
                                    targets.push(t.to_string())
                                }
                                Some(_) | None => {
                                    components.push(manifest.display_name(&c.component, host));
                                }
                            }
                        }
                        Some((components, targets))
                    }
                    PartialToolchainName::Custom(_) => None,
                };
                (OverrideCfg::from(default), components_and_targets)
            }
        };
    if qualified && let OverrideCfg::Channel { toolchain, .. } = &mut r#override {
        toolchain.target = PartialTargetTuple::new(&default_host).unwrap();
    }

    let mut r#override = OverrideFile::from(r#override);
    if let Some((components, targets)) = backfill_components_and_targets {
        r#override.toolchain.components = Some(components);
        r#override.toolchain.targets = Some(targets);
    }

    let rel_path = "rust-toolchain.toml";
    let path = cfg.process.current_dir()?.join(rel_path);
    if path
        .try_exists()
        .context("failed to check for existing override file")?
    {
        return Err(anyhow!(
            "found existing override file at '{rel_path}', refusing to overwrite"
        ));
    }

    let mut toml_buf = toml::ser::Buffer::new();
    r#override
        .serialize(toml::Serializer::new(&mut toml_buf))
        .context("failed to serialize override file to TOML")?;
    utils::write_file(
        "override file",
        &path,
        &format!(
            "# Check the docs at https://rust-lang.github.io/rustup/overrides.html#the-toolchain-file\n\n{toml_buf}",
        ),
    )?;
    if path.with_file_name("rust-toolchain").is_file() {
        warn!(
            "existing 'rust-toolchain' takes precedence; newly created 'rust-toolchain.toml' will be ignored"
        );
    }
    Ok(ExitCode::SUCCESS)
}

async fn override_add(
    cfg: &Cfg<'_>,
    toolchain: Override<PartialToolchainName>,
    path: Option<&Path>,
) -> anyhow::Result<ExitCode> {
    let toolchain_name = toolchain
        .clone()
        .resolve(cfg)?
        .complete(&cfg.default_host_tuple()?)?;
    let installed = Toolchain::new(cfg, toolchain_name.clone().into());
    let unchanged = match (installed, &toolchain_name) {
        (Ok(installed), ToolchainName::Channel(_)) => Some(installed),
        (Ok(_), ToolchainName::Custom(_)) => None,
        (Err(RustupError::ToolchainNotInstalled { .. }), ToolchainName::Channel(desc)) => {
            let options = DistOptions::new(&[], &[], desc, cfg.get_profile()?, false, cfg)?;
            let status = ChannelToolchain::install(options).await?.status;
            writeln!(cfg.process.stdout().lock())?;
            common::show_channel_update(cfg, PackageUpdate::Toolchain(desc.clone()), Ok(status))
                .await?;
            None
        }
        (Err(e), _) => return Err(e.into()),
    };

    // Relative to the directory rustup runs in, which `path::absolute` alone
    // would take from the OS rather than from `cfg`.
    let path = match path {
        Some(path) => &path::absolute(cfg.current_dir.join(path))?,
        None => &cfg.current_dir,
    };
    cfg.make_override(path, &toolchain)?;
    if let Some(installed) = unchanged {
        info!(
            "{toolchain} remains unchanged on `{}`",
            installed.rustc_version().await
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn override_remove(
    cfg: &Cfg<'_>,
    path: Option<&Path>,
    nonexistent: bool,
) -> anyhow::Result<ExitCode> {
    let paths = if nonexistent {
        let list: Vec<_> = cfg.settings_file.with(|s| {
            Ok(s.overrides
                .keys()
                .filter_map(|k| {
                    let path = Path::new(k);
                    (!path.is_dir()).then(|| path.to_owned())
                })
                .collect())
        })?;
        if list.is_empty() {
            info!("no nonexistent paths detected");
        }
        list
    } else if let Some(path) = path {
        vec![path::absolute(cfg.current_dir.join(path))?]
    } else {
        vec![cfg.current_dir.clone()]
    };

    for p in &paths {
        if cfg.settings_file.with_mut(|s| Ok(s.remove_override(p)))? {
            info!("override toolchain for '{}' removed", p.display());
        } else {
            info!("no override toolchain for '{}'", p.display());
            if path.is_none() && !nonexistent {
                info!(
                    "you may use `--path <path>` option to remove override toolchain \
                     for a specific path"
                );
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn set_auto_self_update(
    cfg: &Cfg<'_>,
    auto_self_update_mode: SelfUpdateMode,
) -> anyhow::Result<ExitCode> {
    if cfg!(feature = "no-self-update") {
        let mut args = cfg.process.args_os();
        let arg0 = args.next().map(PathBuf::from);
        let arg0 = arg0
            .as_ref()
            .and_then(|a| a.to_str())
            .ok_or(CliError::NoExeName)?;
        warn!(
            "{} is built with the no-self-update feature: setting auto-self-update will not have any effect.",
            arg0
        );
    }
    cfg.set_auto_self_update(auto_self_update_mode)?;
    Ok(ExitCode::SUCCESS)
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum CompletionCommand {
    Rustup,
    Cargo,
}

impl ValueEnum for CompletionCommand {
    fn value_variants<'a>() -> &'a [Self] {
        &[Self::Rustup, Self::Cargo]
    }

    fn to_possible_value<'a>(&self) -> Option<PossibleValue> {
        Some(match self {
            Self::Rustup => PossibleValue::new("rustup"),
            Self::Cargo => PossibleValue::new("cargo"),
        })
    }
}

impl fmt::Display for CompletionCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.to_possible_value() {
            Some(v) => write!(f, "{}", v.get_name()),
            None => unreachable!(),
        }
    }
}

fn output_completion_script(
    shell: Shell,
    command: CompletionCommand,
    process: &Process,
) -> anyhow::Result<ExitCode> {
    match command {
        CompletionCommand::Rustup => {
            clap_complete::generate(
                shell,
                &mut Rustup::command(),
                "rustup",
                &mut process.stdout().lock(),
            );
        }
        CompletionCommand::Cargo => {
            if let Shell::Zsh = shell {
                writeln!(process.stdout().lock(), "#compdef cargo")?;
            }

            let script = match shell {
                Shell::Bash => "/etc/bash_completion.d/cargo",
                Shell::Zsh => "/share/zsh/site-functions/_cargo",
                _ => {
                    return Err(anyhow!(
                        "{command} does not currently support completions for {shell}"
                    ));
                }
            };

            writeln!(
                process.stdout().lock(),
                "if command -v rustc >/dev/null 2>&1; then\n\
                    \tsource \"$(rustc --print sysroot)\"{script}\n\
                 fi",
            )?;
        }
    }

    Ok(ExitCode::SUCCESS)
}

async fn display_version(cfg: &mut Cfg<'_>) -> anyhow::Result<()> {
    info!("this is the version for the rustup toolchain manager, not the rustc compiler");
    cfg.toolchain_override = cfg
        .process
        .args()
        .find_map(|arg| {
            arg.strip_prefix('+')
                .map(Override::<PartialToolchainNameOrPath>::from_str)
        })
        .transpose()?;

    match cfg.maybe_ensure_active_toolchain().await {
        Ok(Some((name, _))) => match Toolchain::new(cfg, name) {
            Ok(tc) => info!(
                "the currently active `rustc` version is `{}`",
                tc.rustc_version().await,
            ),
            Err(RustupError::ToolchainNotInstalled {
                name,
                is_active: true,
            }) => {
                info!("the active toolchain `{name}` is not installed");
            }
            Err(err) => report_error(
                &anyhow!(err).context("failed to display the current `rustc` version"),
                cfg.process,
            ),
        },
        Ok(None) => info!("no `rustc` is currently active"),
        Err(err) => report_error(
            &err.context("failed to display the current `rustc` version"),
            cfg.process,
        ),
    }

    Ok(())
}
