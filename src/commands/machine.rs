//! What the commands that know the registry share: where the files live, the
//! current checkout, and the environment of a registered instance.

use crate::checkout::Checkout;
use crate::cli::exit_code;
use crate::commands::gone_instance::is_gone;
use crate::compose::runner::ComposeTarget;
use crate::compose::selection::select_dev_compose;
use crate::environment::{InstanceEnvironment, build_environment, compose_file_paths};
use crate::error::ToolError;
use crate::paths::DevslotPaths;
use crate::project_config::{EnvSetting, LOCAL_CONFIG_FILE, ProjectConfig};
use crate::registry::record::{InstanceRecord, Registry, normalize_path};
use crate::registry::store::RegistryStore;
use crate::shared::environment::{is_printable, with_shared_for_process};

/// The devslot files of this machine.
#[derive(Debug, Clone)]
pub struct Machine {
    /// The locations of the config and the registry.
    pub paths: DevslotPaths,
    /// The registry.
    pub store: RegistryStore,
}

impl Machine {
    /// The locations for this process.
    pub fn from_process() -> Result<Self, ToolError> {
        let paths = DevslotPaths::from_process()?;
        let store = RegistryStore::new(paths.clone());
        Ok(Self { paths, store })
    }
}

/// The checkout that holds the current folder.
pub fn locate_checkout() -> Result<Checkout, ToolError> {
    let directory = std::env::current_dir().map_err(ToolError::CurrentDirectory)?;
    Ok(Checkout::locate(&directory)?)
}

const UNKNOWN_INSTANCE_MESSAGE: &str = "ds: error: no instance is named";
const UNUSABLE_FOLDER_MESSAGE: &str = "the folder of this instance is gone";

/// Which checkout a command acts on.
#[derive(Debug)]
pub enum Target {
    /// The checkout to act on.
    Checkout(Checkout),
    /// The command was refused and said why; this is its exit code.
    Refused(u8),
}

/// The checkout of the instance called `instance`, or the one that holds the
/// current folder when no name is given. A name that no instance has, or whose
/// folder is gone, is refused with a message on stderr.
pub fn resolve_target(instance: Option<&str>) -> Result<Target, ToolError> {
    let Some(name) = instance else {
        return locate_checkout().map(Target::Checkout);
    };
    let machine = Machine::from_process()?;
    let registry = machine.store.read()?;
    let Some(record) = registry.instances.iter().find(|record| record.name == name) else {
        eprintln!("{UNKNOWN_INSTANCE_MESSAGE} {name}; ds ls lists the instances");
        return Ok(Target::Refused(exit_code::UNKNOWN_INSTANCE));
    };
    if is_gone(&record.path) {
        eprintln!(
            "ds: error: {name}: its folder {} no longer exists; to delete what is left of it: ds worktree rm --instance {name}",
            record.path.display()
        );
        return Ok(Target::Refused(exit_code::ERROR));
    }
    if !record.path.is_dir() {
        eprintln!("ds: error: {name}: {UNUSABLE_FOLDER_MESSAGE}");
        return Ok(Target::Refused(exit_code::ERROR));
    }
    let checkout = Checkout::locate(&record.path)?;
    if normalize_path(&checkout.root) != normalize_path(&record.path) {
        eprintln!("ds: error: {name}: {UNUSABLE_FOLDER_MESSAGE}");
        return Ok(Target::Refused(exit_code::ERROR));
    }
    Ok(Target::Checkout(checkout))
}

/// The registered instance called `name`, or the exit code of the refusal
/// (message printed) when there is none. For commands that need no checkout.
pub fn find_instance_by_name(registry: &Registry, name: &str) -> Result<InstanceRecord, u8> {
    registry
        .instances
        .iter()
        .find(|record| record.name == name)
        .cloned()
        .ok_or_else(|| {
            eprintln!("{UNKNOWN_INSTANCE_MESSAGE} {name}; ds ls lists the instances");
            exit_code::UNKNOWN_INSTANCE
        })
}

/// The environment of `instance` with every `[env]` value, for the processes
/// `ds run` starts.
pub fn load_environment(
    checkout: &Checkout,
    instance: &InstanceRecord,
) -> Result<InstanceEnvironment, ToolError> {
    build_for(checkout, instance, |_| true)
}

/// The environment `ds env` prints: the `[env]` values of the committed
/// `devslot.toml` are left out, because the output is meant for `eval` and
/// that file may come from a repository the user has not reviewed.
pub fn load_printable_environment(
    checkout: &Checkout,
    instance: &InstanceRecord,
) -> Result<InstanceEnvironment, ToolError> {
    build_for(checkout, instance, |setting| {
        setting.file == LOCAL_CONFIG_FILE || is_printable(setting)
    })
}

fn build_for(
    checkout: &Checkout,
    instance: &InstanceRecord,
    keeps: impl Fn(&EnvSetting) -> bool,
) -> Result<InstanceEnvironment, ToolError> {
    let config = ProjectConfig::load(&checkout.root)?;
    let selection = select_dev_compose(&checkout.root, config.compose_file.as_deref());
    let compose_files = compose_file_paths(&checkout.root, &selection);
    let settings: Vec<EnvSetting> = with_shared_for_process(&config.env, instance)
        .into_iter()
        .filter(keeps)
        .collect();
    Ok(build_environment(
        instance,
        compose_files.as_deref(),
        &settings,
    )?)
}

/// What the commands that act on a registered instance need.
pub struct InstanceContext {
    /// The merged project configuration.
    pub config: ProjectConfig,
    /// The environment of the instance, `[env]` values included.
    pub environment: InstanceEnvironment,
    /// The compose project the Docker commands act on.
    pub target: ComposeTarget,
    /// Whether the checkout has a dev compose file.
    pub has_compose_file: bool,
}

/// Loads the configuration of `checkout` and builds the Docker target and the
/// environment of `instance`.
pub fn load_instance_context(
    checkout: &Checkout,
    instance: &InstanceRecord,
) -> Result<InstanceContext, ToolError> {
    let config = ProjectConfig::load(&checkout.root)?;
    let selection = select_dev_compose(&checkout.root, config.compose_file.as_deref());
    let compose_files = compose_file_paths(&checkout.root, &selection);
    let settings = with_shared_for_process(&config.env, instance);
    let environment = build_environment(instance, compose_files.as_deref(), &settings)?;
    let target = ComposeTarget {
        project_name: instance.name.clone(),
        files: compose_files.clone().unwrap_or_default(),
        working_directory: checkout.root.clone(),
        environment: environment
            .variables
            .iter()
            .map(|variable| (variable.name.clone(), variable.value.clone()))
            .collect(),
    };
    Ok(InstanceContext {
        config,
        environment,
        target,
        has_compose_file: compose_files.is_some(),
    })
}
