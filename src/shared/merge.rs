//! Keeping what the registry assigned while the compose file is read again.

use super::candidate::SharedCandidate;
use super::model::{SharedAssignment, SharedUse};

/// The uses an entry holds after a registration: each eligible service with
/// the assignment it already had, and every other use that still holds a
/// database, kept inactive so the removal of the instance still drops it.
/// `None` candidates (Docker could not read the compose file) and unknown ones
/// leave the uses as they are: not knowing is no reason to switch sharing off.
pub fn merge_uses(
    existing: &[SharedUse],
    candidates: Option<&[SharedCandidate]>,
) -> Vec<SharedUse> {
    let Some(candidates) =
        candidates.filter(|found| !found.iter().any(SharedCandidate::is_unknown))
    else {
        return existing.to_vec();
    };
    let mut merged: Vec<SharedUse> = candidates
        .iter()
        .filter_map(SharedCandidate::eligible_use)
        .map(|found| SharedUse {
            assignment: assignment_of(existing, found),
            ..found.clone()
        })
        .collect();
    for known in existing {
        let is_carried_over = known.assignment.is_none()
            || merged
                .iter()
                .any(|shared| shared.assignment == known.assignment);
        if is_carried_over {
            continue;
        }
        let service = service_of(known);
        let is_name_taken = merged.iter().any(|shared| shared.service == service);
        merged.push(SharedUse {
            service: if is_name_taken {
                retired_name(service, &known.image)
            } else {
                service.to_owned()
            },
            is_active: false,
            ..known.clone()
        });
    }
    merged.sort_by(|first, second| first.service.cmp(&second.service));
    merged
}

/// The assignment `found` already had for its exact image: another image is
/// another server, and the old database stays listed until the removal.
fn assignment_of(existing: &[SharedUse], found: &SharedUse) -> Option<SharedAssignment> {
    existing
        .iter()
        .filter(|known| known.image == found.image && service_of(known) == found.service)
        .find_map(|known| known.assignment.clone())
}

/// `@` is not allowed in a compose service name, so this cannot collide.
fn retired_name(service: &str, image: &str) -> String {
    format!("{service}@{image}")
}

fn service_of(shared: &SharedUse) -> &str {
    shared
        .service
        .split_once('@')
        .map_or(shared.service.as_str(), |(service, _)| service)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::candidate::Verdict;
    use crate::shared::model::{Access, DatabaseAccess, ServiceVariables, SharedFamily};

    fn shared(service: &str, assignment: Option<SharedAssignment>) -> SharedUse {
        SharedUse {
            service: service.to_owned(),
            image: "postgres:18".to_owned(),
            family: SharedFamily::Postgres,
            port_variable: "DB_PORT".to_owned(),
            scale_variable: "POSTGRES_SCALE".to_owned(),
            service_variables: ServiceVariables::Postgres {
                user: "DB_USER".to_owned(),
                password: "DB_PASSWORD".to_owned(),
                database: "DB_NAME".to_owned(),
            },
            is_active: true,
            has_test_database: false,
            assignment,
        }
    }

    fn assignment() -> SharedAssignment {
        SharedAssignment {
            server: "devslot-postgres-18".to_owned(),
            port: 20001,
            is_created: true,
            access: Access::Database(DatabaseAccess {
                database: "app".to_owned(),
                role: "ds_app".to_owned(),
                test: None,
            }),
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

    #[test]
    fn should_leave_the_uses_alone_when_the_uninterpolated_model_cannot_be_read() {
        let existing = [shared("postgres", Some(assignment()))];
        let found = [candidate(shared("postgres", None), |_| {
            Verdict::Unknown("unreadable")
        })];

        assert_eq!(merge_uses(&existing, Some(&found)), existing);
    }

    #[test]
    fn should_keep_the_old_database_aside_when_the_image_changes() {
        let existing = [shared("postgres", Some(assignment()))];
        let upgraded = SharedUse {
            image: "postgres:19".to_owned(),
            ..shared("postgres", None)
        };
        let candidate = SharedCandidate {
            service: "postgres".to_owned(),
            image: "postgres:19".to_owned(),
            verdict: Verdict::Eligible(upgraded),
        };

        let merged = merge_uses(&existing, Some(&[candidate]));
        let restored = merge_uses(
            &merged,
            Some(&[SharedCandidate {
                service: "postgres".to_owned(),
                image: "postgres:18".to_owned(),
                verdict: Verdict::Eligible(shared("postgres", None)),
            }]),
        );

        assert_eq!(merged[0].assignment, None);
        assert_eq!(merged[1].service, "postgres@postgres:18");
        assert!(!merged[1].is_active);
        assert_eq!(merged[1].assignment, Some(assignment()));
        assert_eq!(restored, existing);
    }
}
