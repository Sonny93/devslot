//! Keeping what the registry assigned while the compose file is read again.

use super::candidate::SharedCandidate;
use super::model::SharedUse;

/// The uses an entry holds after a registration: each eligible service with
/// the assignment it already had, and every other use that still holds a
/// database, kept inactive so the removal of the instance still drops it.
/// `None` candidates (Docker could not read the compose file) leave the uses
/// as they are.
pub fn merge_uses(
    existing: &[SharedUse],
    candidates: Option<&[SharedCandidate]>,
) -> Vec<SharedUse> {
    let Some(candidates) = candidates else {
        return existing.to_vec();
    };
    let mut merged: Vec<SharedUse> = candidates
        .iter()
        .filter_map(SharedCandidate::eligible_use)
        .map(|found| SharedUse {
            assignment: existing
                .iter()
                .find(|known| known.service == found.service)
                .and_then(|known| known.assignment.clone()),
            ..found.clone()
        })
        .collect();
    for known in existing {
        let is_replaced = merged.iter().any(|shared| shared.service == known.service);
        if !is_replaced && known.assignment.is_some() {
            merged.push(SharedUse {
                is_active: false,
                ..known.clone()
            });
        }
    }
    merged.sort_by(|first, second| first.service.cmp(&second.service));
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::candidate::Verdict;
    use crate::shared::model::{SharedAssignment, SharedFamily};

    fn shared(service: &str, assignment: Option<SharedAssignment>) -> SharedUse {
        SharedUse {
            service: service.to_owned(),
            image: "postgres:18".to_owned(),
            family: SharedFamily::Postgres,
            port_variable: "DB_PORT".to_owned(),
            scale_variable: "POSTGRES_SCALE".to_owned(),
            user_variable: "DB_USER".to_owned(),
            password_variable: "DB_PASSWORD".to_owned(),
            database_variable: "DB_NAME".to_owned(),
            is_active: true,
            assignment,
        }
    }

    fn assignment() -> SharedAssignment {
        SharedAssignment {
            server: "devslot-postgres-18".to_owned(),
            port: 20001,
            database: "app".to_owned(),
            role: "ds_app".to_owned(),
            is_created: true,
        }
    }

    fn candidate(use_found: SharedUse, verdict: fn(SharedUse) -> Verdict) -> SharedCandidate {
        SharedCandidate {
            service: use_found.service.clone(),
            image: use_found.image.clone(),
            verdict: verdict(use_found),
        }
    }

    #[test]
    fn should_keep_the_assignment_of_a_service_that_is_still_eligible() {
        let existing = [shared("postgres", Some(assignment()))];
        let found = [candidate(shared("postgres", None), Verdict::Eligible)];

        let merged = merge_uses(&existing, Some(&found));

        assert_eq!(merged[0].assignment, Some(assignment()));
    }

    #[test]
    fn should_keep_a_database_inactive_when_the_service_is_no_longer_eligible() {
        let existing = [shared("postgres", Some(assignment()))];
        let found = [candidate(shared("postgres", None), |_| {
            Verdict::Refused(vec!["x".to_owned()])
        })];

        let merged = merge_uses(&existing, Some(&found));

        assert_eq!(merged.len(), 1);
        assert!(!merged[0].is_active);
        assert!(!merged[0].is_switched());
    }

    #[test]
    fn should_forget_a_use_that_never_got_a_database() {
        let existing = [shared("postgres", None)];

        assert_eq!(merge_uses(&existing, Some(&[])), Vec::new());
    }

    #[test]
    fn should_leave_the_uses_alone_when_the_compose_file_was_not_read() {
        let existing = [shared("postgres", Some(assignment()))];

        assert_eq!(merge_uses(&existing, None), existing);
    }
}
