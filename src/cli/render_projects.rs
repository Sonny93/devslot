//! The `Projects` section of `ds ls`.

use std::fmt::Write;

use crate::inventory::CheckoutKind;
use crate::project_setup::SetupState;
use crate::report::{ListReport, ListedCheckout, ListedLanding, ListedProject};
use crate::session_records::is_hidden_character;
use crate::shell_quote::shell_quote;

const HEADING: &str = "Projects";
const PARTIAL_LINE: &str = "Some folders were not read: this list is partial.";
const NO_BRANCH: &str = "-";

/// The projects that have something to show; the other repositories are
/// counted, or named with `with_all`. Empty without projects.
pub(super) fn render_projects(report: &ListReport, with_all: bool) -> String {
    if report.projects.is_empty() && !report.projects_partial {
        return String::new();
    }
    let (shown, others): (Vec<&ListedProject>, Vec<&ListedProject>) = report
        .projects
        .iter()
        .partition(|project| with_all || has_something_to_show(project));
    let mut output = format!("\n{HEADING}\n");
    for project in shown {
        output.push_str(&render_project(project));
    }
    if !others.is_empty() {
        let noun = if others.len() == 1 {
            "repository"
        } else {
            "repositories"
        };
        let _ = writeln!(
            output,
            "  and {} other {noun}; ds ls --all lists them",
            others.len()
        );
    }
    if report.projects_partial {
        let _ = writeln!(output, "  {PARTIAL_LINE}");
    }
    output
}

fn has_something_to_show(project: &ListedProject) -> bool {
    project.state.is_some() || !project.checkouts.is_empty()
}

fn render_project(project: &ListedProject) -> String {
    let state = match project.state {
        Some(SetupState::Ready) => "  ready",
        Some(SetupState::ToConfigure) => "  to configure",
        None => "",
    };
    let mut output = format!(
        "  {}{state}  {}\n",
        visible(&project.name),
        visible(&project.path)
    );
    if let Some(landing) = &project.last_landing {
        output.push_str(&render_landing(landing));
    }
    for checkout in &project.checkouts {
        output.push_str(&render_checkout(checkout));
    }
    output
}

fn render_landing(landing: &ListedLanding) -> String {
    format!(
        "    last landing {}: {} onto {}, base={} remote-branch={}\n",
        visible(&landing.date),
        visible(&landing.branch),
        visible(&landing.target),
        visible(&landing.base),
        visible(&landing.remote_branch)
    )
}

fn render_checkout(checkout: &ListedCheckout) -> String {
    let kind = match checkout.kind {
        CheckoutKind::Worktree => "worktree",
        CheckoutKind::Clone => "clone",
        CheckoutKind::Leftover => "leftover",
        CheckoutKind::BrokenLink => "broken link",
    };
    let branch = checkout.branch.as_deref().unwrap_or(NO_BRANCH);
    let mut output = format!(
        "    {kind:<11}  {}  {}",
        visible(&checkout.path),
        visible(branch)
    );
    if let Some(instance) = &checkout.instance {
        let _ = write!(output, "  (instance {})", visible(instance));
    }
    output.push('\n');
    if checkout.kind == CheckoutKind::BrokenLink {
        output.push_str(&render_repair(checkout));
    }
    output
}

/// What may mend a broken link, when running it cannot harm another worktree.
fn render_repair(checkout: &ListedCheckout) -> String {
    if let Some(owner) = &checkout.record_owner {
        return format!(
            "                 it may hold work; no repair: it could take the record of {}\n",
            visible(owner)
        );
    }
    if checkout.is_repairable == Some(false) {
        return "                 it may hold work; no repair: its .git file is unclear\n"
            .to_owned();
    }
    if has_hidden_character(&checkout.path) {
        return String::new();
    }
    format!(
        "                 it may hold work; try: git worktree repair {}\n",
        shell_quote(&checkout.path)
    )
}

fn has_hidden_character(text: &str) -> bool {
    text.chars().any(is_hidden_character)
}

/// The text with the characters that could rewrite the line shown escaped.
fn visible(text: &str) -> String {
    text.chars()
        .map(|character| {
            if is_hidden_character(character) {
                character.escape_unicode().to_string()
            } else {
                character.to_string()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::report::{CAPABILITIES, UiReport};

    fn project(name: &str, state: Option<SetupState>) -> ListedProject {
        ListedProject {
            name: name.to_owned(),
            path: format!("/code/{name}"),
            state,
            is_ambiguous: false,
            last_landing: None,
            checkouts: Vec::new(),
        }
    }

    fn report(projects: Vec<ListedProject>, projects_partial: bool) -> ListReport {
        ListReport {
            version: 1,
            capabilities: CAPABILITIES.to_vec(),
            ui: UiReport {
                state: None,
                port: 19999,
                url: String::new(),
            },
            shared: Vec::new(),
            kept_worktrees: Vec::new(),
            instances: Vec::new(),
            projects,
            projects_partial,
        }
    }

    fn checkout(kind: CheckoutKind, path: &str) -> ListedCheckout {
        ListedCheckout {
            id: "id".to_owned(),
            kind,
            path: path.to_owned(),
            branch: None,
            instance: None,
            is_repairable: None,
            record_owner: None,
        }
    }

    fn app() -> ListedProject {
        ListedProject {
            last_landing: Some(ListedLanding {
                date: "2026-12-22".to_owned(),
                branch: "work".to_owned(),
                target: "main".to_owned(),
                base: "pushed".to_owned(),
                remote_branch: "kept(network)".to_owned(),
            }),
            checkouts: vec![
                ListedCheckout {
                    branch: Some("main".to_owned()),
                    instance: Some("app".to_owned()),
                    ..checkout(CheckoutKind::Worktree, "/code/app")
                },
                checkout(CheckoutKind::BrokenLink, "/code/.worktrees/app/lost one"),
            ],
            ..project("app", Some(SetupState::Ready))
        }
    }

    #[test]
    fn should_show_the_projects_and_count_the_repositories_with_nothing_to_show() {
        let projects = vec![app(), project("notes", None)];

        let text = render_projects(&report(projects, false), false);

        assert_eq!(
            text,
            "\nProjects\n\
             \x20 app  ready  /code/app\n\
             \x20   last landing 2026-12-22: work onto main, base=pushed remote-branch=kept(network)\n\
             \x20   worktree     /code/app  main  (instance app)\n\
             \x20   broken link  /code/.worktrees/app/lost one  -\n\
             \x20                it may hold work; try: git worktree repair '/code/.worktrees/app/lost one'\n\
             \x20 and 1 other repository; ds ls --all lists them\n"
        );
    }

    #[test]
    fn should_name_every_repository_and_say_the_list_is_partial_when_asked_and_cut() {
        let projects = vec![project("notes", None)];

        let text = render_projects(&report(projects, true), true);

        assert_eq!(
            text,
            "\nProjects\n  notes  /code/notes\n  Some folders were not read: this list is partial.\n"
        );
    }

    #[test]
    fn should_escape_a_path_that_could_rewrite_the_line_and_offer_no_command_for_it() {
        let projects = vec![ListedProject {
            checkouts: vec![checkout(
                CheckoutKind::BrokenLink,
                "/code/a\u{1b}[2K\u{202e}b",
            )],
            ..project("app", None)
        }];

        let text = render_projects(&report(projects, false), false);

        assert!(
            !text.contains('\u{1b}') && !text.contains('\u{202e}'),
            "{text:?}"
        );
        assert!(!text.contains("git worktree repair"), "{text:?}");
    }

    #[test]
    fn should_offer_no_repair_that_could_take_the_record_of_another_worktree() {
        let projects = vec![ListedProject {
            checkouts: vec![ListedCheckout {
                is_repairable: Some(false),
                record_owner: Some("/code/.worktrees/app/feature".to_owned()),
                ..checkout(CheckoutKind::BrokenLink, "/code/.worktrees/app/copy")
            }],
            ..project("app", None)
        }];

        let text = render_projects(&report(projects, false), false);

        assert!(!text.contains("git worktree repair"), "{text:?}");
        assert!(
            text.contains("record of /code/.worktrees/app/feature"),
            "{text:?}"
        );
    }
}
