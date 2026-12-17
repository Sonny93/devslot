#![allow(clippy::unwrap_used, clippy::expect_used)]
//! `ds describe` end to end: the real binary on a pretend machine, and what
//! `ds ls --json` and `ds info --json` then say about the description and the
//! ticket of each worktree.

mod support;

use std::sync::Arc;

use serde_json::Value;
use support::{Machine, Project};

const NOTION_TICKET: &str = "https://app.notion.com/p/432af51c3428813c9358fad5ac4ee5c5";

fn registered_project(machine: &Arc<Machine>) -> Project {
    let project = Project::from_scenario_on(machine, "template");
    project.initialize_git(".env\n");
    let run = project.run(&["run", "--", "true"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    project
}

fn name_of(project: &Project) -> String {
    let run = project.run(&["info", "--json"]);
    let info: Value = serde_json::from_str(&run.stdout).unwrap();
    info["name"].as_str().unwrap().to_owned()
}

fn listed_instance(project: &Project, name: &str) -> Value {
    let run = project.run(&["ls", "--json"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    let report: Value = serde_json::from_str(&run.stdout).unwrap();
    report["instances"]
        .as_array()
        .unwrap()
        .iter()
        .find(|instance| instance["name"] == name)
        .unwrap()
        .clone()
}

#[test]
fn should_store_the_description_and_the_ticket_and_print_them_back() {
    let project = registered_project(&Machine::with_test_slots());

    let run = project.run(&[
        "describe",
        "Fix the login redirect",
        "--ticket",
        NOTION_TICKET,
    ]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        run.stdout,
        format!(
            "Description: Fix the login redirect\nTicket:      {NOTION_TICKET} (app.notion.com)\n"
        )
    );
}

#[test]
fn should_print_the_stored_note_when_given_no_argument() {
    let project = registered_project(&Machine::with_test_slots());
    project.run(&["describe", "First subject"]);

    let run = project.run(&["describe"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        run.stdout,
        "Description: First subject\nTicket:      (none)\n"
    );
}

#[test]
fn should_refuse_a_ticket_that_is_not_a_plain_https_link_and_write_nothing() {
    let project = registered_project(&Machine::with_test_slots());
    project.run(&["describe", "Kept description"]);

    for ticket in [
        "http://app.notion.com/p/1",
        "javascript:alert(1)",
        "https://notion.so@evil.example/",
        "https://evil.example\\@app.notion.com/",
        "https://app.notion.com/p/1\nsecond line",
    ] {
        let run = project.run(&["describe", "Replaced", "--ticket", ticket]);

        assert_eq!(run.status, 1, "{ticket:?}: {}", run.stdout);
        assert!(run.stderr.contains("ds: error:"), "{ticket:?}");
    }
    let stored = project.run(&["describe"]);
    assert_eq!(
        stored.stdout,
        "Description: Kept description\nTicket:      (none)\n"
    );
}

#[test]
fn should_refuse_a_description_with_a_line_break_or_a_bidirectional_character() {
    let project = registered_project(&Machine::with_test_slots());

    for text in ["two\nlines", "evil\u{202E}text"] {
        let run = project.run(&["describe", text]);

        assert_eq!(run.status, 1, "{text:?}");
    }
}

#[test]
fn should_show_a_unicode_domain_in_punycode_in_the_listing() {
    let project = registered_project(&Machine::with_test_slots());
    let name = name_of(&project);

    project.run(&[
        "describe",
        "Homograph",
        "--ticket",
        "https://аррӏе.example/t",
    ]);

    let ticket = listed_instance(&project, &name)["ticket"].clone();
    assert!(ticket["host"].as_str().unwrap().starts_with("xn--"));
    assert!(ticket["url"].as_str().unwrap().starts_with("https://xn--"));
}

#[test]
fn should_carry_the_description_and_the_ticket_host_in_ls_and_info_json() {
    let project = registered_project(&Machine::with_test_slots());
    let name = name_of(&project);
    project.run(&[
        "describe",
        "Fix the login redirect",
        "--ticket",
        NOTION_TICKET,
    ]);

    let listed = listed_instance(&project, &name);
    let info: Value = serde_json::from_str(&project.run(&["info", "--json"]).stdout).unwrap();

    assert_eq!(listed["description"], "Fix the login redirect");
    assert_eq!(listed["ticket"]["host"], "app.notion.com");
    assert_eq!(listed["ticket"]["url"], NOTION_TICKET);
    assert_eq!(info["description"], "Fix the login redirect");
    assert_eq!(info["ticket"]["host"], "app.notion.com");
}

#[test]
fn should_list_null_for_a_worktree_with_no_description_and_offer_the_capability() {
    let project = registered_project(&Machine::with_test_slots());
    let name = name_of(&project);

    let run = project.run(&["ls", "--json"]);

    let report: Value = serde_json::from_str(&run.stdout).unwrap();
    assert!(
        report["capabilities"]
            .as_array()
            .unwrap()
            .contains(&Value::from("describe"))
    );
    let listed = listed_instance(&project, &name);
    assert_eq!(listed["description"], Value::Null);
    assert_eq!(listed["ticket"], Value::Null);
}

#[test]
fn should_keep_the_ticket_when_only_the_description_changes_and_clear_it_on_request() {
    let project = registered_project(&Machine::with_test_slots());
    project.run(&["describe", "First", "--ticket", NOTION_TICKET]);

    let kept = project.run(&["describe", "Second"]);
    let cleared = project.run(&["describe", "--clear-ticket"]);

    assert!(kept.stdout.contains(NOTION_TICKET));
    assert_eq!(cleared.stdout, "Description: Second\nTicket:      (none)\n");
}

#[test]
fn should_leave_the_other_worktrees_untouched_when_one_is_described() {
    let machine = Machine::with_test_slots();
    let first = registered_project(&machine);
    let second = registered_project(&machine);
    let second_name = name_of(&second);
    second.run(&["describe", "Second subject", "--ticket", NOTION_TICKET]);

    first.run(&["describe", "First subject"]);
    first.run(&["describe", "--clear-ticket"]);

    let listed = listed_instance(&second, &second_name);
    assert_eq!(listed["description"], "Second subject");
    assert_eq!(listed["ticket"]["url"], NOTION_TICKET);
}

#[test]
fn should_keep_the_note_when_the_checkout_is_registered_again() {
    let project = registered_project(&Machine::with_test_slots());
    project.run(&["describe", "Still here", "--ticket", NOTION_TICKET]);

    let run = project.run(&["ensure"]);

    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(
        project
            .run(&["describe"])
            .stdout
            .starts_with("Description: Still here\n")
    );
}

#[test]
fn should_exit_1_when_the_checkout_is_not_registered() {
    let project = Project::from_scenario("template");
    project.initialize_git(".env\n");

    let run = project.run(&["describe", "Nothing to attach to"]);

    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("not registered"));
}

#[test]
fn should_read_a_hand_edited_description_that_breaks_the_rules_as_absent() {
    let project = registered_project(&Machine::with_test_slots());
    let name = name_of(&project);
    project.run(&["describe", "Fine"]);
    let registry = project.machine().read_registry();
    project.machine().write_registry(&registry.replace(
        "description = \"Fine\"",
        "description = \"line one\\nline two\"\nticket = \"http://evil.example/\"",
    ));

    let listed = listed_instance(&project, &name);

    assert_eq!(listed["description"], Value::Null);
    assert_eq!(listed["ticket"], Value::Null);
}
