use crate::{cli::OutputFormat, error::CliError};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConfigFile {
    pub default_profile: Option<String>,
    #[serde(default)]
    pub profiles: BTreeMap<String, ProfileConfig>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProfileConfig {
    pub api_url: Option<String>,
    pub output: Option<OutputFormat>,
}

#[derive(Debug, Clone)]
pub struct LoadedConfig {
    path: PathBuf,
    file: ConfigFile,
}

impl LoadedConfig {
    pub fn load() -> Result<Self, CliError> {
        let path = config_path()?;
        let file = match std::fs::read_to_string(&path) {
            Ok(contents) => toml::from_str(&contents).map_err(|error| {
                CliError::operational(format!("cannot parse {}: {error}", path.display()))
            })?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => ConfigFile::default(),
            Err(error) => {
                return Err(CliError::operational(format!(
                    "cannot read {}: {error}",
                    path.display()
                )))
            }
        };
        Ok(Self { path, file })
    }

    pub fn default_profile(&self) -> &str {
        self.file.default_profile.as_deref().unwrap_or("production")
    }

    pub fn profile(&self, name: &str) -> Option<&ProfileConfig> {
        self.file.profiles.get(name)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn set_profile(&mut self, name: &str, api_url: String) {
        if self.file.default_profile.is_none() {
            self.file.default_profile = Some(name.to_string());
        }
        self.file
            .profiles
            .entry(name.to_string())
            .or_default()
            .api_url = Some(api_url);
    }

    pub fn save(&self) -> Result<(), CliError> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| CliError::operational("configuration path has no parent directory"))?;
        create_private_directory(parent)?;
        let contents = toml::to_string_pretty(&self.file).map_err(|error| {
            CliError::operational(format!("cannot encode configuration: {error}"))
        })?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        use std::io::Write;
        temporary.write_all(contents.as_bytes())?;
        temporary.flush()?;
        temporary
            .persist(&self.path)
            .map_err(|error| CliError::operational(error.error.to_string()))?;
        Ok(())
    }
}

pub fn config_dir() -> Result<PathBuf, CliError> {
    if let Some(directory) = std::env::var_os("FERRISCOPE_CONFIG_DIR") {
        if directory.is_empty() {
            return Err(CliError::usage("FERRISCOPE_CONFIG_DIR cannot be empty"));
        }
        return Ok(PathBuf::from(directory));
    }
    ProjectDirs::from("dev", "Ferriscope", "ferriscope")
        .map(|directories| directories.config_dir().to_path_buf())
        .ok_or_else(|| CliError::operational("cannot determine the user configuration directory"))
}

fn config_path() -> Result<PathBuf, CliError> {
    Ok(config_dir()?.join("config.toml"))
}

fn create_private_directory(path: &Path) -> Result<(), CliError> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
