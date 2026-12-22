//! A fake systemd user manager that keeps its units in memory, for the tests
//! of the commands that start and stop apps.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use super::{
    ActiveState, StartOutcome, UnitDetails, UnitError, UnitManager, UnitSpec, UnitState,
    is_app_unit,
};

/// The since, memory and exit status of a fake unit.
type ExtraDetails = (Option<u64>, Option<u64>, Option<i32>);

/// Units held in memory; every call is recorded in order.
pub struct FakeUnits {
    is_reachable: Cell<bool>,
    units: RefCell<BTreeMap<String, UnitState>>,
    calls: RefCell<Vec<String>>,
    specs: RefCell<Vec<UnitSpec>>,
    state_of_new_units: Cell<ActiveState>,
    is_stop_failing: Cell<bool>,
    stop_count: Cell<u32>,
    first_failing_stop: Cell<Option<u32>>,
    unit_started_again_after_first_stop: RefCell<Option<String>>,
    logs: RefCell<String>,
    extras: RefCell<BTreeMap<String, ExtraDetails>>,
    is_details_failing: Cell<bool>,
    stop_observer: StopObserver,
}

/// What a test runs at each stop, to see what had happened by then.
type StopObserver = RefCell<Option<Box<dyn Fn()>>>;

impl Default for FakeUnits {
    fn default() -> Self {
        Self {
            is_reachable: Cell::new(true),
            units: RefCell::default(),
            calls: RefCell::default(),
            specs: RefCell::default(),
            state_of_new_units: Cell::new(ActiveState::Active),
            is_stop_failing: Cell::new(false),
            stop_count: Cell::new(0),
            first_failing_stop: Cell::new(None),
            unit_started_again_after_first_stop: RefCell::default(),
            logs: RefCell::default(),
            extras: RefCell::default(),
            is_details_failing: Cell::new(false),
            stop_observer: RefCell::default(),
        }
    }
}

impl FakeUnits {
    /// A manager that cannot be reached.
    pub fn unreachable() -> Self {
        let fake = Self::default();
        fake.is_reachable.set(false);
        fake
    }

    /// A unit that runs.
    #[must_use]
    pub fn with_running(self, unit: &str) -> Self {
        self.insert(unit, ActiveState::Active, "success");
        self
    }

    /// A unit that ended on an error.
    #[must_use]
    pub fn with_failed(self, unit: &str) -> Self {
        self.insert(unit, ActiveState::Failed, "exit-code");
        self
    }

    /// A unit in the state `active` that ended with `result`.
    #[must_use]
    pub fn with_unit(self, unit: &str, active: ActiveState, result: &str) -> Self {
        self.insert(unit, active, result);
        self
    }

    /// What `details` adds to the state of `unit`: when it changed state, its
    /// memory and the exit status of its main process.
    #[must_use]
    pub fn with_details(
        self,
        unit: &str,
        since: Option<u64>,
        memory_bytes: Option<u64>,
        exit_status: Option<i32>,
    ) -> Self {
        self.extras
            .borrow_mut()
            .insert(unit.to_owned(), (since, memory_bytes, exit_status));
        self
    }

    /// Makes `details` fail, as a user manager that does not answer.
    #[must_use]
    pub fn with_failing_details(self) -> Self {
        self.is_details_failing.set(true);
        self
    }

    /// The state the units started from now on are in.
    #[must_use]
    pub fn starting_as(self, state: ActiveState) -> Self {
        self.state_of_new_units.set(state);
        self
    }

    /// What `recent_logs` answers.
    #[must_use]
    pub fn with_logs(self, logs: &str) -> Self {
        *self.logs.borrow_mut() = logs.to_owned();
        self
    }

    /// Makes every stop fail.
    #[must_use]
    pub fn with_failing_stop(self) -> Self {
        self.is_stop_failing.set(true);
        self
    }

    /// Makes the stops from the `number`th one (counted from 1) fail.
    #[must_use]
    pub fn with_failing_stop_from(self, number: u32) -> Self {
        self.first_failing_stop.set(Some(number));
        self
    }

    /// Starts `unit` again right after the first stop, as a `ds up` that
    /// runs while a removal goes on would.
    #[must_use]
    pub fn with_unit_started_again_after_first_stop(self, unit: &str) -> Self {
        *self.unit_started_again_after_first_stop.borrow_mut() = Some(unit.to_owned());
        self
    }

    /// Runs `observer` at each stop.
    #[must_use]
    pub fn observing_stops(self, observer: impl Fn() + 'static) -> Self {
        *self.stop_observer.borrow_mut() = Some(Box::new(observer));
        self
    }

    /// The calls so far, as `verb unit`.
    pub fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    /// The specs of the units started so far.
    pub fn specs(&self) -> Vec<UnitSpec> {
        self.specs.borrow().clone()
    }

    /// Whether the unit is held.
    pub fn holds(&self, unit: &str) -> bool {
        self.units.borrow().contains_key(unit)
    }

    fn insert(&self, unit: &str, active: ActiveState, result: &str) {
        self.units.borrow_mut().insert(
            unit.to_owned(),
            UnitState {
                is_loaded: true,
                active,
                result: result.to_owned(),
            },
        );
    }

    fn record(&self, verb: &str, unit: &str) {
        self.calls.borrow_mut().push(format!("{verb} {unit}"));
    }
}

impl UnitManager for FakeUnits {
    fn is_reachable(&self) -> bool {
        self.is_reachable.get()
    }

    fn start(&self, spec: &UnitSpec) -> Result<StartOutcome, UnitError> {
        self.record("start", &spec.unit);
        self.specs.borrow_mut().push(spec.clone());
        if self.holds(&spec.unit) {
            return Ok(StartOutcome::AlreadyLoaded);
        }
        self.insert(&spec.unit, self.state_of_new_units.get(), "exit-code");
        Ok(StartOutcome::Started)
    }

    fn state(&self, unit: &str) -> Result<UnitState, UnitError> {
        Ok(self
            .units
            .borrow()
            .get(unit)
            .cloned()
            .unwrap_or_else(UnitState::absent))
    }

    fn details(&self, units: &[String]) -> Result<Vec<UnitDetails>, UnitError> {
        self.record("details", &units.join(" "));
        if self.is_details_failing.get() {
            return Err(UnitError::Command {
                program: "systemctl",
                message: "did not answer in time".to_owned(),
            });
        }
        Ok(units
            .iter()
            .map(|unit| {
                let Some(state) = self.units.borrow().get(unit).cloned() else {
                    return UnitDetails::absent();
                };
                let (since, memory_bytes, exit_status) =
                    self.extras.borrow().get(unit).copied().unwrap_or_default();
                UnitDetails {
                    state,
                    since,
                    memory_bytes,
                    exit_status,
                }
            })
            .collect())
    }

    fn stop(&self, unit: &str) -> Result<(), UnitError> {
        self.record("stop", unit);
        if let Some(observer) = self.stop_observer.borrow().as_ref() {
            observer();
        }
        self.stop_count.set(self.stop_count.get() + 1);
        let is_failing_from_here = self
            .first_failing_stop
            .get()
            .is_some_and(|first| self.stop_count.get() >= first);
        if self.is_stop_failing.get() || is_failing_from_here {
            return Err(UnitError::Command {
                program: "systemctl",
                message: "refused".to_owned(),
            });
        }
        self.units.borrow_mut().remove(unit);
        let revived = self.unit_started_again_after_first_stop.take();
        if let Some(revived) = revived.filter(|_| self.stop_count.get() == 1) {
            self.insert(&revived, ActiveState::Active, "success");
        }
        Ok(())
    }

    fn reset_failed(&self, unit: &str) -> Result<(), UnitError> {
        self.record("reset-failed", unit);
        let is_failed = self
            .units
            .borrow()
            .get(unit)
            .is_some_and(UnitState::is_failed);
        if is_failed {
            self.units.borrow_mut().remove(unit);
        }
        Ok(())
    }

    fn limit_total_memory(&self, value: &str) -> Result<(), UnitError> {
        self.record("limit-total", value);
        Ok(())
    }

    fn app_units(&self) -> Result<Vec<String>, UnitError> {
        Ok(self
            .units
            .borrow()
            .keys()
            .filter(|unit| is_app_unit(unit))
            .cloned()
            .collect())
    }

    fn manager_path(&self) -> Option<String> {
        Some("/usr/bin".to_owned())
    }

    fn recent_logs(&self, _unit: &str, _lines: u32) -> String {
        self.logs.borrow().clone()
    }
}
