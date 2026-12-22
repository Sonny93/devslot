//! Keeping the devslot block of a checkout's `.env` in line with the registry:
//! creating `.env` when it is missing, writing the block when its text
//! changes, and telling what the checks say before any write. The writes
//! assume the caller holds the registry lock.

use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::analysis::EnvFiles;
use crate::block_entries::{BlockEntriesError, block_entries};
use crate::checkout::{Checkout, CheckoutError};
use crate::checks::env::{EnvCheckInput, check_env};
use crate::checks::finding::{Check, Finding, Level};
use crate::compose::selection::DevComposeSelection;
use crate::error::ToolError;
use crate::project::dotenv_block::{BlockError, split_block};
use crate::project::env_block_render::{RenderError, place_block, render_block};
use crate::project::env_file::{
    ENV_FILE, EnvContent, EnvFileError, TEST_ENV_FILE, create_env, create_named_env, env_source,
    has_env_source_entry, read_env, read_named_env, test_env_source, write_env, write_named_env,
};
use crate::project_config::EnvSetting;
use crate::registry::record::InstanceRecord;

const BLOCKING_CHECKS: [Check; 5] = [
    Check::EnvMissing,
    Check::EnvNotIgnored,
    Check::EnvUnreadable,
    Check::EnvUnparsable,
    Check::EnvBlockMalformed,
];

/// Why the block cannot be written.
#[derive(Debug, Error)]
pub enum EnvSyncError {
    /// `.env` is missing and the file it would be created from cannot be used.
    #[error(
        "there is no .env, and the file to create it from (the main checkout's .env or .env.example) cannot be used"
    )]
    UnusableSource,
    /// `.env` cannot be read or replaced.
    #[error(transparent)]
    File(#[from] EnvFileError),
    /// The devslot block of `.env` is malformed.
    #[error(".env: {0}")]
    Block(#[from] BlockError),
    /// A value cannot be written to `.env`.
    #[error(transparent)]
    Render(#[from] RenderError),
    /// The lines of the block cannot be built.
    #[error(transparent)]
    Entries(#[from] BlockEntriesError),
}

/// What the block of one instance is built from.
pub struct BlockTarget<'a> {
    /// The checkout whose `.env` is written.
    pub checkout: &'a Checkout,
    /// The registered instance.
    pub instance: &'a InstanceRecord,
    /// The dev compose of the checkout.
    pub selection: &'a DevComposeSelection,
    /// The `[env]` values of the project.
    pub settings: &'a [EnvSetting],
    /// The variables of the `.env.test` block; none when there is no test
    /// database.
    pub test_settings: &'a [EnvSetting],
    /// What [`is_test_env_ignored`] answered, asked before any lock.
    pub is_test_env_ignored: bool,
}

impl BlockTarget<'_> {
    fn env_path(&self) -> PathBuf {
        self.checkout.root.join(ENV_FILE)
    }

    fn block(&self) -> Result<String, EnvSyncError> {
        let entries = block_entries(
            self.instance,
            &self.checkout.root,
            self.selection,
            self.settings,
        )?;
        Ok(render_block(&entries)?)
    }
}

/// `current` with the block of `target` in place of its own block.
pub fn expected_text(target: &BlockTarget<'_>, current: &str) -> Result<String, EnvSyncError> {
    Ok(place_block(current, &target.block()?)?)
}

/// Creates `.env` when it is missing, then writes the block when its text
/// changes. Returns the lines announcing what was done, in order.
pub fn write_block(target: &BlockTarget<'_>) -> Result<Vec<String>, EnvSyncError> {
    let block = target.block()?;
    let mut announcements = Vec::new();
    let (current, written_line) = match read_env(&target.checkout.root)? {
        EnvContent::Text(text) => (text, "ds: wrote the devslot block in"),
        EnvContent::Missing => match create_missing_env(target.checkout)? {
            Some(line) => {
                announcements.push(line);
                (
                    read_created_env(target.checkout)?,
                    "ds: wrote the devslot block in",
                )
            }
            None => (String::new(), "ds: created"),
        },
    };
    let expected = place_block(&current, &block)?;
    if expected != current {
        write_env(&target.checkout.root, &expected)?;
        let suffix = if written_line == "ds: created" {
            " with the devslot block only"
        } else {
            ""
        };
        announcements.push(format!(
            "{written_line} {}{suffix}",
            target.env_path().display()
        ));
    }
    announcements.extend(write_test_block(target)?);
    Ok(announcements)
}

/// Whether the test block may be written: git ignores `.env.test`, or there is
/// no repository.
pub fn is_test_env_ignored(checkout: &Checkout) -> Result<bool, CheckoutError> {
    Ok(!checkout.is_git || checkout.is_ignored(TEST_ENV_FILE)?)
}

/// Whether `.env.test` holds the test block the registry asks for, or none when
/// it asks for none. A file devslot cannot write counts as current. Git is
/// asked only when the file differs.
pub fn is_test_block_current(
    checkout: &Checkout,
    test_settings: &[EnvSetting],
) -> Result<bool, ToolError> {
    Ok(match test_block_change(checkout, test_settings)? {
        TestBlockChange::None | TestBlockChange::Unreadable(_) => true,
        TestBlockChange::Write { .. } => {
            !test_settings.is_empty() && !is_test_env_ignored(checkout)?
        }
    })
}

enum TestBlockChange {
    None,
    Unreadable(String),
    Write { text: String, needs_creation: bool },
}

fn test_block(settings: &[EnvSetting]) -> Result<Option<String>, EnvSyncError> {
    if settings.is_empty() {
        return Ok(None);
    }
    let entries: Vec<(String, String)> = settings
        .iter()
        .map(|setting| (setting.key.clone(), setting.value.clone()))
        .collect();
    Ok(Some(render_block(&entries)?))
}

/// A `.env.test` that cannot be read holds no block devslot wrote, so it only
/// matters when a block is to be written.
fn test_block_change(
    checkout: &Checkout,
    test_settings: &[EnvSetting],
) -> Result<TestBlockChange, EnvSyncError> {
    let block = test_block(test_settings)?;
    let current = read_named_env(&checkout.root, TEST_ENV_FILE);
    let Some(block) = block else {
        return Ok(removal_of(current));
    };
    let (text, needs_creation) = match current {
        Ok(EnvContent::Text(text)) => (text, false),
        Ok(EnvContent::Missing) => (String::new(), true),
        Err(error) => return Ok(TestBlockChange::Unreadable(error.to_string())),
    };
    let expected = match place_block(&text, &block) {
        Ok(expected) => expected,
        Err(error) => return Ok(TestBlockChange::Unreadable(error.to_string())),
    };
    Ok(if expected == text && !needs_creation {
        TestBlockChange::None
    } else {
        TestBlockChange::Write {
            text: expected,
            needs_creation,
        }
    })
}

fn removal_of(current: Result<EnvContent, EnvFileError>) -> TestBlockChange {
    let Ok(EnvContent::Text(text)) = current else {
        return TestBlockChange::None;
    };
    match split_block(&text) {
        Err(error) => TestBlockChange::Unreadable(error.to_string()),
        Ok(split) if !split.has_block => TestBlockChange::None,
        Ok(split) => TestBlockChange::Write {
            text: split.outside,
            needs_creation: false,
        },
    }
}

fn write_test_block(target: &BlockTarget<'_>) -> Result<Vec<String>, EnvSyncError> {
    let checkout = target.checkout;
    let path = checkout.root.join(TEST_ENV_FILE);
    let mut announcements = Vec::new();
    let is_refused = !target.test_settings.is_empty() && !target.is_test_env_ignored;
    match test_block_change(checkout, target.test_settings)? {
        TestBlockChange::None => {}
        TestBlockChange::Write { .. } if is_refused => {
            announcements.push(refused_test_block(&path, "git does not ignore it"));
        }
        TestBlockChange::Unreadable(reason) => {
            announcements.push(refused_test_block(&path, &reason));
        }
        TestBlockChange::Write {
            needs_creation: true,
            ..
        } if test_env_source(&checkout.root, checkout.main_root.as_deref()).is_some() => {
            announcements.push(create_missing_test_env(checkout)?);
            announcements.extend(write_test_block(target)?);
        }
        TestBlockChange::Write { text, .. } => {
            write_named_env(&checkout.root, TEST_ENV_FILE, &text)?;
            announcements.push(format!("ds: wrote the devslot block in {}", path.display()));
        }
    }
    Ok(announcements)
}

fn refused_test_block(path: &Path, reason: &str) -> String {
    format!(
        "ds: warning: {}: {reason}; the test database block is not written",
        path.display()
    )
}

fn create_missing_test_env(checkout: &Checkout) -> Result<String, EnvSyncError> {
    let source = test_env_source(&checkout.root, checkout.main_root.as_deref())
        .ok_or(EnvSyncError::UnusableSource)?;
    create_named_env(&checkout.root, TEST_ENV_FILE, &source)?;
    Ok(format!(
        "ds: created {} from {}",
        checkout.root.join(TEST_ENV_FILE).display(),
        source.path.display()
    ))
}

/// Creates `.env` from its source and announces it; `None` when there is no
/// source at all, so the block is all `.env` will hold.
fn create_missing_env(checkout: &Checkout) -> Result<Option<String>, EnvSyncError> {
    let main_root = checkout.main_root.as_deref();
    let Some(source) = env_source(&checkout.root, main_root) else {
        return if has_env_source_entry(&checkout.root, main_root) {
            Err(EnvSyncError::UnusableSource)
        } else {
            Ok(None)
        };
    };
    create_env(&checkout.root, &source)?;
    Ok(Some(format!(
        "ds: created {} from {}",
        checkout.root.join(ENV_FILE).display(),
        source.path.display()
    )))
}

fn read_created_env(checkout: &Checkout) -> Result<String, EnvSyncError> {
    Ok(match read_env(&checkout.root)? {
        EnvContent::Text(text) => text,
        EnvContent::Missing => String::new(),
    })
}

/// The warning to print when writing is disabled and `.env` still holds a
/// block, which nothing keeps up to date any more.
pub fn stale_block_warning(checkout: &Checkout) -> Option<String> {
    let EnvContent::Text(text) = read_env(&checkout.root).ok()? else {
        return None;
    };
    split_block(&text).ok()?.has_block.then(|| {
        format!(
            "ds: warning: writing is disabled; the devslot block in {} is stale, remove it with ds rm",
            checkout.root.join(ENV_FILE).display()
        )
    })
}

/// The errors that forbid writing the block: `.env` missing with nothing to
/// create it from, not ignored by git, unreadable, unparsable or with a
/// malformed block. Warnings and the other files never block.
pub fn write_blockers(
    checkout: &Checkout,
    env_files: &EnvFiles,
) -> Result<Vec<Finding>, ToolError> {
    let is_env_ignored = if checkout.is_git {
        Some(checkout.is_env_ignored()?)
    } else {
        None
    };
    let findings = check_env(&EnvCheckInput {
        env: &env_files.env,
        example: &env_files.example,
        test: &env_files.test,
        can_create_env: can_create_env(checkout),
        is_env_ignored,
        managed: &[],
        env_config_keys: &[],
        ignored_ports: &[],
    });
    Ok(findings.into_iter().filter(is_blocker).collect())
}

/// Whether a missing `.env` could be created, from its source or, when there
/// is none, with the block only: the one predicate the checks, the
/// registration and `ds ensure` all use.
pub fn can_create_env(checkout: &Checkout) -> bool {
    let main_root = checkout.main_root.as_deref();
    env_source(&checkout.root, main_root).is_some()
        || !has_env_source_entry(&checkout.root, main_root)
}

fn is_blocker(finding: &Finding) -> bool {
    finding.level == Level::Error
        && finding.file.as_deref() == Some(ENV_FILE)
        && BLOCKING_CHECKS.contains(&finding.check)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use pretty_assertions::assert_eq;

    use super::*;
    use crate::discovery::PortKind;
    use crate::port_range::PortRange;
    use crate::project::dotenv_block::{BLOCK_END, BLOCK_START};
    use crate::registry::record::{AssignedPort, PortDetail};

    fn instance(root: &Path) -> InstanceRecord {
        InstanceRecord {
            path: root.to_path_buf(),
            name: "app-3f2a".to_owned(),
            slot: 1,
            range: PortRange {
                first: 20050,
                last: 20099,
            },
            ports: vec![AssignedPort {
                variable: "PORT".to_owned(),
                port: 20050,
                detail: PortDetail {
                    kind: PortKind::Web,
                    service: None,
                    target: None,
                    default: None,
                },
            }],
            host: "app.localhost".to_owned(),
            web_port_variable: None,
            origin: None,
            services: None,
            shared: Vec::new(),
            is_host_unsaved: false,
            note: crate::worktree_note::WorktreeNote::default(),
        }
    }

    fn write_in(root: &Path) -> Result<Vec<String>, EnvSyncError> {
        let checkout = Checkout::locate(root).unwrap();
        write_block(&BlockTarget {
            checkout: &checkout,
            instance: &instance(&checkout.root),
            selection: &DevComposeSelection::NoneFound,
            settings: &[],
            test_settings: &[],
            is_test_env_ignored: true,
        })
    }

    fn env_text(root: &Path) -> String {
        std::fs::read_to_string(root.join(".env")).unwrap()
    }

    fn write_with_tests(root: &Path) -> Vec<String> {
        let checkout = Checkout::locate(root).unwrap();
        let test_settings = [EnvSetting {
            key: "DB_NAME".to_owned(),
            value: "app_test".to_owned(),
            file: "shared server",
        }];
        write_block(&BlockTarget {
            checkout: &checkout,
            instance: &instance(&checkout.root),
            selection: &DevComposeSelection::NoneFound,
            settings: &[],
            test_settings: &test_settings,
            is_test_env_ignored: is_test_env_ignored(&checkout).unwrap(),
        })
        .unwrap()
    }

    fn test_env_text(root: &Path) -> String {
        std::fs::read_to_string(root.join(".env.test")).unwrap()
    }

    fn git_checkout(ignored: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        let status = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(root.path())
            .status()
            .unwrap();
        assert!(status.success());
        std::fs::write(root.path().join(".gitignore"), ignored).unwrap();
        std::fs::write(root.path().join(".env"), "A=1\n").unwrap();
        root
    }

    #[test]
    fn should_create_the_test_env_from_the_example_and_end_it_with_the_test_block() {
        let root = git_checkout(".env\n.env.test\n");
        std::fs::write(
            root.path().join(".env.test.example"),
            "DB_NAME=shared_test\n",
        )
        .unwrap();

        write_with_tests(root.path());

        let text = test_env_text(root.path());
        assert!(text.starts_with("DB_NAME=shared_test\n"));
        assert!(text.ends_with(&format!("DB_NAME=app_test\n{BLOCK_END}\n")));
    }

    #[test]
    fn should_leave_a_test_env_git_does_not_ignore_untouched() {
        let root = git_checkout(".env\n");
        std::fs::write(root.path().join(".env.test"), "B=1\n").unwrap();

        let lines = write_with_tests(root.path());

        assert_eq!(test_env_text(root.path()), "B=1\n");
        assert!(
            lines
                .iter()
                .any(|line| line.contains("git does not ignore"))
        );
    }

    #[test]
    fn should_warn_and_go_on_when_the_test_env_is_a_link() {
        let root = git_checkout(".env\n.env.test\n");
        std::os::unix::fs::symlink(root.path().join(".env"), root.path().join(".env.test"))
            .unwrap();

        let lines = write_with_tests(root.path());

        assert!(lines.iter().any(|line| line.contains("is not written")));
    }

    #[test]
    fn should_go_on_when_a_test_env_without_a_test_database_has_a_broken_block() {
        let root = git_checkout(".env\n.env.test\n");
        std::fs::write(root.path().join(".env.test"), "# >>> devslot >>>\n").unwrap();
        let checkout = Checkout::locate(root.path()).unwrap();

        let is_current = is_test_block_current(&checkout, &[]).unwrap();

        assert!(is_current);
    }

    #[test]
    fn should_remove_the_test_block_when_there_is_no_test_database_any_more() {
        let root = git_checkout(".env\n.env.test\n");
        std::fs::write(root.path().join(".env.test"), "B=1\n").unwrap();
        write_with_tests(root.path());

        write_in(root.path()).unwrap();

        assert_eq!(test_env_text(root.path()), "B=1\n");
    }

    #[test]
    fn should_append_the_block_and_announce_it_when_the_env_has_none() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(".env"), "A=1\n").unwrap();

        let lines = write_in(root.path()).unwrap();

        assert!(env_text(root.path()).starts_with(&format!("A=1\n{BLOCK_START}\n")));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("ds: wrote the devslot block in "));
    }

    #[test]
    fn should_not_write_again_when_the_block_is_already_up_to_date() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(".env"), "A=1\n").unwrap();
        write_in(root.path()).unwrap();
        let before = env_text(root.path());

        let lines = write_in(root.path()).unwrap();

        assert_eq!((lines, env_text(root.path())), (Vec::new(), before));
    }

    #[test]
    fn should_create_the_env_from_the_example_and_announce_both_steps() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(".env.example"), "A=1\n").unwrap();

        let lines = write_in(root.path()).unwrap();

        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("ds: created "));
        assert!(lines[0].contains(" from "));
        assert!(env_text(root.path()).starts_with("A=1\n"));
    }

    #[test]
    fn should_create_a_private_env_with_the_block_only_when_there_is_no_source() {
        let root = tempfile::tempdir().unwrap();

        let lines = write_in(root.path()).unwrap();

        assert_eq!(lines.len(), 1);
        assert!(lines[0].ends_with(".env with the devslot block only"));
        assert!(env_text(root.path()).starts_with(BLOCK_START));
    }

    #[test]
    fn should_refuse_and_create_nothing_when_the_example_is_a_symlink() {
        let root = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("elsewhere", root.path().join(".env.example")).unwrap();

        let outcome = write_in(root.path());

        assert!(matches!(outcome, Err(EnvSyncError::UnusableSource)));
        assert!(!root.path().join(".env").exists());
    }

    #[test]
    fn should_refuse_and_leave_the_env_untouched_when_its_block_is_malformed() {
        let root = tempfile::tempdir().unwrap();
        let malformed = format!("A=1\n{BLOCK_START}\nPORT=1\n");
        std::fs::write(root.path().join(".env"), &malformed).unwrap();

        let outcome = write_in(root.path());

        assert!(matches!(outcome, Err(EnvSyncError::Block(_))));
        assert_eq!(env_text(root.path()), malformed);
    }

    #[test]
    fn should_warn_when_writing_is_disabled_and_the_env_holds_a_block() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join(".env"),
            format!("{BLOCK_START}\nPORT=1\n{BLOCK_END}\n"),
        )
        .unwrap();
        let checkout = Checkout::locate(root.path()).unwrap();

        let warning = stale_block_warning(&checkout);

        assert!(warning.unwrap().contains("the devslot block in "));
    }

    #[test]
    fn should_not_warn_when_the_env_has_no_block() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(".env"), "A=1\n").unwrap();
        let checkout = Checkout::locate(root.path()).unwrap();

        assert_eq!(stale_block_warning(&checkout), None);
    }

    #[test]
    fn should_only_keep_the_errors_about_the_env_when_listing_the_blockers() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(".env"), "A=1\n").unwrap();
        std::fs::write(root.path().join(".env.example"), "not valid\n").unwrap();
        let checkout = Checkout::locate(root.path()).unwrap();
        let env_files = EnvFiles::read(&checkout.root, None).unwrap();

        let blockers = write_blockers(&checkout, &env_files).unwrap();

        assert_eq!(blockers, Vec::new());
    }

    #[test]
    fn should_block_when_the_only_source_is_an_example_that_is_a_symlink() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret"), "A=1\n").unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("secret"),
            root.path().join(".env.example"),
        )
        .unwrap();
        let checkout = Checkout::locate(root.path()).unwrap();
        let env_files = EnvFiles::read(&checkout.root, None).unwrap();

        let blockers = write_blockers(&checkout, &env_files).unwrap();

        assert_eq!(blockers[0].check, Check::EnvMissing);
    }

    #[test]
    fn should_not_block_when_the_env_is_missing_and_there_is_no_source() {
        let root = tempfile::tempdir().unwrap();
        let checkout = Checkout::locate(root.path()).unwrap();
        let env_files = EnvFiles::read(&checkout.root, None).unwrap();

        let blockers = write_blockers(&checkout, &env_files).unwrap();

        assert_eq!(blockers, Vec::new());
    }
}
