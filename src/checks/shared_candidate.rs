//! The check on services that could run on a shared server.

use super::finding::{Check, Finding, Level};
use crate::shared::candidate::{SharedCandidate, Verdict};
use crate::shared::model::{ServiceVariables, SharedUse};

/// The text of a compose file that is not the dev compose.
pub struct OtherComposeFile {
    /// Its name, relative to the checkout root.
    pub name: String,
    /// Its content, read as text and never run.
    pub text: String,
}

/// Says, for each service that looks like a shared database, what is missing
/// (the `scale` line) or why it cannot be shared. Both are for information
/// only: a service that does not opt in keeps its own container.
pub fn check_shared_candidates(candidates: &[SharedCandidate]) -> Vec<Finding> {
    candidates.iter().filter_map(finding_of).collect()
}

/// Warns about each other compose file that publishes the port of a shareable
/// service: `.env` gives it the port of the shared server, already taken.
pub fn check_shared_port_published(
    candidates: &[SharedCandidate],
    others: &[OtherComposeFile],
) -> Vec<Finding> {
    candidates
        .iter()
        .filter_map(|candidate| match &candidate.verdict {
            Verdict::Eligible(shared) => Some(shared),
            Verdict::NeedsScaleLine(_) | Verdict::Refused(_) | Verdict::Unknown(_) => None,
        })
        .flat_map(|shared| published_findings(shared, others))
        .collect()
}

fn published_findings(shared: &SharedUse, others: &[OtherComposeFile]) -> Vec<Finding> {
    let web = match &shared.service_variables {
        ServiceVariables::Mailpit { web_port } => {
            Some(web_port).zip(shared.family.web_container_port())
        }
        ServiceVariables::Postgres { .. } => None,
    };
    std::iter::once((&shared.port_variable, shared.family.container_port()))
        .chain(web)
        .flat_map(|(variable, target)| findings_of_port(shared, variable, target, others))
        .collect()
}

fn findings_of_port(
    shared: &SharedUse,
    variable: &str,
    target: u16,
    others: &[OtherComposeFile],
) -> Vec<Finding> {
    others
        .iter()
        .filter(|file| {
            file.text
                .lines()
                .any(|line| publishes(line, variable, target))
        })
        .map(|file| {
            let message = format!(
                "{} publishes {variable}, which points at the shared server once {} is shared: starting this file would try to take that port",
                file.name, shared.service
            );
            Finding::new(Level::Warning, Check::SharedPortPublished, message)
                .in_file(&file.name)
                .in_service(&shared.service)
        })
        .collect()
}

/// Whether the compose line publishes `variable` as the host port of `target`,
/// in the short syntax (`${VAR}:5432`) or the long one (`published: ${VAR}`).
fn publishes(line: &str, variable: &str, target: u16) -> bool {
    let line = line.trim();
    let line = line.strip_prefix("- ").map_or(line, str::trim_start);
    if line.starts_with('#') {
        return false;
    }
    let Some(after) = after_reference(line, variable) else {
        return false;
    };
    line.starts_with("published:") || after.contains(&format!(":{target}"))
}

/// What follows the first `${variable...}` or `$variable` of `line`.
fn after_reference<'line>(line: &'line str, variable: &str) -> Option<&'line str> {
    line.match_indices('$').find_map(|(start, _)| {
        let name = &line[start + 1..];
        let name = name.strip_prefix('{').unwrap_or(name);
        let after = name.strip_prefix(variable)?;
        let is_longer_name = after
            .starts_with(|character: char| character.is_ascii_alphanumeric() || character == '_');
        (!is_longer_name).then_some(after)
    })
}

fn finding_of(candidate: &SharedCandidate) -> Option<Finding> {
    let message = match &candidate.verdict {
        Verdict::Eligible(_) => return None,
        Verdict::NeedsScaleLine(shared) => format!(
            "{} could run on one {} server shared by every instance of this machine: add `scale: ${{{}:-1}}` to the service",
            candidate.service,
            shared.family.word(),
            shared.family.advised_scale_variable()
        ),
        Verdict::Refused(reasons) => format!(
            "{} stays in its own container: {}",
            candidate.service,
            reasons.join("; ")
        ),
        Verdict::Unknown(reason) => format!(
            "{} could not be checked for sharing ({reason}): what is already shared stays so",
            candidate.service
        ),
    };
    Some(Finding::new(Level::Info, Check::SharedCandidate, message).in_service(&candidate.service))
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::shared::model::{SharedFamily, SharedUse};

    fn candidate(verdict: Verdict) -> SharedCandidate {
        SharedCandidate {
            service: "postgres".to_owned(),
            image: "postgres:18".to_owned(),
            verdict,
        }
    }

    fn shared_use() -> SharedUse {
        SharedUse {
            service: "postgres".to_owned(),
            image: "postgres:18".to_owned(),
            family: SharedFamily::Postgres,
            port_variable: "DB_PORT".to_owned(),
            scale_variable: "POSTGRES_SCALE".to_owned(),
            service_variables: crate::shared::model::ServiceVariables::Postgres {
                user: "DB_USER".to_owned(),
                password: "DB_PASSWORD".to_owned(),
                database: "DB_NAME".to_owned(),
            },
            is_active: true,
            has_test_database: false,
            assignment: None,
        }
    }

    #[test]
    fn should_report_nothing_when_the_service_already_opts_in() {
        let findings = check_shared_candidates(&[candidate(Verdict::Eligible(shared_use()))]);

        assert_eq!(findings, Vec::new());
    }

    #[test]
    fn should_ask_for_the_scale_line_when_it_is_the_only_thing_missing() {
        let findings = check_shared_candidates(&[candidate(Verdict::NeedsScaleLine(shared_use()))]);

        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].level, Level::Info);
        assert!(findings[0].message.contains("scale: ${POSTGRES_SCALE:-1}"));
        assert_eq!(findings[0].service.as_deref(), Some("postgres"));
    }

    #[test]
    fn should_give_every_reason_when_the_service_is_refused() {
        let reasons = vec!["it has a build".to_owned(), "it has a command".to_owned()];

        let findings = check_shared_candidates(&[candidate(Verdict::Refused(reasons))]);

        assert!(
            findings[0]
                .message
                .contains("it has a build; it has a command")
        );
    }

    fn other(text: &str) -> OtherComposeFile {
        OtherComposeFile {
            name: "compose.yml".to_owned(),
            text: text.to_owned(),
        }
    }

    #[test]
    fn should_warn_when_another_compose_file_publishes_the_shared_port() {
        let candidates = [candidate(Verdict::Eligible(shared_use()))];
        let port = shared_use().port_variable;

        for line in [
            format!("      - \"${{{port}:-5432}}:5432\""),
            format!("      - 127.0.0.1:${port}:5432"),
            format!("        published: ${{{port}}}"),
            format!("      - published: ${{{port}}}"),
        ] {
            let findings = check_shared_port_published(&candidates, &[other(&line)]);

            assert_eq!(findings.len(), 1, "{line}");
            assert_eq!(findings[0].check, Check::SharedPortPublished);
        }
    }

    #[test]
    fn should_stay_silent_when_the_other_compose_file_does_not_take_the_shared_port() {
        let candidates = [candidate(Verdict::Eligible(shared_use()))];
        let port = shared_use().port_variable;

        for line in [
            format!("      # - ${{{port}}}:5432"),
            format!("      - ${{{port}_TEST}}:5432"),
            format!("      DATABASE_URL: postgres://db:${{{port}}}/app"),
            "      - \"5432:5432\"".to_owned(),
        ] {
            let findings = check_shared_port_published(&candidates, &[other(&line)]);

            assert_eq!(findings, Vec::new(), "{line}");
        }
    }
}
