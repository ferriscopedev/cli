use crate::{cli::CredentialStore, config::config_dir, error::CliError};
use keyring::Entry;
use secrecy::{ExposeSecret, SecretString};
use std::path::PathBuf;

const SERVICE: &str = "dev.ferriscope.cli";

#[derive(Debug, Clone, Copy)]
pub enum CredentialSource {
    Environment,
    EnvironmentFile,
    Keyring,
    File,
}

impl CredentialSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Environment => "FERRISCOPE_API_KEY",
            Self::EnvironmentFile => "FERRISCOPE_API_KEY_FILE",
            Self::Keyring => "OS credential store",
            Self::File => "credential file",
        }
    }
}

pub struct Credential {
    pub secret: SecretString,
    pub source: CredentialSource,
}

pub fn validate_profile(profile: &str) -> Result<(), CliError> {
    if profile.is_empty()
        || profile.len() > 64
        || !profile
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
    {
        return Err(CliError::usage(
            "profile names may contain only ASCII letters, numbers, '-' and '_', with at most 64 characters",
        ));
    }
    Ok(())
}

pub fn resolve(profile: &str, api_url: &str) -> Result<Credential, CliError> {
    if let Some(value) = std::env::var_os("FERRISCOPE_API_KEY") {
        let value = value
            .into_string()
            .map_err(|_| CliError::Auth("FERRISCOPE_API_KEY is not valid UTF-8".to_string()))?;
        return Ok(Credential {
            secret: normalize_secret(&value)?,
            source: CredentialSource::Environment,
        });
    }
    if let Some(path) = std::env::var_os("FERRISCOPE_API_KEY_FILE") {
        let path = PathBuf::from(path);
        let value = std::fs::read_to_string(&path)
            .map_err(|error| CliError::Auth(format!("cannot read {}: {error}", path.display())))?;
        return Ok(Credential {
            secret: normalize_secret(&value)?,
            source: CredentialSource::EnvironmentFile,
        });
    }

    let keyring_error = match entry(profile, api_url)?.get_password() {
        Ok(value) => {
            return Ok(Credential {
                secret: normalize_secret(&value)?,
                source: CredentialSource::Keyring,
            })
        }
        Err(keyring::Error::NoEntry) => None,
        Err(error) => Some(error),
    };

    let path = credential_file(profile)?;
    match std::fs::read_to_string(&path) {
        Ok(value) => Ok(Credential {
            secret: normalize_secret(&value)?,
            source: CredentialSource::File,
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if let Some(error) = keyring_error {
                Err(CliError::Auth(format!(
                    "cannot access the OS credential store: {error}"
                )))
            } else {
                Err(CliError::Auth(format!(
                    "no API key found for profile '{profile}'; run 'ferriscope auth login' or set FERRISCOPE_API_KEY"
                )))
            }
        }
        Err(error) => Err(CliError::Auth(format!(
            "cannot read {}: {error}",
            path.display()
        ))),
    }
}

pub fn store(
    profile: &str,
    api_url: &str,
    value: &str,
    destination: CredentialStore,
) -> Result<CredentialSource, CliError> {
    let secret = normalize_secret(value)?;
    match destination {
        CredentialStore::Keyring => {
            entry(profile, api_url)?
                .set_password(secret.expose_secret())
                .map_err(|error| {
                    CliError::operational(format!(
                        "cannot store the key in the OS credential store: {error}; rerun with --store file to use an encrypted-filesystem credential file"
                    ))
                })?;
            Ok(CredentialSource::Keyring)
        }
        CredentialStore::File => {
            let path = credential_file(profile)?;
            let parent = path
                .parent()
                .ok_or_else(|| CliError::operational("credential path has no parent"))?;
            std::fs::create_dir_all(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
            }
            use std::io::Write;
            let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
            temporary.write_all(secret.expose_secret().as_bytes())?;
            temporary.flush()?;
            temporary
                .persist(&path)
                .map_err(|error| CliError::operational(error.error.to_string()))?;
            Ok(CredentialSource::File)
        }
    }
}

pub fn remove(profile: &str, api_url: &str) -> Result<(), CliError> {
    match entry(profile, api_url)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(error) => {
            return Err(CliError::operational(format!(
                "cannot remove the key from the OS credential store: {error}"
            )))
        }
    }
    let path = credential_file(profile)?;
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

pub fn redacted(secret: &SecretString) -> String {
    let value = secret.expose_secret();
    let suffix: String = value
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if value.starts_with("fsk_") {
        format!("fsk_…{suffix}")
    } else {
        format!("…{suffix}")
    }
}

fn normalize_secret(value: &str) -> Result<SecretString, CliError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(CliError::Auth("API key cannot be empty".to_string()));
    }
    if value.len() > 4096 || value.chars().any(char::is_whitespace) {
        return Err(CliError::Auth(
            "API key contains whitespace or is unexpectedly long".to_string(),
        ));
    }
    Ok(SecretString::new(value.to_string()))
}

fn entry(profile: &str, api_url: &str) -> Result<Entry, CliError> {
    Entry::new(SERVICE, &format!("{profile}:{api_url}")).map_err(|error| {
        CliError::operational(format!("cannot initialize credential storage: {error}"))
    })
}

fn credential_file(profile: &str) -> Result<PathBuf, CliError> {
    Ok(config_dir()?
        .join("credentials")
        .join(format!("{profile}.key")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_profile_names_and_redacts_keys() {
        for profile in ["production", "dev-1", "CI_test"] {
            assert!(validate_profile(profile).is_ok());
        }
        for profile in ["", "../secret", "a/b", "white space", "x", "💥"] {
            if profile == "x" {
                assert!(validate_profile(profile).is_ok());
            } else {
                assert!(validate_profile(profile).is_err(), "{profile}");
            }
        }
        let key = SecretString::new("fsk_0123456789abcdef".to_string());
        let display = redacted(&key);
        assert_eq!(display, "fsk_…cdef");
        assert!(!display.contains("0123456789"));
    }

    #[test]
    fn rejects_blank_or_whitespace_containing_keys() {
        for value in ["", "  \n", "two words", "key\nother"] {
            assert!(normalize_secret(value).is_err(), "{value:?}");
        }
        assert_eq!(
            normalize_secret(" fsk_valid \n").unwrap().expose_secret(),
            "fsk_valid"
        );
    }
}
