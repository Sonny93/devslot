use std::fs;
use std::os::unix::fs::symlink;
use std::process::Command;

use pretty_assertions::assert_eq;

use super::*;

/// A machine in a temporary folder: `dev` with the worktrees root in it.
struct Machine {
    folder: tempfile::TempDir,
}

impl Machine {
    fn new() -> Self {
        let machine = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        fs::create_dir_all(machine.root()).unwrap();
        machine
    }

    fn path(&self, relative: &str) -> PathBuf {
        fs::canonicalize(self.folder.path()).unwrap().join(relative)
    }

    fn root(&self) -> PathBuf {
        self.path("dev/.worktrees")
    }

    fn folder(&self, relative: &str) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn repository(&self, relative: &str) -> PathBuf {
        let path = self.folder(relative);
        git(&path, &["init", "--quiet", "--initial-branch=main"]);
        git(
            &path,
            &["commit", "--quiet", "--allow-empty", "-m", "start"],
        );
        path
    }

    fn clone_of(&self, relative: &str, origin: &str) -> PathBuf {
        let path = self.repository(relative);
        git(&path, &["remote", "add", "origin", origin]);
        path
    }

    fn worktree(&self, repository: &Path, relative: &str, branch: &str) -> PathBuf {
        let path = self.path(relative);
        git(
            repository,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                branch,
                path.to_str().unwrap(),
            ],
        );
        path
    }

    fn inventory(&self) -> Inventory {
        self.inventory_with(&[])
    }

    fn inventory_with(&self, instances: &[KnownInstance]) -> Inventory {
        collect(&InventoryScope {
            worktrees_root: Some(&self.root()),
            instances,
        })
    }

    /// The folders found, as `project kind path`.
    fn lines(&self, inventory: &Inventory) -> Vec<String> {
        let relative = |path: &Path| {
            path.strip_prefix(self.path(""))
                .unwrap()
                .display()
                .to_string()
        };
        inventory
            .projects
            .iter()
            .flat_map(|project| {
                let name = format!("{} ({})", project.name, relative(&project.path));
                if project.checkouts.is_empty() {
                    return vec![name];
                }
                project
                    .checkouts
                    .iter()
                    .map(|checkout| {
                        format!("{name} {:?} {}", checkout.kind, relative(&checkout.path))
                    })
                    .collect()
            })
            .collect()
    }
}

fn git(directory: &Path, arguments: &[&str]) {
    let status = Command::new("git")
        .current_dir(directory)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .args(["-c", "user.name=test", "-c", "user.email=test@localhost"])
        .args(arguments)
        .status()
        .unwrap();
    assert!(status.success(), "git {arguments:?}");
}

fn instance(name: &str, path: &Path, project: &str) -> KnownInstance {
    KnownInstance {
        name: name.to_owned(),
        path: path.to_path_buf(),
        project: Some(project.to_owned()),
    }
}

#[test]
fn should_list_the_worktrees_git_added_wherever_they_are() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    machine.worktree(&app, "dev/.worktrees/app/one", "one");
    machine.worktree(&app, "dev/app/.claude/worktrees/two", "two");
    machine.worktree(&app, "elsewhere/three", "three");

    let inventory = machine.inventory();

    assert_eq!(
        machine.lines(&inventory),
        [
            "app (dev/app) Worktree dev/.worktrees/app/one",
            "app (dev/app) Worktree dev/app/.claude/worktrees/two",
            "app (dev/app) Worktree elsewhere/three",
        ]
    );
    assert_eq!(
        inventory.projects[0].checkouts[0].branch.as_deref(),
        Some("one")
    );
}

#[test]
fn should_forget_a_worktree_git_removed_or_whose_folder_is_gone() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    let removed = machine.worktree(&app, "dev/.worktrees/app/removed", "removed");
    let deleted = machine.worktree(&app, "dev/.worktrees/app/deleted", "deleted");
    git(&app, &["worktree", "remove", removed.to_str().unwrap()]);
    fs::remove_dir_all(deleted).unwrap();

    let inventory = machine.inventory();

    assert_eq!(machine.lines(&inventory), ["app (dev/app)"]);
}

#[test]
fn should_tell_a_broken_link_when_the_repository_or_the_worktree_moved() {
    let machine = Machine::new();
    let gone = machine.repository("dev/gone");
    machine.worktree(&gone, "dev/.worktrees/gone/work", "work");
    fs::rename(gone, machine.path("elsewhere-gone")).unwrap();
    let app = machine.repository("dev/app");
    let worktree = machine.worktree(&app, "dev/.worktrees/app/before", "moved");
    fs::rename(worktree, machine.path("dev/.worktrees/app/after")).unwrap();

    let inventory = machine.inventory();

    assert_eq!(
        machine.lines(&inventory),
        [
            "app (dev/app) BrokenLink dev/.worktrees/app/after",
            "gone (dev/.worktrees/gone) BrokenLink dev/.worktrees/gone/work",
        ]
    );
}

#[test]
fn should_tell_a_leftover_when_the_folder_has_no_git_or_the_repository_forgot_it() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    machine.worktree(&app, "dev/.worktrees/app/forgotten", "forgotten");
    fs::remove_dir_all(app.join(".git/worktrees/forgotten")).unwrap();
    machine.folder("dev/.worktrees/app/empty/inner");

    let inventory = machine.inventory();

    assert_eq!(
        machine.lines(&inventory),
        [
            "app (dev/app) Leftover dev/.worktrees/app/empty",
            "app (dev/app) Leftover dev/.worktrees/app/forgotten",
        ]
    );
}

#[test]
fn should_recognize_the_worktree_of_a_bare_repository() {
    let machine = Machine::new();
    let source = machine.repository("source");
    let bare = machine.path("dev/store.git");
    git(
        &source,
        &["clone", "--quiet", "--bare", ".", bare.to_str().unwrap()],
    );
    git(&bare, &["remote", "remove", "origin"]);
    machine.worktree(&bare, "dev/.worktrees/store/work", "work");

    let inventory = machine.inventory();

    assert_eq!(
        machine.lines(&inventory),
        ["store (dev/store.git) Worktree dev/.worktrees/store/work"]
    );
}

#[test]
fn should_list_no_leftover_in_a_worktree_stored_under_the_root_or_in_a_folder_of_worktrees() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    let direct = machine.worktree(&app, "dev/.worktrees/app-direct", "direct");
    fs::create_dir(direct.join("src")).unwrap();
    machine.worktree(&app, "dev/.worktrees/app/feat/auth", "feat/auth");

    let inventory = machine.inventory();

    assert_eq!(
        machine.lines(&inventory),
        [
            "app (dev/app) Worktree dev/.worktrees/app/feat/auth",
            "app (dev/app) Worktree dev/.worktrees/app-direct",
        ]
    );
}

#[test]
fn should_attach_a_clone_to_the_higher_repository_of_the_same_origin() {
    let machine = Machine::new();
    machine.clone_of("dev/app", "git@github.com:me/app.git");
    let clone = machine.clone_of("dev/.lots/lot/app", "https://github.com/me/app");
    machine.worktree(&clone, "dev/.worktrees/app/from-clone", "from-clone");

    let inventory = machine.inventory();

    assert_eq!(
        machine.lines(&inventory),
        [
            "app (dev/app) Worktree dev/.worktrees/app/from-clone",
            "app (dev/app) Clone dev/.lots/lot/app",
        ]
    );
}

#[test]
fn should_keep_two_projects_for_two_repositories_of_one_level_or_of_one_name() {
    let machine = Machine::new();
    machine.clone_of("dev/infra", "git@github.com:me/infra.git");
    machine.clone_of("dev/techlab", "git@github.com:me/infra.git");
    machine.clone_of("dev/clients/api", "git@github.com:a/api.git");
    machine.clone_of("dev/perso/api", "git@github.com:b/api.git");
    machine.folder("dev/.worktrees/api/unknown");

    let inventory = machine.inventory();

    assert_eq!(
        machine.lines(&inventory),
        [
            "api (dev/.worktrees/api) Leftover dev/.worktrees/api/unknown",
            "api (dev/clients/api)",
            "api (dev/perso/api)",
            "infra (dev/infra)",
            "techlab (dev/techlab)",
        ]
    );
    let ambiguous: Vec<bool> = inventory
        .projects
        .iter()
        .map(|project| project.is_ambiguous)
        .collect();
    assert_eq!(ambiguous, [true, true, true, false, false]);
}

#[test]
fn should_find_a_repository_outside_the_walk_from_the_registry_or_from_a_worktree() {
    let machine = Machine::new();
    let dotfiles = machine.repository("dotfiles");
    machine.worktree(&dotfiles, "dev/.worktrees/dotfiles/work", "work");
    let notes = machine.repository("notes");

    let inventory = machine.inventory_with(&[instance("notes", &notes, "notes")]);

    assert_eq!(
        machine.lines(&inventory),
        [
            "dotfiles (dotfiles) Worktree dev/.worktrees/dotfiles/work",
            "notes (notes) Worktree notes",
        ]
    );
}

#[test]
fn should_put_every_instance_in_one_project_with_its_name() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    let worktree = machine.worktree(&app, "dev/.worktrees/app/one", "one");
    let plain = machine.folder("dev/plain");
    let gone = machine.path("dev/.worktrees/app/gone");

    let inventory = machine.inventory_with(&[
        instance("app", &app, "app"),
        instance("app-one", &worktree, "app"),
        instance("app-gone", &gone, "app"),
        instance("plain", &plain, "plain"),
    ]);

    let instances: Vec<(String, Vec<Option<&str>>)> = inventory
        .projects
        .iter()
        .map(|project| {
            let names = project.checkouts.iter();
            let names = names.map(|checkout| checkout.instance.as_deref()).collect();
            (project.name.clone(), names)
        })
        .collect();
    assert_eq!(
        instances,
        [
            (
                "app".to_owned(),
                vec![Some("app"), Some("app-gone"), Some("app-one")]
            ),
            ("plain".to_owned(), vec![Some("plain")]),
        ]
    );
}

#[test]
fn should_look_three_levels_down_and_neither_follow_links_nor_read_dependencies() {
    let machine = Machine::new();
    machine.repository("dev/a/b/third");
    machine.repository("dev/a/b/c/fourth");
    machine.repository("dev/node_modules/dependency");
    machine.repository("far/away");
    symlink(machine.path("far"), machine.path("dev/link")).unwrap();

    let inventory = machine.inventory();

    assert_eq!(machine.lines(&inventory), ["third (dev/a/b/third)"]);
}

#[test]
fn should_say_the_list_is_partial_when_the_bound_is_reached() {
    let machine = Machine::new();
    for index in 0..5 {
        machine.folder(&format!("dev/folder-{index}"));
    }

    let inventory = collect_within(
        &InventoryScope {
            worktrees_root: Some(&machine.root()),
            instances: &[],
        },
        3,
    );

    assert!(inventory.is_partial);
    assert!(!machine.inventory().is_partial);
}

#[test]
fn should_keep_the_worktrees_when_a_folder_beside_them_exhausts_the_bound() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    machine.worktree(&app, "dev/.worktrees/app/one", "one");
    let dataset = machine.folder("dev/dataset");
    for index in 0..30 {
        fs::write(dataset.join(format!("{index}")), "").unwrap();
    }

    let inventory = collect_within(
        &InventoryScope {
            worktrees_root: Some(&machine.root()),
            instances: &[],
        },
        20,
    );

    assert!(inventory.is_partial);
    assert_eq!(
        machine.lines(&inventory),
        ["app (dev/app) Worktree dev/.worktrees/app/one"]
    );
}

#[test]
fn should_call_no_folder_a_leftover_when_the_bound_left_it_unread() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    machine.worktree(&app, "dev/.worktrees/app/feat/auth", "feat/auth");

    let inventory = collect_within(
        &InventoryScope {
            worktrees_root: Some(&machine.root()),
            instances: &[],
        },
        2,
    );

    assert!(inventory.is_partial);
    assert_eq!(machine.lines(&inventory), ["app (dev/app)"]);
}

/// The broken links found, each with what may mend it.
fn broken_links(inventory: &Inventory) -> Vec<(PathBuf, Option<Repair>)> {
    inventory
        .projects
        .iter()
        .flat_map(|project| &project.checkouts)
        .filter(|checkout| checkout.kind == CheckoutKind::BrokenLink)
        .map(|checkout| (checkout.path.clone(), checkout.repair.clone()))
        .collect()
}

#[test]
fn should_name_the_worktree_a_copy_of_it_would_take_the_record_from() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    let original = machine.worktree(&app, "dev/.worktrees/app/feature", "feature");
    let copy = machine.folder("dev/.worktrees/app/copy");
    fs::copy(original.join(".git"), copy.join(".git")).unwrap();

    let inventory = machine.inventory();

    assert_eq!(
        broken_links(&inventory),
        [(copy, Some(Repair::TakesRecordOf(original)))]
    );
}

#[test]
fn should_name_the_worktree_whose_record_shares_the_name_of_a_missing_one() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    let original = machine.worktree(&app, "dev/.worktrees/app/feature", "feature");
    let impostor = machine.folder("dev/.worktrees/app/evil");
    fs::write(
        impostor.join(".git"),
        "gitdir: /nowhere/.git/worktrees/feature\n",
    )
    .unwrap();

    let inventory = machine.inventory();

    assert_eq!(
        broken_links(&inventory),
        [(impostor, Some(Repair::TakesRecordOf(original)))]
    );
}

#[test]
fn should_name_no_owner_for_a_worktree_that_was_only_moved() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    let worktree = machine.worktree(&app, "dev/.worktrees/app/before", "moved");
    let after = machine.path("dev/.worktrees/app/after");
    fs::rename(worktree, &after).unwrap();

    let inventory = machine.inventory();

    assert_eq!(broken_links(&inventory), [(after, Some(Repair::Safe))]);
}

#[test]
fn should_call_a_git_file_unclear_when_git_could_read_another_record_in_it() {
    let machine = Machine::new();
    let two_lines = machine.folder("dev/.worktrees/app/two-lines");
    fs::write(
        two_lines.join(".git"),
        "gitdir: /nowhere/other\n/worktrees/feature\n",
    )
    .unwrap();
    let too_long = machine.folder("dev/.worktrees/app/too-long");
    let padding = "a/".repeat(3000);
    fs::write(
        too_long.join(".git"),
        format!("gitdir: /{padding}worktrees/feature\n"),
    )
    .unwrap();

    let nul_byte = machine.folder("dev/.worktrees/app/nul-byte");
    fs::write(
        nul_byte.join(".git"),
        "gitdir: /nowhere/worktrees/feature\0x\n",
    )
    .unwrap();
    let dotted = machine.folder("dev/.worktrees/app/dotted");
    fs::write(
        dotted.join(".git"),
        "gitdir: /nowhere/worktrees/feature/.\n",
    )
    .unwrap();

    let inventory = machine.inventory();

    assert_eq!(
        broken_links(&inventory),
        [
            (dotted, Some(Repair::Unclear)),
            (nul_byte, Some(Repair::Unclear)),
            (too_long, Some(Repair::Unclear)),
            (two_lines, Some(Repair::Unclear)),
        ]
    );
}

#[test]
fn should_refuse_a_record_the_repository_does_not_keep() {
    let machine = Machine::new();
    let app = machine.repository("dev/app");
    let forged = machine.folder("dev/.worktrees/forged/fix");
    let record = machine.folder("dev/.worktrees/forged/fix/record");
    fs::write(forged.join(".git"), "gitdir: record\n").unwrap();
    fs::write(record.join("gitdir"), "../.git\n").unwrap();
    fs::write(record.join("HEAD"), "ref: refs/heads/fix\n").unwrap();
    fs::write(
        record.join("commondir"),
        format!("{}\n", app.join(".git").display()),
    )
    .unwrap();

    let inventory = machine.inventory();

    assert_eq!(
        machine.lines(&inventory),
        [
            "app (dev/app)",
            "forged (dev/.worktrees/forged) BrokenLink dev/.worktrees/forged/fix",
        ]
    );
}

#[test]
fn should_read_nothing_through_a_trapped_git_entry() {
    let machine = Machine::new();
    let secret = machine.folder("secret");
    fs::write(secret.join("HEAD"), "ref: refs/heads/secret\n").unwrap();
    let traps = machine.folder("dev/.worktrees/trap");
    let trap = |name: &str| machine.folder(&format!("dev/.worktrees/trap/{name}"));
    Command::new("mkfifo")
        .arg(trap("fifo").join(".git"))
        .status()
        .unwrap();
    symlink(secret.join("HEAD"), trap("link").join(".git")).unwrap();
    fs::write(trap("huge").join(".git"), "gitdir: x".repeat(10_000)).unwrap();
    let pointer = format!("gitdir: {}\n", secret.display());
    fs::write(trap("outside").join(".git"), pointer).unwrap();
    assert!(traps.exists());

    let inventory = machine.inventory();

    let checkouts = &inventory.projects[0].checkouts;
    assert_eq!(checkouts.len(), 4);
    for checkout in checkouts {
        assert_eq!(checkout.kind, CheckoutKind::BrokenLink, "{checkout:?}");
        assert_eq!(checkout.branch, None);
    }
}

#[test]
fn should_keep_nothing_of_an_origin_address() {
    let machine = Machine::new();
    machine.clone_of("dev/app", "https://me:s3cr3t-token@github.com/me/app.git");

    let inventory = machine.inventory();

    assert!(!format!("{inventory:?}").contains("s3cr3t"));
}
