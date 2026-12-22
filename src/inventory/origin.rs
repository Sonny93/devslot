//! Which repository a clone copies, from the `origin` of its git config. The
//! address may hold a token: it is only compared, and never leaves this module.

use std::path::Path;

use url::Url;

use super::files::read_small_file;

const CONFIG_FILE: &str = "config";
const MAX_CONFIG_BYTES: u64 = 64 * 1024;
const ORIGIN_SECTION: &str = "remote \"origin\"";
const URL_KEY: &str = "url";
const BARE_SUFFIX: &str = ".git";
const SSH_PORT: u16 = 22;

/// The same value for every address of one repository. It is deliberately
/// neither printable nor serializable.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct OriginKey(String);

/// The origin of the repository kept in `common_directory`.
pub(super) fn origin_of(common_directory: &Path) -> Option<OriginKey> {
    let config = read_small_file(&common_directory.join(CONFIG_FILE), MAX_CONFIG_BYTES)?;
    origin_address(&config).map(key_of)
}

fn origin_address(config: &str) -> Option<&str> {
    let mut is_in_origin = false;
    for line in config.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            is_in_origin = is_origin_header(header);
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if is_in_origin && key.trim().eq_ignore_ascii_case(URL_KEY) {
            return Some(value.trim().trim_matches('"')).filter(|value| !value.is_empty());
        }
    }
    None
}

fn is_origin_header(header: &str) -> bool {
    let Some((name, _)) = header.split_once(']') else {
        return false;
    };
    let Some((section, subsection)) = ORIGIN_SECTION.split_once(' ') else {
        return false;
    };
    name.split_once(char::is_whitespace)
        .is_some_and(|(first, rest)| {
            first.eq_ignore_ascii_case(section) && rest.trim() == subsection
        })
}

/// The host and path of `address`, so that the ssh and https addresses of one
/// repository compare equal. A local path is compared as written.
fn key_of(address: &str) -> OriginKey {
    let (host, path) = split_url(address)
        .or_else(|| split_scp(address))
        .unwrap_or_else(|| (String::new(), address.to_owned()));
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(BARE_SUFFIX).unwrap_or(path);
    OriginKey(format!("{host}\n{}", path.trim_start_matches('/')))
}

fn split_url(address: &str) -> Option<(String, String)> {
    if !address.contains("://") {
        return None;
    }
    let url = Url::parse(address).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let is_default_ssh_port = url.scheme() == "ssh" && url.port() == Some(SSH_PORT);
    let host = match url.port() {
        Some(port) if !is_default_ssh_port => format!("{host}:{port}"),
        _ => host,
    };
    Some((host, url.path().to_owned()))
}

/// `user@host:path`, the short form of an ssh address.
fn split_scp(address: &str) -> Option<(String, String)> {
    let (authority, path) = address.split_once(':')?;
    if authority.contains('/') || path.starts_with("//") {
        return None;
    }
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    Some((host.to_ascii_lowercase(), path.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_from(config: &str) -> Option<OriginKey> {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join(CONFIG_FILE), config).unwrap();
        origin_of(folder.path())
    }

    fn origin_config(address: &str) -> String {
        format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {address}\n")
    }

    #[test]
    fn should_give_one_key_to_the_ssh_and_https_addresses_of_a_repository() {
        let addresses = [
            "git@github.com:Sonny93/devslot.git",
            "ssh://git@GitHub.com/Sonny93/devslot.git",
            "ssh://git@github.com:22/Sonny93/devslot",
            "https://github.com/Sonny93/devslot",
            "https://user:secret@github.com/Sonny93/devslot.git/",
        ];
        let expected = key_from(&origin_config(addresses[0]));

        for address in addresses {
            assert!(key_from(&origin_config(address)) == expected, "{address}");
        }
    }

    #[test]
    fn should_give_different_keys_to_different_repositories() {
        let first = key_from(&origin_config("git@github.com:a/devslot.git"));

        for address in [
            "git@github.com:b/devslot.git",
            "git@gitlab.com:a/devslot.git",
            "https://github.com:8443/a/devslot.git",
            "/srv/a/devslot.git",
        ] {
            assert!(key_from(&origin_config(address)) != first, "{address}");
        }
    }

    #[test]
    fn should_read_the_origin_of_a_config_larger_than_one_kibibyte() {
        let branches = "[branch \"feature\"]\n\tremote = origin\n".repeat(100);
        let config = branches + &origin_config("git@github.com:a/b.git");

        assert!(key_from(&config).is_some());
    }

    #[test]
    fn should_give_no_key_without_an_origin() {
        let config = "[remote \"upstream\"]\n\turl = git@github.com:a/b.git\n";

        assert!(key_from(config).is_none());
    }
}
