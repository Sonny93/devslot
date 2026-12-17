//! The check on services that could run on a shared server.

use super::finding::{Check, Finding, Level};
use crate::shared::candidate::{SharedCandidate, Verdict};

/// Says, for each service that looks like a shared database, what is missing
/// (the `scale` line) or why it cannot be shared. Both are for information
/// only: a service that does not opt in keeps its own container.
pub fn check_shared_candidates(candidates: &[SharedCandidate]) -> Vec<Finding> {
    candidates.iter().filter_map(finding_of).collect()
}

fn finding_of(candidate: &SharedCandidate) -> Option<Finding> {
    let message = match &candidate.verdict {
        Verdict::Eligible(_) => return None,
        Verdict::NeedsScaleLine(shared) => format!(
            "{} could run on one {} server shared by every instance of this machine: add `scale: ${{{}:-1}}` to the service",
            candidate.service,
            shared.family.word(),
            shared.scale_variable
        ),
        Verdict::Refused(reasons) => format!(
            "{} stays in its own container: {}",
            candidate.service,
            reasons.join("; ")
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
            user_variable: "DB_USER".to_owned(),
            password_variable: "DB_PASSWORD".to_owned(),
            database_variable: "DB_NAME".to_owned(),
            is_active: true,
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
}
