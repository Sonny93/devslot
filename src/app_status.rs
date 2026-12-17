//! The `app` field of `ds ls --json`: the state of the unit of each app, from
//! one question to systemd for every unit and the listeners one pass over
//! `/proc` already found.

use crate::app_unit::{ActiveState, UnitDetails, UnitManager, belongs_to_unit};
use crate::instance_processes::ListenerProcess;
use crate::kept_worktrees::utc_timestamp;
use crate::report::{AppFailure, AppField, AppReport, AppState};

/// What to know about an instance whose checkout has a `run` key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppProbe {
    /// The unit of the app.
    pub unit: String,
    /// The web port the app listens on, when `[web] port` names one.
    pub web_port: Option<u16>,
}

/// The `app` field of each instance, in order: absent for an instance without
/// a probe, unknown for all of them when systemd cannot answer.
pub fn app_fields(
    manager: &dyn UnitManager,
    probes: &[Option<AppProbe>],
    listeners: &[ListenerProcess],
) -> Vec<AppField> {
    let units = app_units_of(probes);
    if units.is_empty() {
        return probes.iter().map(|_| AppField::Absent).collect();
    }
    match manager.details(&units) {
        Ok(details) => fields_from(details, probes, listeners),
        Err(_) => unknown_fields(probes),
    }
}

/// The app fields, and what systemd says about one more unit asked in the
/// same question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statuses {
    /// The `app` field of each instance, in order.
    pub apps: Vec<AppField>,
    /// The details of the extra unit; `None` when systemd could not answer.
    pub extra: Option<UnitDetails>,
}

/// Like [`app_fields`], with `extra_unit` added to the one question to systemd,
/// so the extra unit costs no call: systemd is asked even when no app has a probe.
pub fn statuses(
    manager: &dyn UnitManager,
    probes: &[Option<AppProbe>],
    listeners: &[ListenerProcess],
    extra_unit: &str,
) -> Statuses {
    let mut units = app_units_of(probes);
    units.push(extra_unit.to_owned());
    let Ok(mut details) = manager.details(&units) else {
        return Statuses {
            apps: unknown_fields(probes),
            extra: None,
        };
    };
    let extra = details.pop();
    Statuses {
        apps: fields_from(details, probes, listeners),
        extra,
    }
}

fn app_units_of(probes: &[Option<AppProbe>]) -> Vec<String> {
    probes
        .iter()
        .flatten()
        .map(|probe| probe.unit.clone())
        .collect()
}

fn unknown_fields(probes: &[Option<AppProbe>]) -> Vec<AppField> {
    probes
        .iter()
        .map(|probe| {
            probe
                .as_ref()
                .map_or(AppField::Absent, |_| AppField::Unknown)
        })
        .collect()
}

fn fields_from(
    details: Vec<UnitDetails>,
    probes: &[Option<AppProbe>],
    listeners: &[ListenerProcess],
) -> Vec<AppField> {
    let mut details = details.into_iter();
    probes
        .iter()
        .map(|probe| {
            let probe = probe.as_ref()?;
            let unit_details = details.next().unwrap_or_else(UnitDetails::absent);
            Some(AppField::Known(report_of(&unit_details, probe, listeners)))
        })
        .map(|field| field.unwrap_or(AppField::Absent))
        .collect()
}

fn report_of(details: &UnitDetails, probe: &AppProbe, listeners: &[ListenerProcess]) -> AppReport {
    let state = state_of(details, probe, listeners);
    let is_alive = matches!(
        state,
        AppState::Running | AppState::Starting | AppState::Stopping
    );
    let failure = (state == AppState::Failed).then(|| failure_of(&details.state.result));
    AppReport {
        state,
        since: details.since.map(utc_timestamp),
        memory_bytes: details.memory_bytes.filter(|_| is_alive),
        failure,
        exit_status: details
            .exit_status
            .filter(|_| failure == Some(AppFailure::ExitCode)),
    }
}

fn state_of(details: &UnitDetails, probe: &AppProbe, listeners: &[ListenerProcess]) -> AppState {
    match details.state.active {
        ActiveState::Activating => AppState::Starting,
        ActiveState::Active if is_waiting_for_its_port(probe, listeners) => AppState::Starting,
        ActiveState::Active => AppState::Running,
        ActiveState::Deactivating => AppState::Stopping,
        ActiveState::Failed => AppState::Failed,
        ActiveState::Inactive => AppState::Stopped,
    }
}

fn is_waiting_for_its_port(probe: &AppProbe, listeners: &[ListenerProcess]) -> bool {
    let Some(port) = probe.web_port else {
        return false;
    };
    !listeners
        .iter()
        .any(|listener| listener.port == port && belongs_to_unit(&listener.cgroup, &probe.unit))
}

fn failure_of(result: &str) -> AppFailure {
    match result {
        "exit-code" => AppFailure::ExitCode,
        "signal" => AppFailure::Signal,
        "oom-kill" => AppFailure::OomKill,
        "timeout" => AppFailure::Timeout,
        "core-dump" => AppFailure::CoreDump,
        _ => AppFailure::Other,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::app_unit::testing::FakeUnits;

    const UNIT: &str = "devslot-app-app-1.service";
    const SINCE: u64 = 1_765_856_000;
    const SINCE_TEXT: &str = "2025-12-16T03:33:20Z";

    fn probe(web_port: Option<u16>) -> AppProbe {
        AppProbe {
            unit: UNIT.to_owned(),
            web_port,
        }
    }

    fn listener_of_the_unit(port: u16) -> ListenerProcess {
        ListenerProcess {
            port,
            pid: 7,
            comm: "node".to_owned(),
            cgroup: format!("0::/user.slice/user@1000.service/devslot.slice/{UNIT}\n"),
        }
    }

    fn report_of_one(
        units: &FakeUnits,
        app: Option<AppProbe>,
        listeners: &[ListenerProcess],
    ) -> AppField {
        app_fields(units, &[app], listeners).remove(0)
    }

    fn known(field: AppField) -> AppReport {
        match field {
            AppField::Known(report) => report,
            other => panic!("expected a report, got {other:?}"),
        }
    }

    #[test]
    fn should_leave_the_app_out_when_the_instance_has_no_run_key_and_not_ask_systemd() {
        let units = FakeUnits::default();

        let fields = app_fields(&units, &[None], &[]);

        assert_eq!(fields, vec![AppField::Absent]);
        assert_eq!(units.calls(), Vec::<String>::new());
    }

    #[test]
    fn should_say_running_with_the_since_and_the_memory_when_the_app_listens_on_its_port() {
        let units = FakeUnits::default().with_running(UNIT).with_details(
            UNIT,
            Some(SINCE),
            Some(38_797_312),
            Some(0),
        );

        let report = known(report_of_one(
            &units,
            Some(probe(Some(20_100))),
            &[listener_of_the_unit(20_100)],
        ));

        assert_eq!(
            report,
            AppReport {
                state: AppState::Running,
                since: Some(SINCE_TEXT.to_owned()),
                memory_bytes: Some(38_797_312),
                failure: None,
                exit_status: None,
            }
        );
    }

    #[test]
    fn should_say_starting_when_the_unit_is_active_but_nothing_of_it_listens_on_the_web_port() {
        let units = FakeUnits::default().with_running(UNIT);
        let somebody_else = ListenerProcess {
            cgroup: "0::/user.slice/user@1000.service/app.slice/other.service\n".to_owned(),
            ..listener_of_the_unit(20_100)
        };

        let report = known(report_of_one(
            &units,
            Some(probe(Some(20_100))),
            &[somebody_else],
        ));

        assert_eq!(report.state, AppState::Starting);
    }

    #[test]
    fn should_say_running_without_a_web_port_as_soon_as_the_unit_is_active() {
        let units = FakeUnits::default().with_running(UNIT);

        assert_eq!(
            known(report_of_one(&units, Some(probe(None)), &[])).state,
            AppState::Running
        );
    }

    #[test]
    fn should_say_starting_while_the_unit_is_activating() {
        let units = FakeUnits::default().with_unit(UNIT, ActiveState::Activating, "success");

        assert_eq!(
            known(report_of_one(&units, Some(probe(None)), &[])).state,
            AppState::Starting
        );
    }

    #[test]
    fn should_say_stopping_while_the_unit_is_deactivating() {
        let units = FakeUnits::default().with_unit(UNIT, ActiveState::Deactivating, "success");

        let report = known(report_of_one(&units, Some(probe(None)), &[]));

        assert_eq!(report.state, AppState::Stopping);
    }

    #[test]
    fn should_say_stopped_without_since_when_systemd_does_not_hold_the_unit() {
        let units = FakeUnits::default();

        let report = known(report_of_one(&units, Some(probe(Some(20_100))), &[]));

        assert_eq!(
            report,
            AppReport {
                state: AppState::Stopped,
                since: None,
                memory_bytes: None,
                failure: None,
                exit_status: None,
            }
        );
    }

    #[test]
    fn should_give_the_exit_status_of_an_app_that_failed_with_an_exit_code() {
        let units = FakeUnits::default()
            .with_unit(UNIT, ActiveState::Failed, "exit-code")
            .with_details(UNIT, Some(SINCE), Some(1_000), Some(3));

        let report = known(report_of_one(&units, Some(probe(None)), &[]));

        assert_eq!(report.state, AppState::Failed);
        assert_eq!(report.failure, Some(AppFailure::ExitCode));
        assert_eq!(report.exit_status, Some(3));
        assert_eq!(report.memory_bytes, None);
    }

    #[test]
    fn should_not_give_an_exit_status_for_an_app_killed_by_the_memory_ceiling() {
        let units = FakeUnits::default()
            .with_unit(UNIT, ActiveState::Failed, "oom-kill")
            .with_details(UNIT, Some(SINCE), None, Some(0));

        let report = known(report_of_one(&units, Some(probe(None)), &[]));

        assert_eq!(report.failure, Some(AppFailure::OomKill));
        assert_eq!(report.exit_status, None);
    }

    #[test]
    fn should_name_other_when_systemd_gives_an_unknown_result() {
        assert_eq!(failure_of("watchdog"), AppFailure::Other);
        assert_eq!(failure_of("signal"), AppFailure::Signal);
        assert_eq!(failure_of("timeout"), AppFailure::Timeout);
        assert_eq!(failure_of("core-dump"), AppFailure::CoreDump);
    }

    #[test]
    fn should_say_unknown_for_every_app_when_systemd_cannot_answer() {
        let units = FakeUnits::default().with_failing_details();

        let fields = app_fields(&units, &[Some(probe(None)), None], &[]);

        assert_eq!(fields, vec![AppField::Unknown, AppField::Absent]);
    }

    #[test]
    fn should_ask_systemd_once_for_all_the_units() {
        let units = FakeUnits::default();
        let second = Some(AppProbe {
            unit: "devslot-app-app-2.service".to_owned(),
            web_port: None,
        });

        app_fields(&units, &[Some(probe(None)), None, second], &[]);

        assert_eq!(
            units.calls(),
            vec!["details devslot-app-app-1.service devslot-app-app-2.service".to_owned()]
        );
    }

    #[test]
    fn should_ask_for_the_extra_unit_in_the_same_call_as_the_apps() {
        let units = FakeUnits::default();

        let found = statuses(
            &units,
            &[Some(probe(None)), None],
            &[],
            "devslot-ui.service",
        );

        assert_eq!(
            units.calls(),
            vec!["details devslot-app-app-1.service devslot-ui.service".to_owned()]
        );
        assert_eq!(found.apps.len(), 2);
        assert!(found.extra.is_some());
    }

    #[test]
    fn should_ask_systemd_for_the_extra_unit_when_no_instance_has_a_probe() {
        let units = FakeUnits::default();

        let found = statuses(&units, &[None], &[], "devslot-ui.service");

        assert_eq!(units.calls(), vec!["details devslot-ui.service".to_owned()]);
        assert_eq!(found.apps, vec![AppField::Absent]);
    }

    #[test]
    fn should_give_no_extra_details_and_unknown_apps_when_systemd_cannot_answer() {
        let units = FakeUnits::default().with_failing_details();

        let found = statuses(&units, &[Some(probe(None))], &[], "devslot-ui.service");

        assert_eq!(found.apps, vec![AppField::Unknown]);
        assert_eq!(found.extra, None);
    }
}
