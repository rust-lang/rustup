use std::{
    cell::RefCell,
    collections::BTreeMap,
    fmt,
    path::{Path, PathBuf},
    str::FromStr,
};

use anyhow::{Context, bail};
use same_file::Handle;
use serde::{Deserialize, Serialize};

use crate::{
    cli::self_update::SelfUpdateMode,
    dist::{DEFAULT_DIST_SERVER, Profile, Switch},
    errors::RustupError,
    utils::{self, LockedFile},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettingsFile {
    pub(crate) path: PathBuf,
    cache: RefCell<Option<Settings>>,
}

impl SettingsFile {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            cache: RefCell::new(None),
        }
    }

    fn read_settings(&self) -> anyhow::Result<()> {
        let b = self.cache.borrow();
        if b.is_none() {
            drop(b);
            *self.cache.borrow_mut() = Some(if utils::is_file(&self.path) {
                self.parse(&utils::read_locked_file("settings", &self.path)?)?
            } else {
                Settings::default()
            });
        }
        Ok(())
    }

    pub(crate) fn with<T, F: FnOnce(&Settings) -> anyhow::Result<T>>(
        &self,
        f: F,
    ) -> anyhow::Result<T> {
        self.read_settings()?;

        // Settings can no longer be None so it's OK to unwrap
        f(self.cache.borrow().as_ref().unwrap())
    }

    /// Changes the settings with `f` and saves them.
    ///
    /// `f` is applied twice: to the settings in the file, and to the copy of them that this process
    /// has read earlier.
    ///
    /// The file stays locked from before it is read until after it is written, and the change is
    /// made to what it contains at that point. A change that another process has made since this
    /// one last read the file is therefore kept.
    ///
    /// This process does not pick up such a change itself. Its copy only gets the change that it
    /// makes here, so that every other setting stays as a command first read it for the whole of
    /// its run.
    ///
    /// `f` must not read the settings file itself, since it would wait for that lock forever.
    pub(crate) fn with_mut<T, F: Fn(&mut Settings) -> anyhow::Result<T>>(
        &self,
        f: F,
    ) -> anyhow::Result<T> {
        let mut file = LockedFile::open("settings", self.path.clone())?;
        let mut settings = self.parse(&file.read()?)?;
        let result = f(&mut settings)?;
        file.write(&settings.stringify()?)?;

        let mut cache = self.cache.borrow_mut();
        match cache.as_mut() {
            Some(cached) => {
                f(cached)?;
            }
            // This process has not read the settings yet, so this is its first look at them.
            None => *cache = Some(settings),
        }
        Ok(result)
    }

    /// Parses the contents of the settings file, taking an empty file for the default settings.
    ///
    /// The file is created or truncated before the settings are written to it, so a write that
    /// fails or is interrupted leaves it empty.
    fn parse(&self, content: &str) -> anyhow::Result<Settings> {
        if content.is_empty() {
            return Ok(Settings::default());
        }

        Settings::parse(content).with_context(|| RustupError::ParsingFile {
            name: "settings",
            path: self.path.clone(),
        })
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Settings {
    pub version: MetadataVersion,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(alias = "default_host_triple")]
    pub default_host_tuple: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_toolchain: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pgp_keys: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_self_update: Option<SelfUpdateMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_install: Option<Switch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_hint: Option<Switch>,
    /// Per-server configuration, keyed by the server URL's [`url::Url::host_str`]
    /// (matched case-insensitively).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub servers: BTreeMap<String, ServerConfig>,
}

impl Settings {
    pub(crate) fn remove_override(&mut self, path: &Path) -> bool {
        let mut removed = self.overrides.remove(&path.display().to_string()).is_some();
        // The directory may also be stored under other paths that lead to it.
        if let Ok(dir) = Handle::from_path(path) {
            let count = self.overrides.len();
            self.overrides.retain(|stored, _| !leads_to(stored, &dir));
            removed |= self.overrides.len() < count;
        }
        removed
    }

    pub(crate) fn add_override(&mut self, path: &Path, toolchain: String) {
        let key = path.display().to_string();
        // Drop every entry stored for this directory under any path, so that
        // the one inserted below under `key` is its only override.
        if let Ok(dir) = Handle::from_path(path) {
            self.overrides.retain(|stored, _| !leads_to(stored, &dir));
        }
        self.overrides.insert(key, toolchain);
    }

    /// Finds the override for `path` by directory identity.
    pub(crate) fn override_for_dir(&self, path: &Path) -> Option<&str> {
        if self.overrides.is_empty() {
            return None;
        }

        let dir = Handle::from_path(path).ok()?;
        // Keep only the queried directory and one override open at a time.
        self.overrides.iter().find_map(|(path, toolchain)| {
            Handle::from_path(path)
                .is_ok_and(|other| other == dir)
                .then_some(toolchain.as_str())
        })
    }

    pub(crate) fn parse(data: &str) -> anyhow::Result<Self> {
        let settings: Self = toml::from_str(data).context("error parsing settings")?;
        let default = utils::parse_url(DEFAULT_DIST_SERVER)?;
        if let Some(host) = default.host_str()
            && settings
                .servers
                .keys()
                .any(|key| key.eq_ignore_ascii_case(host))
        {
            bail!("custom server configuration is not allowed for `{host}`");
        }
        Ok(settings)
    }

    fn stringify(&self) -> anyhow::Result<String> {
        Ok(toml::to_string(self)?)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ServerConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authorization: Option<ServerAuthorization>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ServerAuthorization {
    /// Environment variable holding the full `Authorization` header value.
    pub env: String,
}

/// Whether `path` leads to the directory behind `dir`.
fn leads_to(path: &str, dir: &Handle) -> bool {
    Handle::from_path(path).is_ok_and(|other| other == *dir)
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum MetadataVersion {
    #[serde(rename = "2")]
    V2,
    #[serde(rename = "12")]
    #[default]
    V12,
}

impl MetadataVersion {
    fn as_str(&self) -> &'static str {
        match self {
            Self::V2 => "2",
            Self::V12 => "12",
        }
    }
}

impl FromStr for MetadataVersion {
    type Err = RustupError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "2" => Ok(Self::V2),
            "12" => Ok(Self::V12),
            _ => Err(RustupError::UnknownMetadataVersion(s.to_owned())),
        }
    }
}

impl fmt::Display for MetadataVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn serialize_default() {
        let settings = Settings::default();
        let toml = settings.stringify().unwrap();
        assert_eq!(
            toml,
            r#"version = "12"

[overrides]
"#
        );
    }

    #[test]
    fn deserialize_default() {
        let toml = r#"version = "12""#;
        let settings = Settings::parse(toml).unwrap();
        assert_eq!(settings.version, MetadataVersion::V12);
    }

    #[test]
    fn serialize_basic() {
        let settings = Settings {
            version: MetadataVersion::V12,
            default_toolchain: Some("stable-aarch64-apple-darwin".to_owned()),
            profile: Some(Profile::Default),
            ..Default::default()
        };

        let toml = settings.stringify().unwrap();
        assert_eq!(toml, BASIC);
    }

    #[test]
    fn deserialize_basic() {
        let settings = Settings::parse(BASIC).unwrap();
        assert_eq!(settings.version, MetadataVersion::V12);
        assert_eq!(
            settings.default_toolchain,
            Some("stable-aarch64-apple-darwin".to_owned())
        );
        assert_eq!(settings.profile, Some(Profile::Default));
    }

    const BASIC: &str = r#"version = "12"
default_toolchain = "stable-aarch64-apple-darwin"
profile = "default"

[overrides]
"#;

    #[test]
    fn deserialize_default_host_triple() {
        let raw = r#"version = "12"
default_host_triple = "stable-aarch64-apple-darwin"
"#;
        let settings = Settings::parse(raw).unwrap();
        assert_eq!(
            settings.default_host_tuple,
            Some("stable-aarch64-apple-darwin".to_owned())
        );
    }

    #[test]
    fn deserialize_default_host_tuple() {
        let raw = r#"version = "12"
default_host_tuple = "stable-aarch64-apple-darwin"
"#;
        let settings = Settings::parse(raw).unwrap();
        assert_eq!(
            settings.default_host_tuple,
            Some("stable-aarch64-apple-darwin".to_owned())
        );
    }

    /// A process that changes the settings keeps a change that another process has made since it
    /// last read them, but does not pick that change up itself.
    #[test]
    fn with_mut_after_change_by_another_process() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.toml");

        // Each `SettingsFile` stands for a process that has read the settings already.
        let ours = SettingsFile::new(path.clone());
        let theirs = SettingsFile::new(path.clone());
        ours.with(|_| Ok(()))?;
        theirs.with(|_| Ok(()))?;

        theirs.with_mut(|s| {
            s.profile = Some(Profile::Minimal);
            Ok(())
        })?;
        ours.with_mut(|s| {
            s.default_toolchain = Some("stable".to_owned());
            Ok(())
        })?;

        SettingsFile::new(path).with(|s| {
            assert_eq!(s.profile, Some(Profile::Minimal));
            assert_eq!(s.default_toolchain.as_deref(), Some("stable"));
            Ok(())
        })?;
        ours.with(|s| {
            assert_eq!(s.profile, None);
            assert_eq!(s.default_toolchain.as_deref(), Some("stable"));
            Ok(())
        })
    }

    /// An empty settings file, as a write that fails or is interrupted leaves behind, stands for
    /// the default settings.
    #[test]
    fn read_empty_file() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("settings.toml");
        fs::write(&path, "")?;

        SettingsFile::new(path).with(|s| {
            assert_eq!(s, &Settings::default());
            Ok(())
        })
    }

    #[test]
    fn servers_reject_default_dist_host() {
        let raw = "version = \"12\"\n[servers.\"Static.Rust-Lang.org\"]\n";
        let err = Settings::parse(raw).unwrap_err();
        assert!(format!("{err:#}").contains("not allowed"), "{err:#}");
    }
}
