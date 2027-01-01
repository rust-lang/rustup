#[cfg(windows)]
use std::fs;
use std::{
    collections::BTreeMap, convert::Infallible, env::consts::EXE_SUFFIX, ffi::OsStr, ops::Deref,
    process::Command,
};

#[cfg(windows)]
use anyhow::Context;
use anyhow::anyhow;
use platforms::Platform;
use tracing::debug;

use super::{
    Toolchain,
    names::{ToolchainName, ToolchainNameOrPath},
};
use crate::{
    RustupError, component_for_bin,
    config::{ActiveSource, Cfg, EnsureInstalled},
    dist::{
        ChannelToolchainName, DistOptions, PartialChannelToolchainName, TargetTuple,
        config::Config,
        download::DownloadCfg,
        manifest::{Component, ComponentStatus, Manifest, ManifestWithHash},
        manifestation::{Changes, Manifestation},
        prefix::InstallPrefix,
    },
    errors::{ComponentSuggestion, TargetSuggestion, UnknownComponentInfo, component_suggestion},
    install::InstallMethod,
    utils,
};

/// An official toolchain installed on the local disk
#[derive(Debug)]
#[repr(transparent)]
pub(crate) struct ChannelToolchain<'a> {
    pub(crate) toolchain: Toolchain<'a>,
}

impl<'a> ChannelToolchain<'a> {
    #[tracing::instrument(level = "trace", err(level = "trace"), skip_all)]
    pub(crate) async fn install(
        options: DistOptions<'a, '_>,
    ) -> anyhow::Result<EnsureInstalled<Self>> {
        let (cfg, toolchain) = (options.cfg, options.toolchain);
        let status = InstallMethod::Dist(options).install(None).await?;
        Ok(EnsureInstalled::new(
            Self::new(cfg, toolchain.clone())?,
            status,
        ))
    }

    pub(crate) async fn from_partial(
        toolchain: Option<(PartialChannelToolchainName, ActiveSource)>,
        cfg: &'a Cfg<'a>,
    ) -> anyhow::Result<Self> {
        Ok(Self::try_from(
            cfg.toolchain_from_partial(toolchain).await?.0,
        )?)
    }

    pub(crate) fn new(cfg: &'a Cfg<'a>, desc: ChannelToolchainName) -> Result<Self, RustupError> {
        Toolchain::new(cfg, desc.into()).map(|toolchain| Self { toolchain })
    }

    pub(crate) async fn add_components(
        &self,
        components: impl IntoIterator<Item = anyhow::Result<Component>>,
    ) -> anyhow::Result<()> {
        let desc = self.desc();
        let manifestation = self.get_manifestation()?;
        let manifest = self.get_manifest()?;

        let rust_pkg = manifest
            .packages
            .get("rust")
            .expect("manifest should contain a rust package");
        let targ_pkg = rust_pkg
            .targets
            .get(&desc.target)
            .expect("installed manifest should have a known target");

        let components = components.into_iter();
        let mut validated_components = Vec::with_capacity(components.size_hint().0);

        for component in components {
            let mut component = component?;
            if let Some(c) = manifest.rename_component(&component) {
                component = c;
            }

            if targ_pkg.components.contains(&component) {
                validated_components.push(component);
                continue;
            }

            let wildcard_component = component.wildcard();
            if targ_pkg.components.contains(&wildcard_component) {
                validated_components.push(wildcard_component);
                continue;
            }

            let config = manifestation.read_config()?.unwrap_or_default();

            if targ_pkg
                .components
                .iter()
                .any(|c| c.target() == component.target())
            {
                let suggestion = ComponentSuggestion::for_addition(
                    desc,
                    &component,
                    &config,
                    &manifest,
                    self.toolchain.cfg,
                );
                return Err(RustupError::UnknownComponents {
                    desc: desc.clone(),
                    components: vec![UnknownComponentInfo {
                        name: manifest.short_name(&component).to_string(),
                        description: manifest.description(&component),
                        suggestion,
                    }],
                }
                .into());
            }

            let suggestion = component_suggestion(desc, &component, &config, &manifest, false);
            let target = component.target.expect("component target should be known");
            if let Some(platform) = Platform::find(&target) {
                return Err(RustupError::UnavailableTarget {
                    desc: desc.clone(),
                    platform,
                }
                .into());
            }

            return Err(RustupError::UnknownTarget {
                desc: Box::new(desc.clone()),
                target,
                suggestion,
            }
            .into());
        }

        let changes = Changes {
            explicit_add_components: validated_components,
            remove_components: vec![],
        };

        let download_cfg = DownloadCfg::new(self.toolchain.cfg)?;
        manifestation
            .update(manifest, changes, false, &download_cfg, desc, false)
            .await?;

        Ok(())
    }

    pub(crate) fn components(&self) -> anyhow::Result<Vec<ComponentStatus>> {
        let manifestation = self.get_manifestation()?;
        let config = manifestation.read_config()?.unwrap_or_default();
        let manifest = self.get_manifest()?;
        manifest.query_components(self.desc(), &config)
    }

    /// Are all the components installed in this distribution
    pub(crate) fn components_exist(
        &self,
        components: &[&str],
        targets: &[&str],
    ) -> anyhow::Result<bool> {
        // Performance optimization: avoid loading the manifest (which can be expensive)
        // if there are no components/targets to check.
        if components.is_empty() && targets.is_empty() {
            return Ok(true);
        }

        let manifestation = self.get_manifestation()?;
        // The full manifest is slow to parse, so first try with only the parts we need.
        if let Ok(Some(config)) = manifestation.read_config()
            && let Some(path) = InstallPrefix::from(self.toolchain.path()).dist_manifest()
            && let Ok(text) = utils::read_file("installed manifest", &path)
        {
            match components_exist_fast(&text, &config, &self.desc().target, components, targets) {
                Some(true) => return Ok(true),
                // Confirm with the full manifest before reporting a missing component.
                Some(false) => {}
                None => debug!(
                    path = %path.display(),
                    "failed to parse renames and rust target table from manifest; falling back to full manifest parsing"
                ),
            }
        }

        let manifest = manifestation.load_manifest()?;
        let Some(manifest) = manifest else {
            // No manifest found. If this is a v1 install that's understandable
            // and we assume the components are all good, otherwise we need to
            // have a go at re-fetching the manifest to try again.
            return Ok(self.guess_v1_manifest());
        };

        let config = manifestation.read_config()?.unwrap_or_default();
        let statuses = manifest.query_components(self.desc(), &config)?;
        let installed = statuses
            .iter()
            .filter_map(|s| s.installed.then_some(&s.component));
        Ok(wanted_installed(
            installed,
            &manifest.reverse_renames,
            components,
            targets,
        ))
    }

    /// Create a command as a fallback for another toolchain. This is used
    /// to give custom toolchains access to cargo
    pub fn create_fallback_command<T: AsRef<OsStr>>(
        &self,
        binary: T,
        installed_primary: &Toolchain<'_>,
    ) -> Result<Command, anyhow::Error> {
        // With the hacks below this only works for cargo atm
        let binary = binary.as_ref();
        assert!(binary == "cargo" || binary == "cargo.exe");

        let src_file = self
            .toolchain
            .path()
            .join("bin")
            .join(format!("cargo{EXE_SUFFIX}"));

        // MAJOR HACKS: Copy cargo.exe to its own directory on windows before
        // running it. This is so that the fallback cargo, when it in turn runs
        // rustc.exe, will run the rustc.exe out of the PATH environment
        // variable, _not_ the rustc.exe sitting in the same directory as the
        // fallback. See the `fallback_cargo_calls_correct_rustc` test case and
        // PR 812.
        //
        // On Windows, spawning a process will search the running application's
        // directory for the exe to spawn before searching PATH, and we don't want
        // it to do that, because cargo's directory contains the _wrong_ rustc. See
        // the documentation for the lpCommandLine argument of CreateProcess.
        #[cfg(windows)]
        let exe_path = {
            let fallback_dir = self.toolchain.cfg.rustup_dir.join("fallback");
            fs::create_dir_all(&fallback_dir)
                .context("unable to create dir to hold fallback exe")?;
            let fallback_file = fallback_dir.join("cargo.exe");
            if fallback_file.exists() {
                fs::remove_file(&fallback_file).context("unable to unlink old fallback exe")?;
            }
            fs::hard_link(src_file, &fallback_file).context("unable to hard link fallback exe")?;
            fallback_file
        };
        #[cfg(not(windows))]
        let exe_path = src_file;

        let mut cmd = Command::new(exe_path);
        installed_primary.set_env(&mut cmd); // set up the environment to match rustc, not cargo
        cmd.env("RUSTUP_TOOLCHAIN", installed_primary.name().to_string());
        Ok(cmd)
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub(crate) fn get_manifestation(&self) -> anyhow::Result<Manifestation> {
        let prefix = InstallPrefix::from(self.toolchain.path());
        Manifestation::open(prefix, self.desc().target.clone())
    }

    /// Get the manifest associated with this distribution
    #[tracing::instrument(level = "trace", skip_all)]
    pub(crate) fn get_manifest(&self) -> anyhow::Result<Manifest> {
        self.get_manifestation()?
            .load_manifest()
            .transpose()
            .unwrap_or_else(|| {
                let desc = self.desc();
                match self.guess_v1_manifest() {
                    true => Err(RustupError::ComponentsUnsupportedV1(desc.to_string()).into()),
                    false => Err(RustupError::MissingManifest(desc.clone()).into()),
                }
            })
    }

    /// Guess whether this is a V1 or V2 manifest distribution.
    pub(crate) fn guess_v1_manifest(&self) -> bool {
        InstallPrefix::from(self.toolchain.path().to_owned()).guess_v1_manifest()
    }

    pub fn recursion_error(&self, binary_lossy: String) -> Result<Infallible, anyhow::Error> {
        let desc = self.desc();
        let prefix = InstallPrefix::from(self.toolchain.path());
        let manifestation = Manifestation::open(prefix, desc.target.clone())?;
        let manifest = self.get_manifest()?;
        let config = manifestation.read_config()?.unwrap_or_default();
        let component_statuses = manifest.query_components(desc, &config)?;
        if let Some(component_name) = component_for_bin(&binary_lossy) {
            let component_status = component_statuses
                .iter()
                .find(|cs| manifest.short_name(&cs.component) == component_name)
                .ok_or_else(|| anyhow!("component {component_name} should be in the manifest"))?;
            let short_name = manifest.short_name(&component_status.component);
            if !component_status.available {
                Err(anyhow!(
                    "the '{short_name}' component which provides the command '{binary_lossy}' is not available for the '{desc}' toolchain"
                ))
            } else if component_status.installed {
                Err(anyhow!(
                    "the '{binary_lossy}' binary, normally provided by the '{short_name}' component, is not applicable to the '{desc}' toolchain"
                ))
            } else {
                // available, not installed, recommend installation
                let selector = match self.toolchain.cfg.get_default()? {
                    Some(ToolchainName::Channel(n)) if &n == desc => String::new(),
                    _ => format!("--toolchain {} ", self.toolchain.name()),
                };
                Err(anyhow!(
                    "'{binary_lossy}' is not installed for the toolchain '{desc}'.\nhelp: run `rustup component add {selector}{component_name}` to install it"
                ))
            }
        } else {
            // Unknown binary - no component to recommend
            Err(anyhow!(
                "Unknown binary '{binary_lossy}' in official toolchain '{desc}'."
            ))
        }
    }

    pub(crate) async fn remove_components(
        &self,
        components: impl IntoIterator<Item = anyhow::Result<Component>>,
    ) -> anyhow::Result<()> {
        let desc = self.desc();
        let manifestation = self.get_manifestation()?;
        let config = manifestation.read_config()?.unwrap_or_default();
        let manifest = self.get_manifest()?;

        let components = components.into_iter();
        let mut renamed_components = Vec::with_capacity(components.size_hint().0);
        let mut unknown_components = vec![];
        for component in components {
            let mut component = component?;
            if let Some(renamed) = manifest.rename_component(&component) {
                component = renamed;
            }
            if config.components.contains(&component) {
                renamed_components.push(component);
                continue;
            }

            let wildcard_component = component.wildcard();
            if config.components.contains(&wildcard_component) {
                renamed_components.push(wildcard_component);
                continue;
            }

            // Check if the target is installed.
            if let Some(target) = component.target.as_ref()
                && !config
                    .components
                    .iter()
                    .any(|c| c.target() == target.deref())
            {
                let suggestion = TargetSuggestion::from_target(
                    desc,
                    target,
                    &component,
                    &config,
                    &manifest,
                    self.toolchain.cfg,
                );
                return Err(RustupError::TargetNotInstalled {
                    desc: Box::new(desc.clone()),
                    target: target.clone(),
                    suggestion,
                }
                .into());
            }

            let suggestion = ComponentSuggestion::for_removal(
                desc,
                &component,
                &config,
                &manifest,
                self.toolchain.cfg,
            );

            unknown_components.push(UnknownComponentInfo {
                name: manifest.short_name(&component).to_string(),
                description: manifest.description(&component),
                suggestion,
            });
        }

        let changes = Changes {
            explicit_add_components: vec![],
            remove_components: renamed_components,
        };

        let download_cfg = DownloadCfg::new(self.toolchain.cfg)?;
        manifestation
            .update(manifest, changes, false, &download_cfg, desc, false)
            .await?;

        if !unknown_components.is_empty() {
            return Err(RustupError::UnknownComponents {
                desc: self.desc().clone(),
                components: unknown_components,
            }
            .into());
        }

        Ok(())
    }

    pub async fn fetch_dist_manifest(&self) -> anyhow::Result<Option<ManifestWithHash>> {
        let desc = self.desc();
        let prefix = InstallPrefix::from(self.toolchain.path());
        let update_hash = if prefix.dist_manifest().is_some() {
            Some(self.toolchain.cfg.get_hash_file(desc, false)?)
        } else {
            None
        };
        DownloadCfg::new(self.toolchain.cfg)?
            .dl_v2_manifest(update_hash.as_deref(), desc, self.toolchain.cfg)
            .await
    }

    pub fn show_version(&self) -> anyhow::Result<Option<String>> {
        match self.get_manifestation()?.load_manifest()? {
            Some(manifest) => Ok(Some(manifest.get_rust_version()?.to_string())),
            None => Ok(None),
        }
    }

    pub(crate) fn desc(&self) -> &ChannelToolchainName {
        match self.toolchain.name() {
            ToolchainNameOrPath::Named(ToolchainName::Channel(name)) => name,
            // TODO: `self.toolchain` is in principle ensured to have a `ChannelToolchainName` since
            // it has been constructed as such in `Self::new()`, so this case should be unreachable.
            // However, this may not be clear to the outside caller, so further cleanup is needed to
            // make sure `Self` cannot be constructed with (or mutated to have) a non-channel name.
            // For example, this should be possible with the following feature when it lands:
            // <https://rust-lang.github.io/rfcs/3323-restrictions.html#mut-restricted-fields>
            _ => unreachable!("ChannelToolchain should always have a ChannelToolchainName"),
        }
    }
}

/// Like [`ChannelToolchain::components_exist()`], but parses only part of the manifest `text`.
///
/// Returns `None` if those parts cannot be parsed. `Some(true)` means all wanted components are
/// installed; the rest of the manifest is not checked for errors.
#[tracing::instrument(level = "trace", skip_all)]
fn components_exist_fast(
    text: &str,
    config: &Config,
    target: &TargetTuple,
    components: &[&str],
    targets: &[&str],
) -> Option<bool> {
    let (reverse_renames, all) = Manifest::parse_components_subset(text, target)?;
    let installed = all
        .iter()
        .filter(|c| c.contained_within(&config.components));
    Some(wanted_installed(
        installed,
        &reverse_renames,
        components,
        targets,
    ))
}

/// Returns whether all wanted `components` and `targets` are among the `installed` components.
fn wanted_installed<'a>(
    installed: impl Iterator<Item = &'a Component> + Clone,
    reverse_renames: &BTreeMap<String, String>,
    components: &[&str],
    targets: &[&str],
) -> bool {
    let wanted_components = components.iter().all(|&name| {
        installed.clone().any(|c| {
            let target = c.target.as_deref();
            // The name before renaming, as in `Manifest::short_name()`
            reverse_renames
                .get(&c.pkg)
                .is_some_and(|short_name| is_named(name, short_name, target))
                || is_named(name, &c.pkg, target)
        })
    });
    let wanted_targets = targets
        .iter()
        .all(|name| installed.clone().any(|c| c.is_std() && c.target() == *name));
    wanted_components && wanted_targets
}

/// Returns whether `name` is `pkg` or `<pkg>-<target>`.
fn is_named(name: &str, pkg: &str, target: Option<&str>) -> bool {
    let suffix = name
        .strip_prefix(pkg)
        .and_then(|rest| rest.strip_prefix('-'));
    name == pkg || suffix.is_some_and(|suffix| Some(suffix) == target)
}

impl<'a> TryFrom<Toolchain<'a>> for ChannelToolchain<'a> {
    type Error = RustupError;

    fn try_from(toolchain: Toolchain<'a>) -> Result<Self, Self::Error> {
        match toolchain.name() {
            ToolchainNameOrPath::Named(ToolchainName::Channel(_)) => Ok(Self { toolchain }),
            n => Err(RustupError::ComponentsUnsupported(n.to_string())),
        }
    }
}

impl<'a> From<ChannelToolchain<'a>> for Toolchain<'a> {
    fn from(value: ChannelToolchain<'a>) -> Self {
        value.toolchain
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, fs};

    use super::*;
    use crate::{
        dist::{manifest::Renamed, manifestation::CONFIG_FILE, prefix::DIST_MANIFEST},
        process::TestProcess,
    };

    static EXAMPLE: &str = include_str!("../dist/manifest/tests/channel-rust-nightly-example.toml");
    const HOST: &str = "x86_64-unknown-linux-gnu";

    #[test]
    fn fast_check_agrees_with_full_check() {
        // The example manifest with `rls` renamed to an installed `rls-preview`
        let mut manifest = Manifest::parse(EXAMPLE).unwrap();
        let docs = manifest.packages["rust-docs"].clone();
        manifest.packages.insert("rls-preview".to_owned(), docs);
        let to = "rls-preview".to_owned();
        manifest.renames.insert("rls".to_owned(), Renamed { to });
        let rust = manifest.packages.get_mut("rust").unwrap();
        let rust_host = rust.targets.get_mut(&TargetTuple::new(HOST)).unwrap();
        rust_host.components.push(component("rls-preview"));
        let text = manifest.stringify().unwrap();

        // The same manifest, but with a multi-line string that makes the fast check give up
        let slow_text = format!(
            r#"x = """
"""
{text}"#
        );
        // The same manifest, but with the `rls` rename inline, where the fast check misses it
        let inline_rename = text.replace(
            r#"[renames.rls]
to = "rls-preview"
"#,
            "",
        );
        let inline_rename = format!(
            r#"renames = {{ rls = {{ to = "rls-preview" }} }}
{inline_rename}"#
        );
        for other in [&slow_text, &inline_rename] {
            assert_eq!(
                Manifest::parse(other).unwrap(),
                Manifest::parse(&text).unwrap()
            );
        }

        let config = config(&["rustc", "rust-std", "rls-preview", "removed"]);
        assert_eq!(fast_check(&slow_text, &config, &["rustc"], &[]), None);
        #[rustfmt::skip]
        let cases: &[(&[&str], &[&str], bool)] = &[
            (&["rustc"], &[], true),
            (&["rustc-x86_64-unknown-linux-gnu"], &[], true),
            (&["rls", "rls-preview", "rls-x86_64-unknown-linux-gnu"], &[HOST], true),
            (&[], &["x86_64-unknown-linux-musl"], false),
            (&["cargo"], &[], false),
            (&["removed"], &[], false),
        ];
        for &(components, targets, expected) in cases {
            let fast = fast_check(&text, &config, components, targets);
            assert_eq!(fast, Some(expected), "{components:?}");
        }
        for text in [&text, &slow_text, &inline_rename] {
            with_toolchain(text, &config, |toolchain| {
                for &(components, targets, expected) in cases {
                    let exist = toolchain.components_exist(components, targets).unwrap();
                    assert_eq!(exist, expected, "{components:?}\n{text}");
                }
            });
        }
    }

    /// Calls `f` with an installed nightly toolchain that has the manifest `text` and `config`.
    fn with_toolchain(text: &str, config: &Config, f: impl FnOnce(&ChannelToolchain<'_>)) {
        let rustup_home = tempfile::tempdir().unwrap();
        let home = rustup_home.path();
        let desc: ChannelToolchainName = format!("nightly-{HOST}").parse().unwrap();
        let rustlib = home.join(format!("toolchains/{desc}/lib/rustlib"));
        fs::create_dir_all(&rustlib).unwrap();
        fs::write(rustlib.join(DIST_MANIFEST), text).unwrap();
        let config = config.stringify().unwrap();
        fs::write(rustlib.join(CONFIG_FILE), config).unwrap();

        let settings = home.join("missing-settings.toml");
        let vars = HashMap::from([
            ("RUSTUP_HOME".to_owned(), home.display().to_string()),
            (
                "RUSTUP_OVERRIDE_UNIX_FALLBACK_SETTINGS".to_owned(),
                settings.display().to_string(),
            ),
        ]);
        let process = TestProcess::new(home, &["rustup"], vars, "").process;
        let cfg = Cfg::from_env(home.to_owned(), true, false, &process).unwrap();
        f(&ChannelToolchain::new(&cfg, desc).unwrap());
    }

    #[test]
    fn fast_check_falls_back_on_unusual_layouts() {
        let layouts = [
            EXAMPLE.replace("x86_64-unknown-linux-gnu]", "i686-pc-windows-msvc]"),
            EXAMPLE.replace(r#"pkg = "rustc""#, "pkg = "),
        ];
        let config = config(&["rustc"]);
        assert_eq!(fast_check(EXAMPLE, &config, &["rustc"], &[]), Some(true));
        for text in &layouts {
            assert_eq!(fast_check(text, &config, &["rustc"], &[]), None, "{text}");
        }
    }

    #[test]
    fn fast_check_ignores_headers_in_multi_line_strings() {
        let string = format!(
            r#"x = """
[pkg.rust.target.{HOST}]
available = true
[[pkg.rust.target.{HOST}.components]]
pkg = "cargo"
target = "{HOST}"
[pkg.rustc]
"""
[pkg.rust]"#
        );
        // Without `cargo` in the real table, the full check answers `false`.
        let text = EXAMPLE
            .replace(r#"pkg = "cargo""#, r#"pkg = "rust-docs""#)
            .replacen("[pkg.rust]", &string, 1);
        let config = config(&["cargo"]);
        assert_ne!(fast_check(&text, &config, &["cargo"], &[]), Some(true));
    }

    fn fast_check(
        text: &str,
        config: &Config,
        components: &[&str],
        targets: &[&str],
    ) -> Option<bool> {
        components_exist_fast(text, config, &TargetTuple::new(HOST), components, targets)
    }

    fn config(pkgs: &[&str]) -> Config {
        let components = pkgs.iter().map(|pkg| component(pkg)).collect();
        Config {
            components,
            ..Config::default()
        }
    }

    fn component(pkg: &str) -> Component {
        Component::new(pkg.to_owned(), Some(TargetTuple::new(HOST)), false)
    }
}
