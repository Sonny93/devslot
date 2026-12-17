//! Whether a project runs its tests on another database than its development
//! one, read from its dotenv files, and whether what it mounts in the init
//! folder of Postgres only creates that database. Nothing of the repository is
//! run, and no value of a dotenv file is ever put in a reason.

use std::path::{Path, PathBuf};

use crate::checkout::Checkout;
use crate::compose::model::{Mount, Service};
use crate::project::bounded_read::{BoundedRead, read_bounded};
use crate::project::dotenv::{EnvFile, EnvRead, read_env_file};
use crate::project::env_file::{ENV_EXAMPLE_FILE, ENV_FILE, TEST_ENV_EXAMPLE_FILE, TEST_ENV_FILE};

const INIT_FOLDER: &str = "/docker-entrypoint-initdb.d";
const INIT_EXTENSION: &str = "sql";
const MAX_INIT_FILES: usize = 16;

/// What the dotenv files of a checkout say about its test database.
#[derive(Debug, Default)]
pub struct TestFiles {
    development: Option<EnvFile>,
    test: Option<EnvFile>,
    write_refusal: Option<&'static str>,
}

impl TestFiles {
    /// Reads `.env.test` (else `.env.test.example`) and `.env` (else
    /// `.env.example`), the checkout before the main checkout.
    pub fn read(checkout: &Checkout) -> Self {
        let root = checkout.root.as_path();
        let main = checkout.main_root.as_deref();
        let test = first_parsed(&candidates(
            root,
            main,
            TEST_ENV_FILE,
            TEST_ENV_EXAMPLE_FILE,
        ));
        let write_refusal = test.is_some().then(|| write_refusal(checkout)).flatten();
        Self {
            development: first_parsed(&candidates(root, main, ENV_FILE, ENV_EXAMPLE_FILE)),
            test,
            write_refusal,
        }
    }

    /// The value the tests give `variable`, when it is not the development one.
    pub fn database_of(&self, variable: &str) -> Option<&str> {
        let test = self.test.as_ref()?.value_of(variable)?;
        let development = self
            .development
            .as_ref()
            .and_then(|file| file.value_of(variable));
        (!test.is_empty() && development != Some(test)).then_some(test)
    }

    /// Why devslot cannot write the `.env.test` of this checkout.
    pub fn write_refusal(&self) -> Option<&'static str> {
        self.write_refusal
    }
}

fn candidates(root: &Path, main: Option<&Path>, file: &str, example: &str) -> Vec<PathBuf> {
    [file, example]
        .iter()
        .flat_map(|name| std::iter::once(root.join(name)).chain(main.map(|main| main.join(name))))
        .collect()
}

fn first_parsed(paths: &[PathBuf]) -> Option<EnvFile> {
    paths.iter().find_map(|path| match read_env_file(path) {
        Ok(EnvRead::Parsed(file)) => Some(file),
        _ => None,
    })
}

fn write_refusal(checkout: &Checkout) -> Option<&'static str> {
    let path = checkout.root.join(TEST_ENV_FILE);
    match std::fs::symlink_metadata(&path) {
        Ok(metadata) if !metadata.is_file() => return Some(".env.test is not a regular file"),
        Ok(_) if !matches!(read_env_file(&path), Ok(EnvRead::Parsed(_))) => {
            return Some(".env.test cannot be read");
        }
        _ => {}
    }
    let is_ignored = !checkout.is_git || checkout.is_ignored(TEST_ENV_FILE).unwrap_or(false);
    (!is_ignored).then_some("git does not ignore .env.test, so devslot cannot write it")
}

/// Whether `target` is the init folder or a path inside it.
pub fn is_init_target(target: &str) -> bool {
    target
        .strip_prefix(INIT_FOLDER)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Why what `service` mounts in the init folder forbids sharing it: the shared
/// server runs none of it, so it may only create `test_database`, which
/// devslot creates itself.
pub fn init_refusal(service: &Service, root: &Path, test_database: Option<&str>) -> Option<String> {
    if service.mounts_init_config() {
        return Some("the service mounts a config or a secret in the init folder".to_owned());
    }
    let mut mounts = service
        .volumes
        .iter()
        .filter(|mount| mount.target.as_deref().is_some_and(is_init_target))
        .peekable();
    mounts.peek()?;
    let Some(test_database) = test_database else {
        return Some(
            "the service mounts init scripts and the project has no test database".to_owned(),
        );
    };
    mounts.find_map(|mount| mount_refusal(mount, root, test_database))
}

fn mount_refusal(mount: &Mount, root: &Path, test_database: &str) -> Option<String> {
    let refusal = || Some("an init mount is not a file or a folder of the checkout".to_owned());
    let Some(source) = mount.source.as_deref().filter(|_| mount.kind == "bind") else {
        return refusal();
    };
    let Some(files) = files_of(Path::new(source), root) else {
        return refusal();
    };
    files
        .iter()
        .find(|file| !only_creates(file, test_database))
        .map(|file| {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            format!(
                "the init script {name:?} does more than CREATE DATABASE for the test database of .env.test"
            )
        })
}

/// The files a mount gives the init folder, all inside the checkout once
/// links are followed; `None` otherwise.
fn files_of(source: &Path, root: &Path) -> Option<Vec<PathBuf>> {
    let root = root.canonicalize().ok()?;
    let inside = |path: &Path| {
        path.canonicalize()
            .ok()
            .filter(|real| real.starts_with(&root))
    };
    let source = inside(source)?;
    if !source.is_dir() {
        return Some(vec![source]);
    }
    let entries: Vec<PathBuf> = std::fs::read_dir(&source)
        .ok()?
        .take(MAX_INIT_FILES + 1)
        .map(|entry| entry.ok().and_then(|entry| inside(&entry.path())))
        .collect::<Option<_>>()?;
    (entries.len() <= MAX_INIT_FILES).then_some(entries)
}

fn only_creates(file: &Path, database: &str) -> bool {
    if file
        .extension()
        .is_none_or(|extension| extension != INIT_EXTENSION)
    {
        return false;
    }
    let Ok(BoundedRead::Bytes(bytes)) = read_bounded(file) else {
        return false;
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return false;
    };
    without_comments(&text)
        .split(';')
        .map(|statement| statement.split_whitespace().collect::<Vec<_>>())
        .filter(|words| !words.is_empty())
        .all(|words| is_creation_of(&words, database))
}

fn is_creation_of(words: &[&str], database: &str) -> bool {
    let [create, keyword, name] = words else {
        return false;
    };
    let quoted = name
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'));
    let is_same_name = match quoted {
        Some(exact) => exact == database,
        None => name.to_ascii_lowercase() == database,
    };
    create.eq_ignore_ascii_case("create")
        && keyword.eq_ignore_ascii_case("database")
        && is_same_name
}

/// `text` with its `--` and `/* */` comments replaced by a space. A script
/// that is accepted holds no string literal, so none is looked for.
fn without_comments(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = [rest.find("--"), rest.find("/*")]
        .into_iter()
        .flatten()
        .min()
    {
        let (before, comment) = rest.split_at(start);
        kept.push_str(before);
        kept.push(' ');
        rest = after_comment(comment);
    }
    kept.push_str(rest);
    kept
}

/// What follows the comment `comment` starts with. Postgres ends a `--`
/// comment at a carriage return as well as at a line feed.
fn after_comment(comment: &str) -> &str {
    if comment.starts_with("--") {
        return comment
            .find(['\n', '\r'])
            .map_or("", |position| &comment[position..]);
    }
    comment
        .find("*/")
        .map_or("", |position| &comment[position + "*/".len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accepts(script: &str) -> bool {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("init.sql");
        std::fs::write(&file, script).unwrap();
        only_creates(&file, "app_test")
    }

    #[test]
    fn should_accept_a_script_that_only_creates_the_test_database() {
        assert!(accepts("-- tests\nCREATE DATABASE app_test;\n"));
        assert!(accepts("/* tests */ create database \"app_test\" ; "));
    }

    #[test]
    fn should_refuse_a_script_that_does_anything_else() {
        assert!(!accepts(
            "CREATE DATABASE app_test; -- x\rCREATE EXTENSION pg_trgm;\n"
        ));
        let scripts = [
            "CREATE DATABASE other;",
            "CREATE DATABASE app_test; CREATE EXTENSION pg_trgm;",
            "CREATE DATABASE app_test OWNER root;",
            "\\c app_test\n",
            "SELECT '/*'; DROP DATABASE app; -- */",
            "CREATE DATABASE \"APP_TEST\";",
        ];

        assert!(scripts.iter().all(|script| !accepts(script)));
    }

    #[test]
    fn should_refuse_a_file_the_entrypoint_would_run_as_a_shell_script() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("init.sh");
        std::fs::write(&file, "CREATE DATABASE app_test;").unwrap();

        assert!(!only_creates(&file, "app_test"));
    }

    #[test]
    fn should_give_no_files_for_a_link_that_leaves_the_checkout() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::NamedTempFile::new().unwrap();
        let link = root.path().join("init.sql");
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();

        assert_eq!(files_of(&link, root.path()), None);
    }

    fn files(development: &str, test: &str) -> TestFiles {
        TestFiles {
            development: Some(EnvFile::parse(development).unwrap()),
            test: Some(EnvFile::parse(test).unwrap()),
            write_refusal: None,
        }
    }

    #[test]
    fn should_see_a_test_database_only_when_the_tests_name_another_one() {
        let other = files("DB_DATABASE=app\n", "DB_DATABASE=app_test\n");
        let same = files("DB_DATABASE=app\n", "DB_DATABASE=app\n");

        assert_eq!(other.database_of("DB_DATABASE"), Some("app_test"));
        assert_eq!(same.database_of("DB_DATABASE"), None);
    }
}
