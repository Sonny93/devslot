//! Which services of a compose file a shared server can replace, and why the
//! others cannot. Read from the probed model and the model left uninterpolated:
//! never from the repository's own code.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Deserializer};

use super::model::{ServiceVariables, SharedFamily, SharedUse};
use super::names::exact_tag;
use super::test_database::{TestFiles, init_refusal, is_init_target};
use crate::compose::model::{ComposeConfig, Service};
use crate::compose::probe::ProbedCompose;
use crate::project_config::is_valid_variable_name;
use crate::reserved_names::is_reserved;

const USER_KEY: &str = "POSTGRES_USER";
const PASSWORD_KEY: &str = "POSTGRES_PASSWORD";
const DATABASE_KEY: &str = "POSTGRES_DB";
const SERVER_KEY_PREFIX: &str = "POSTGRES_";
const MAILBOX_KEY_PREFIX: &str = "MP_";
/// The settings the shared mailpit server always sets itself.
const MAILBOX_SERVER_KEYS: [&str; 2] = ["MP_SMTP_AUTH_ACCEPT_ANY", "MP_SMTP_AUTH_ALLOW_INSECURE"];

/// What a service needs to be shared, or the reasons it cannot be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Everything is in place: the service opts in with its `scale` line.
    Eligible(SharedUse),
    /// Everything but the `scale: ${NAME:-1}` line is in place.
    NeedsScaleLine(SharedUse),
    /// A rule refuses the service; each reason says which.
    Refused(Vec<String>),
    /// The uninterpolated model cannot be read, for this reason: nothing says
    /// whether the service can be shared.
    Unknown(&'static str),
}

/// A service whose image a shared server could run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedCandidate {
    /// The compose service.
    pub service: String,
    /// Its image.
    pub image: String,
    /// The verdict.
    pub verdict: Verdict,
}

impl SharedCandidate {
    /// The use the registry records, when the service can be shared.
    pub fn eligible_use(&self) -> Option<&SharedUse> {
        match &self.verdict {
            Verdict::Eligible(shared) => Some(shared),
            _ => None,
        }
    }

    /// Whether nothing could be said about the service.
    pub fn is_unknown(&self) -> bool {
        matches!(self.verdict, Verdict::Unknown(_))
    }
}

/// Why the uninterpolated model gives nothing. Fixed texts: the output of
/// Docker may quote the compose file.
const RAW_MODEL_FAILED: &str = "`docker compose config --no-interpolate` failed";
const RAW_MODEL_UNEXPECTED: &str =
    "devslot does not understand the output of `docker compose config --no-interpolate`";

#[derive(Debug, Default, Deserialize)]
struct RawModel {
    #[serde(default)]
    services: BTreeMap<String, RawService>,
}

#[derive(Debug, Default, Deserialize)]
struct RawService {
    #[serde(default, deserialize_with = "environment_of_either_form")]
    environment: RawEnvironment,
    #[serde(default)]
    scale: Option<serde_json::Value>,
}

type RawEnvironment = BTreeMap<String, Option<serde_json::Value>>;

/// Left uninterpolated, `environment` keeps the form of the compose file: a
/// map, or a list of `KEY=value` entries where a bare `KEY` passes the caller's
/// variable through.
fn environment_of_either_form<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<RawEnvironment, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Form {
        Map(RawEnvironment),
        List(Vec<String>),
    }
    Ok(match Form::deserialize(deserializer)? {
        Form::Map(entries) => entries,
        Form::List(entries) => entries.iter().map(|entry| entry_of(entry)).collect(),
    })
}

fn entry_of(entry: &str) -> (String, Option<serde_json::Value>) {
    match entry.split_once('=') {
        Some((key, value)) => (key.to_owned(), Some(value.into())),
        None => (entry.to_owned(), None),
    }
}

/// What `find_candidates` reads besides the probed model.
pub struct CandidateInput<'a> {
    /// The probe of the dev compose.
    pub probed: &'a ProbedCompose,
    /// The checkout root.
    pub root: &'a Path,
    /// The port variables devslot manages.
    pub managed_variables: &'a [String],
    /// Whether `[shared] enabled` allows sharing.
    pub is_enabled: bool,
    /// What the dotenv files say about the test database.
    pub test_files: &'a TestFiles,
}

/// Refuses every candidate: without writing, the `.env` blocks that carry the
/// switch cannot be written.
pub fn refuse_without_writing(candidates: &mut [SharedCandidate]) {
    for candidate in candidates.iter_mut().filter(|found| !found.is_unknown()) {
        candidate.verdict = Verdict::Refused(vec![
            "writing is disabled ([write] enabled = false), and the switch is written in .env"
                .to_owned(),
        ]);
    }
}

/// The services of `input.probed` a shared server could replace, with their
/// verdicts. `raw` gives the uninterpolated model, asked for only when a
/// service passes every other rule.
pub fn find_candidates(
    input: &CandidateInput<'_>,
    raw: &dyn Fn() -> Option<String>,
) -> Vec<SharedCandidate> {
    let config = &input.probed.config;
    let raw_model = OnceCell::new();
    let mut candidates = Vec::new();
    for (name, service) in &config.services {
        let Some((image, family)) = shareable_image(service) else {
            continue;
        };
        let reasons = structural_reasons(name, family, service, config, input);
        let verdict = if reasons.is_empty() {
            match raw_model.get_or_init(|| read_raw_model(raw)) {
                Ok(model) => match raw_variables_of(name, family, model) {
                    Ok(found) => verdict_of(name, image, family, service, input, &found),
                    Err(reasons) => Verdict::Refused(reasons),
                },
                Err(reason) => Verdict::Unknown(reason),
            }
        } else {
            Verdict::Refused(reasons)
        };
        candidates.push(SharedCandidate {
            service: name.clone(),
            image: image.to_owned(),
            verdict,
        });
    }
    candidates
}

fn read_raw_model(raw: &dyn Fn() -> Option<String>) -> Result<RawModel, &'static str> {
    let text = raw().ok_or(RAW_MODEL_FAILED)?;
    serde_json::from_str(&text).map_err(|_| RAW_MODEL_UNEXPECTED)
}

fn raw_variables_of(
    name: &str,
    family: SharedFamily,
    model: &RawModel,
) -> Result<Variables, Vec<String>> {
    let service = model
        .services
        .get(name)
        .ok_or_else(|| vec!["the uninterpolated model does not hold the service".to_owned()])?;
    raw_variables(family, service)
}

/// What the uninterpolated model says about a service.
struct Variables {
    /// The user, password and database variables of a Postgres service.
    credentials: Option<[String; 3]>,
    scale: Option<String>,
}

/// The port variables a service publishes its server through.
struct PortVariables {
    main: String,
    web: Option<String>,
}

fn verdict_of(
    name: &str,
    image: &str,
    family: SharedFamily,
    service: &Service,
    input: &CandidateInput<'_>,
    found: &Variables,
) -> Verdict {
    let Some(ports) = published_variables(service, family, input) else {
        return Verdict::Refused(vec![port_reason(family).to_owned()]);
    };
    let service_variables = match (&found.credentials, ports.web) {
        (Some([user, password, database]), None) => ServiceVariables::Postgres {
            user: user.clone(),
            password: password.clone(),
            database: database.clone(),
        },
        (None, Some(web_port)) => ServiceVariables::Mailpit { web_port },
        _ => return Verdict::Refused(vec![port_reason(family).to_owned()]),
    };
    let test_database = found
        .credentials
        .as_ref()
        .and_then(|[_, _, database]| input.test_files.database_of(database));
    let refusal = test_database
        .and_then(|_| input.test_files.write_refusal())
        .map(str::to_owned)
        .or_else(|| init_refusal(service, input.root, test_database));
    if let Some(reason) = refusal {
        return Verdict::Refused(vec![reason]);
    }
    let scale_from_probe = service
        .scale
        .as_ref()
        .and_then(serde_json::Value::as_u64)
        .and_then(|number| input.probed.plan.variable_for(number))
        .map(str::to_owned);
    let shared = |scale_variable: String| SharedUse {
        service: name.to_owned(),
        image: image.to_owned(),
        family,
        port_variable: ports.main.clone(),
        scale_variable,
        service_variables: service_variables.clone(),
        is_active: true,
        has_test_database: test_database.is_some(),
        assignment: None,
    };
    let scale = scale_from_probe.or(found.scale.clone().filter(|_| service.scale.is_some()));
    match scale {
        Some(variable) => with_distinct_variables(shared(variable)),
        None => with_distinct_variables_needing_scale(shared(String::new())),
    }
}

fn with_distinct_variables(shared: SharedUse) -> Verdict {
    if has_duplicates(&shared.variables()) {
        return Verdict::Refused(vec![
            "the port, scale and other variables of the service must all be different".to_owned(),
        ]);
    }
    Verdict::Eligible(shared)
}

fn with_distinct_variables_needing_scale(shared: SharedUse) -> Verdict {
    let mut others = shared.variables();
    others.retain(|name| !name.is_empty());
    if has_duplicates(&others) {
        return Verdict::Refused(vec![
            "the port and other variables of the service must all be different".to_owned(),
        ]);
    }
    Verdict::NeedsScaleLine(shared)
}

fn has_duplicates(names: &[&str]) -> bool {
    names
        .iter()
        .enumerate()
        .any(|(index, name)| names[..index].contains(name))
}

fn shareable_image(service: &Service) -> Option<(&str, SharedFamily)> {
    let image = service.image.as_deref()?;
    let family = SharedFamily::of_image(image)?;
    Some((image, family))
}

fn published_variables(
    service: &Service,
    family: SharedFamily,
    input: &CandidateInput<'_>,
) -> Option<PortVariables> {
    let web_target = family.web_container_port();
    if service.ports.len() != 1 + usize::from(web_target.is_some()) {
        return None;
    }
    let variable_of = |target: u16| managed_variable_of(service, target, input);
    let web = match web_target {
        Some(target) => Some(variable_of(target)?),
        None => None,
    };
    Some(PortVariables {
        main: variable_of(family.container_port())?,
        web,
    })
}

/// The managed port variable that publishes the container port `target`.
fn managed_variable_of(
    service: &Service,
    target: u16,
    input: &CandidateInput<'_>,
) -> Option<String> {
    let mapping = service
        .ports
        .iter()
        .find(|mapping| input.probed.container_port(mapping) == Some(target))?;
    let variable = input.probed.variable_published_by(mapping)?;
    input
        .managed_variables
        .iter()
        .any(|managed| managed == variable)
        .then(|| variable.to_owned())
}

const fn port_reason(family: SharedFamily) -> &'static str {
    match family {
        SharedFamily::Postgres => "the port is not one of the port variables devslot manages",
        SharedFamily::Mailpit => {
            "the SMTP (1025) and web (8025) ports must be the only ones, each published by a port variable devslot manages"
        }
    }
}

/// Whether `mailpit readyz`, added in v1.15.1, is in the image: a tag without
/// a patch or minor number follows the latest release of its line.
fn has_readiness_command(image: Option<&str>) -> bool {
    let Some(tag) = image.and_then(exact_tag) else {
        return false;
    };
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let version = version.split('-').next().unwrap_or(version);
    let Ok(numbers) = version
        .split('.')
        .map(str::parse)
        .collect::<Result<Vec<u32>, _>>()
    else {
        return false;
    };
    match numbers[..] {
        [1, minor, patch, ..] => (minor, patch) >= (15, 1),
        [1, minor] => minor >= 15,
        [major, ..] => major >= 1,
        [] => false,
    }
}

fn structural_reasons(
    name: &str,
    family: SharedFamily,
    service: &Service,
    config: &ComposeConfig,
    input: &CandidateInput<'_>,
) -> Vec<String> {
    let mut reasons = Vec::new();
    let mut refuse = |is_refused: bool, reason: &str| {
        if is_refused {
            reasons.push(reason.to_owned());
        }
    };
    refuse(
        !input.is_enabled,
        "[shared] enabled is false in devslot.toml",
    );
    refuse(
        exact_tag(service.image.as_deref().unwrap_or_default()).is_none(),
        "the image has no exact tag (a missing tag or latest)",
    );
    refuse(
        service.build.is_some(),
        "the service is built from the repository",
    );
    refuse(
        family == SharedFamily::Mailpit && !has_readiness_command(service.image.as_deref()),
        "the mailpit image is older than v1.15.1, or its tag does not give a version: devslot could not tell when the server is ready",
    );
    refuse(
        service
            .command
            .as_ref()
            .is_some_and(|value| !value.is_null()),
        "the service sets a command",
    );
    refuse(
        service
            .entrypoint
            .as_ref()
            .is_some_and(|value| !value.is_null()),
        "the service sets an entrypoint",
    );
    refuse(
        mounts_repository_files(service, family, input.root),
        "the service mounts files of the repository",
    );
    refuse(
        has_dependants(name, config),
        "another service depends on it",
    );
    refuse(
        published_variables(service, family, input).is_none(),
        port_reason(family),
    );
    reasons
}

fn mounts_repository_files(service: &Service, family: SharedFamily, root: &Path) -> bool {
    let has_init_scripts = family == SharedFamily::Postgres;
    service.volumes.iter().any(|mount| {
        mount.kind == "bind"
            && !(has_init_scripts && mount.target.as_deref().is_some_and(is_init_target))
            && mount
                .source
                .as_deref()
                .is_some_and(|source| Path::new(source).starts_with(root))
    })
}

fn has_dependants(name: &str, config: &ComposeConfig) -> bool {
    config.services.iter().any(|(other, service)| {
        other != name && service.dependencies().iter().any(|wanted| wanted == name)
    })
}

fn raw_variables(family: SharedFamily, service: &RawService) -> Result<Variables, Vec<String>> {
    let credentials = match family {
        SharedFamily::Postgres => Some(identifier_variables(service)?),
        SharedFamily::Mailpit => {
            refuse_other_mailbox_settings(service)?;
            None
        }
    };
    let scale = service
        .scale
        .as_ref()
        .and_then(serde_json::Value::as_str)
        .and_then(whole_reference)
        .map(str::to_owned);
    refuse_reserved(credentials.iter().flatten().chain(scale.as_ref()))?;
    Ok(Variables { credentials, scale })
}

/// The shared server is made by devslot: a setting it does not make would be
/// lost without a word.
fn refuse_other_mailbox_settings(service: &RawService) -> Result<(), Vec<String>> {
    let has_others = service.environment.keys().any(|key| {
        key.starts_with(MAILBOX_KEY_PREFIX) && !MAILBOX_SERVER_KEYS.contains(&key.as_str())
    });
    if has_others {
        return Err(vec!["the service sets another MP_ variable".to_owned()]);
    }
    Ok(())
}

fn refuse_reserved<'a>(names: impl Iterator<Item = &'a String>) -> Result<(), Vec<String>> {
    let reasons: Vec<String> = names
        .filter(|name| is_reserved(name))
        .map(|name| format!("{name} is a reserved variable name"))
        .collect();
    if reasons.is_empty() {
        return Ok(());
    }
    Err(reasons)
}

fn identifier_variables(service: &RawService) -> Result<[String; 3], Vec<String>> {
    let mut reasons = Vec::new();
    let mut variable_of = |key: &str| {
        let found = service
            .environment
            .get(key)
            .and_then(|value| value.as_ref())
            .and_then(serde_json::Value::as_str)
            .and_then(whole_reference);
        if found.is_none() {
            reasons.push(format!(
                "{key} is not given by one variable, as ${{NAME}} or ${{NAME:-default}}"
            ));
        }
        found.unwrap_or_default().to_owned()
    };
    let user = variable_of(USER_KEY);
    let password = variable_of(PASSWORD_KEY);
    let database = variable_of(DATABASE_KEY);
    let others = service.environment.keys().any(|key| {
        key.starts_with(SERVER_KEY_PREFIX)
            && ![USER_KEY, PASSWORD_KEY, DATABASE_KEY].contains(&key.as_str())
    });
    if others {
        reasons.push("the service sets another POSTGRES_ variable".to_owned());
    }
    if !reasons.is_empty() {
        return Err(reasons);
    }
    Ok([user, password, database])
}

/// The variable a value is made of when it is nothing else than `${NAME}`,
/// `${NAME:-default}` or `${NAME-default}`.
pub fn whole_reference(text: &str) -> Option<&str> {
    let inner = text.strip_prefix("${")?.strip_suffix('}')?;
    let name = inner
        .split_once(":-")
        .or_else(|| inner.split_once('-'))
        .map_or(inner, |(name, _)| name);
    is_valid_variable_name(name).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checkout::Checkout;
    use crate::compose::sentinels::plan_for;

    fn probed(config_json: &str, variables: &[(&str, &str)]) -> ProbedCompose {
        let defaults: BTreeMap<String, String> = variables
            .iter()
            .map(|(name, default)| ((*name).to_owned(), (*default).to_owned()))
            .collect();
        let plan = plan_for(&defaults, &|_| None);
        let mut text = config_json.to_owned();
        for (name, number) in plan.environment() {
            text = text.replace(&format!("@{name}@"), &number);
        }
        ProbedCompose {
            config: ComposeConfig::from_json(&text).unwrap(),
            plan,
            defaults,
        }
    }

    const VARIABLES: [(&str, &str); 6] = [
        ("DB_PORT", "5432"),
        ("POSTGRES_SCALE", "1"),
        ("DB_USER", "app"),
        ("DB_PASSWORD", ""),
        ("DB_NAME", "app"),
        ("OTHER", "1"),
    ];

    const POSTGRES: &str = r#"{"services":{"postgres":{"image":"postgres:18","scale":@POSTGRES_SCALE@,
        "ports":[{"target":5432,"published":"@DB_PORT@"}],
        "environment":{"POSTGRES_USER":"app","POSTGRES_PASSWORD":"","POSTGRES_DB":"app"}}}}"#;

    const RAW: &str = r#"{"services":{"postgres":{"scale":"${POSTGRES_SCALE:-1}",
        "environment":{"POSTGRES_USER":"${DB_USER:-app}","POSTGRES_PASSWORD":"${DB_PASSWORD}","POSTGRES_DB":"${DB_NAME:-app}"}}}}"#;

    fn run(config_json: &str, raw: &str) -> Vec<SharedCandidate> {
        let probed = probed(config_json, &VARIABLES);
        let managed = vec!["DB_PORT".to_owned()];
        let input = CandidateInput {
            probed: &probed,
            root: Path::new("/work/app"),
            managed_variables: &managed,
            is_enabled: true,
            test_files: &TestFiles::default(),
        };
        find_candidates(&input, &|| Some(raw.to_owned()))
    }

    #[test]
    fn should_find_the_five_variables_of_a_service_that_opts_in() {
        let candidates = run(POSTGRES, RAW);

        let shared = candidates[0].eligible_use().unwrap();
        assert_eq!(
            shared.variables(),
            [
                "DB_PORT",
                "POSTGRES_SCALE",
                "DB_USER",
                "DB_PASSWORD",
                "DB_NAME"
            ]
        );
    }

    #[test]
    fn should_give_the_reason_when_the_uninterpolated_model_cannot_be_read() {
        let probed = probed(POSTGRES, &VARIABLES);
        let managed = vec!["DB_PORT".to_owned()];
        let input = CandidateInput {
            probed: &probed,
            root: Path::new("/work/app"),
            managed_variables: &managed,
            is_enabled: true,
            test_files: &TestFiles::default(),
        };

        let verdicts = [None, Some("not json")].map(|raw| {
            find_candidates(&input, &|| raw.map(str::to_owned))
                .remove(0)
                .verdict
        });

        assert_eq!(
            verdicts,
            [
                Verdict::Unknown(RAW_MODEL_FAILED),
                Verdict::Unknown(RAW_MODEL_UNEXPECTED)
            ]
        );
    }

    #[test]
    fn should_give_the_same_verdict_for_an_environment_written_as_a_list() {
        let list = RAW.replace(
            r#"{"POSTGRES_USER":"${DB_USER:-app}","POSTGRES_PASSWORD":"${DB_PASSWORD}","POSTGRES_DB":"${DB_NAME:-app}"}"#,
            r#"["POSTGRES_USER=${DB_USER:-app}","POSTGRES_PASSWORD=${DB_PASSWORD}","POSTGRES_DB=${DB_NAME:-a=b}","OTHER=a=b","BARE"]"#,
        );

        let candidates = run(POSTGRES, &list);

        assert_eq!(candidates, run(POSTGRES, RAW));
        assert!(candidates[0].eligible_use().is_some());
    }

    #[test]
    fn should_refuse_an_inherited_password_written_without_a_value_in_a_list() {
        let list = RAW.replace(
            r#"{"POSTGRES_USER":"${DB_USER:-app}","POSTGRES_PASSWORD":"${DB_PASSWORD}","POSTGRES_DB":"${DB_NAME:-app}"}"#,
            r#"["POSTGRES_USER=${DB_USER}","POSTGRES_PASSWORD","POSTGRES_DB=${DB_NAME}"]"#,
        );

        let candidates = run(POSTGRES, &list);

        assert!(matches!(&candidates[0].verdict, Verdict::Refused(reasons)
            if reasons.len() == 1 && reasons[0].contains("POSTGRES_PASSWORD")));
    }

    #[test]
    fn should_refuse_a_variable_that_steers_the_process() {
        let raws = [
            RAW.replace("${POSTGRES_SCALE:-1}", "${GIT_DIR:-1}"),
            RAW.replace("${DB_USER:-app}", "${BASH_ENV:-app}"),
            RAW.replace("${DB_PASSWORD}", "${COMPOSE_PROJECT_NAME}"),
        ];

        let verdicts = raws.map(|raw| run(POSTGRES, &raw).remove(0).verdict);

        assert!(
            verdicts
                .iter()
                .all(|verdict| matches!(verdict, Verdict::Refused(_)))
        );
    }

    #[test]
    fn should_ask_for_the_scale_line_when_it_is_the_only_thing_missing() {
        let without_scale = POSTGRES.replace(r#""scale":@POSTGRES_SCALE@,"#, "");
        let raw = RAW.replace(r#""scale":"${POSTGRES_SCALE:-1}","#, "");

        let candidates = run(&without_scale, &raw);

        assert!(matches!(candidates[0].verdict, Verdict::NeedsScaleLine(_)));
    }

    #[test]
    fn should_refuse_a_literal_user_without_asking_for_the_scale_line() {
        let raw = RAW.replace("${DB_USER:-app}", "app");

        let candidates = run(POSTGRES, &raw);

        let Verdict::Refused(reasons) = &candidates[0].verdict else {
            panic!("expected a refusal");
        };
        assert!(reasons[0].contains("POSTGRES_USER"));
    }

    #[test]
    fn should_refuse_a_service_that_another_one_depends_on() {
        let with_dependant = POSTGRES.replace(
            "}}}}",
            r#"}},"api":{"image":"api:1","depends_on":{"postgres":{"condition":"service_healthy"}}}}}"#,
        );

        let candidates = run(&with_dependant, RAW);

        assert!(
            matches!(&candidates[0].verdict, Verdict::Refused(reasons) if reasons[0].contains("depends"))
        );
    }

    #[test]
    fn should_know_which_mailpit_tags_have_the_readiness_command() {
        let known = [
            "v1.15.1",
            "v1.15",
            "v1.28",
            "1.30.0",
            "v1",
            "v2.0",
            "v1.28-arm64",
        ];
        let unknown = ["v1.15.0", "v1.14", "v0.9", "edge", "latest"];

        for tag in known {
            let image = format!("axllent/mailpit:{tag}");
            assert!(has_readiness_command(Some(&image)), "{tag}");
        }
        for tag in unknown {
            let image = format!("axllent/mailpit:{tag}");
            assert!(!has_readiness_command(Some(&image)), "{tag}");
        }
    }

    #[test]
    fn should_refuse_an_image_without_an_exact_tag_or_with_another_postgres_variable() {
        let latest = POSTGRES.replace("postgres:18", "postgres:latest");
        let extra = RAW.replace(
            r#""POSTGRES_DB""#,
            r#""POSTGRES_INITDB_ARGS":"x","POSTGRES_DB""#,
        );

        assert!(matches!(run(&latest, RAW)[0].verdict, Verdict::Refused(_)));
        assert!(matches!(
            run(POSTGRES, &extra)[0].verdict,
            Verdict::Refused(_)
        ));
    }

    #[test]
    fn should_refuse_a_service_that_mounts_a_file_of_the_repository() {
        let mounted = POSTGRES.replace(
            r#""ports""#,
            r#""volumes":[{"type":"bind","source":"/work/app/init.sql"}],"ports""#,
        );

        assert!(matches!(run(&mounted, RAW)[0].verdict, Verdict::Refused(_)));
    }

    fn run_with_tests(init_script: &str) -> Vec<SharedCandidate> {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join(".env"), "DB_NAME=app\n").unwrap();
        std::fs::write(root.path().join(".env.test"), "DB_NAME=app_test\n").unwrap();
        let script = root.path().join("init.sql");
        std::fs::write(&script, init_script).unwrap();
        let mounted = POSTGRES.replace(
            r#""ports""#,
            &format!(
                r#""volumes":[{{"type":"bind","source":{script:?},"target":"/docker-entrypoint-initdb.d/init.sql"}}],"ports""#
            ),
        );
        let checkout = Checkout::locate(root.path()).unwrap();
        let probed = probed(&mounted, &VARIABLES);
        let managed = vec!["DB_PORT".to_owned()];
        let input = CandidateInput {
            probed: &probed,
            root: &checkout.root,
            managed_variables: &managed,
            is_enabled: true,
            test_files: &TestFiles::read(&checkout),
        };
        find_candidates(&input, &|| Some(RAW.to_owned()))
    }

    #[test]
    fn should_share_a_service_whose_init_script_only_creates_the_test_database() {
        let candidates = run_with_tests("CREATE DATABASE app_test;\n");

        assert!(candidates[0].eligible_use().unwrap().has_test_database);
    }

    #[test]
    fn should_refuse_a_service_whose_init_script_does_something_else() {
        let candidates = run_with_tests("CREATE EXTENSION pg_trgm;\n");

        assert!(
            matches!(&candidates[0].verdict, Verdict::Refused(reasons) if reasons[0].contains("init.sql"))
        );
    }

    const MAILPIT: &str = r#"{"services":{"mailpit":{"image":"axllent/mailpit:v1.28","scale":@MAILPIT_SCALE@,
        "ports":[{"target":1025,"published":"@SMTP_PORT@"},{"target":8025,"published":"@MAIL_UI_PORT@"}]}}}"#;

    const MAILPIT_RAW: &str = r#"{"services":{"mailpit":{"scale":"${MAILPIT_SCALE:-1}",
        "environment":{"MP_SMTP_AUTH_ACCEPT_ANY":"1"}}}}"#;

    fn run_mailpit(config_json: &str, raw: &str) -> Verdict {
        let probed = probed(
            config_json,
            &[
                ("SMTP_PORT", "1025"),
                ("MAIL_UI_PORT", "8025"),
                ("MAILPIT_SCALE", "1"),
            ],
        );
        let managed = vec!["SMTP_PORT".to_owned(), "MAIL_UI_PORT".to_owned()];
        let input = CandidateInput {
            probed: &probed,
            root: Path::new("/work/app"),
            managed_variables: &managed,
            is_enabled: true,
            test_files: &TestFiles::default(),
        };
        find_candidates(&input, &|| Some(raw.to_owned()))
            .remove(0)
            .verdict
    }

    #[test]
    fn should_share_a_mailpit_service_through_its_two_ports_and_its_scale() {
        let verdict = run_mailpit(MAILPIT, MAILPIT_RAW);

        let Verdict::Eligible(shared) = verdict else {
            panic!("expected an eligible service, got {verdict:?}");
        };
        assert_eq!(
            shared.variables(),
            ["SMTP_PORT", "MAILPIT_SCALE", "MAIL_UI_PORT"]
        );
        assert!(!shared.has_test_database);
    }

    #[test]
    fn should_read_the_mailpit_settings_written_as_a_list() {
        let accepted = MAILPIT_RAW.replace(
            r#"{"MP_SMTP_AUTH_ACCEPT_ANY":"1"}"#,
            r#"["MP_SMTP_AUTH_ACCEPT_ANY=1"]"#,
        );
        let refused = accepted.replace("MP_SMTP_AUTH_ACCEPT_ANY=1", "MP_MAX_MESSAGES");

        let verdicts = [accepted, refused].map(|raw| run_mailpit(MAILPIT, &raw));

        assert!(matches!(verdicts[0], Verdict::Eligible(_)), "{verdicts:?}");
        assert!(matches!(verdicts[1], Verdict::Refused(_)), "{verdicts:?}");
    }

    #[test]
    fn should_refuse_a_mailpit_service_that_the_shared_server_would_not_match() {
        let one_port = MAILPIT.replace(r#",{"target":8025,"published":"@MAIL_UI_PORT@"}"#, "");
        let literal_port = MAILPIT.replace("\"@MAIL_UI_PORT@\"", "\"8025\"");
        let other_setting = MAILPIT_RAW.replace("MP_SMTP_AUTH_ACCEPT_ANY", "MP_MAX_MESSAGES");

        let verdicts = [
            run_mailpit(&one_port, MAILPIT_RAW),
            run_mailpit(&literal_port, MAILPIT_RAW),
            run_mailpit(MAILPIT, &other_setting),
        ];

        assert!(
            verdicts
                .iter()
                .all(|verdict| matches!(verdict, Verdict::Refused(_))),
            "{verdicts:?}"
        );
    }

    #[test]
    fn should_accept_only_a_whole_variable_reference() {
        assert_eq!(whole_reference("${DB_USER:-app}"), Some("DB_USER"));
        assert_eq!(whole_reference("${DB_USER}"), Some("DB_USER"));
        assert_eq!(whole_reference("app_${DB_USER}"), None);
        assert_eq!(whole_reference("literal"), None);
    }
}
