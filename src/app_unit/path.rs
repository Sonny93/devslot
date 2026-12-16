//! The `PATH` of an app: never the one of the process that ran `ds up`, so the
//! tool versions do not depend on who launched the app.

use std::path::{Path, PathBuf};

const MISE_DATA_VARIABLE: &str = "MISE_DATA_DIR";
const MISE_SHIMS: &str = ".local/share/mise/shims";
const MISE_SHIMS_IN_DATA_DIRECTORY: &str = "shims";
const ASDF_SHIMS: &str = ".asdf/shims";
const LOCAL_BIN: &str = ".local/bin";
const SEPARATOR: char = ':';

/// Where the `PATH` of an app comes from.
pub struct PathSources<'a> {
    /// `[app] path` of the global config: replaces the default when set.
    pub configured: Option<&'a [PathBuf]>,
    /// The home folder of the user.
    pub home: Option<&'a Path>,
    /// `$MISE_DATA_DIR`, when set.
    pub mise_data_directory: Option<&'a Path>,
    /// The `PATH` of the systemd user manager, when it could be read.
    pub manager_path: Option<&'a str>,
}

impl PathSources<'_> {
    /// The `PATH` value: the configured folders, or the default (existing
    /// shim folders of mise then asdf, `~/.local/bin`, then the `PATH` of the
    /// systemd user manager), without duplicates.
    pub fn resolve(&self, exists: impl Fn(&Path) -> bool) -> String {
        let folders = match self.configured {
            Some(configured) => configured.to_vec(),
            None => self.default_folders(&exists),
        };
        join_without_duplicates(folders)
    }

    fn default_folders(&self, exists: &impl Fn(&Path) -> bool) -> Vec<PathBuf> {
        let mut folders = Vec::new();
        let shims = self
            .shim_folders()
            .into_iter()
            .filter(|folder| exists(folder));
        folders.extend(shims);
        if let Some(home) = self.home {
            folders.push(home.join(LOCAL_BIN));
        }
        let manager = self.manager_path.unwrap_or_default();
        folders.extend(
            manager
                .split(SEPARATOR)
                .filter(|folder| !folder.is_empty())
                .map(PathBuf::from),
        );
        folders
    }

    fn shim_folders(&self) -> Vec<PathBuf> {
        let mise = self.mise_data_directory.map_or_else(
            || self.home.map(|home| home.join(MISE_SHIMS)),
            |directory| Some(directory.join(MISE_SHIMS_IN_DATA_DIRECTORY)),
        );
        let asdf = self.home.map(|home| home.join(ASDF_SHIMS));
        mise.into_iter().chain(asdf).collect()
    }
}

fn join_without_duplicates(folders: Vec<PathBuf>) -> String {
    let mut seen: Vec<PathBuf> = Vec::new();
    for folder in folders {
        if !seen.contains(&folder) {
            seen.push(folder);
        }
    }
    seen.iter()
        .map(|folder| folder.to_string_lossy())
        .collect::<Vec<_>>()
        .join(&SEPARATOR.to_string())
}

/// `$MISE_DATA_DIR` when it is set and absolute.
pub fn mise_data_directory_from_environment() -> Option<PathBuf> {
    std::env::var_os(MISE_DATA_VARIABLE)
        .map(PathBuf::from)
        .filter(|directory| directory.is_absolute())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources<'a>(
        configured: Option<&'a [PathBuf]>,
        mise_data_directory: Option<&'a Path>,
        manager_path: Option<&'a str>,
    ) -> PathSources<'a> {
        PathSources {
            configured,
            home: Some(Path::new("/home/me")),
            mise_data_directory,
            manager_path,
        }
    }

    #[test]
    fn should_put_the_existing_mise_shims_first_then_local_bin_then_the_manager_path() {
        let path = sources(None, None, Some("/usr/local/bin:/usr/bin"))
            .resolve(|folder| folder == Path::new("/home/me/.local/share/mise/shims"));

        assert_eq!(
            path,
            "/home/me/.local/share/mise/shims:/home/me/.local/bin:/usr/local/bin:/usr/bin"
        );
    }

    #[test]
    fn should_use_the_mise_data_directory_when_it_is_set() {
        let data = Path::new("/data/mise");

        let path = sources(None, Some(data), None).resolve(|_| true);

        assert!(path.starts_with("/data/mise/shims:"));
    }

    #[test]
    fn should_skip_the_shim_folders_that_do_not_exist() {
        let path = sources(None, None, Some("/usr/bin")).resolve(|_| false);

        assert_eq!(path, "/home/me/.local/bin:/usr/bin");
    }

    #[test]
    fn should_use_only_the_configured_folders_when_the_config_sets_them() {
        let configured = [PathBuf::from("/opt/bin"), PathBuf::from("/usr/bin")];

        let path = sources(Some(&configured), None, Some("/other")).resolve(|_| true);

        assert_eq!(path, "/opt/bin:/usr/bin");
    }

    #[test]
    fn should_not_repeat_a_folder() {
        let path = sources(None, None, Some("/home/me/.local/bin:/usr/bin")).resolve(|_| false);

        assert_eq!(path, "/home/me/.local/bin:/usr/bin");
    }
}
