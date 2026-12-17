//! Which services of a compose file a shared server can replace, and why the
//! others cannot. Read from the probed model and the model left uninterpolated:
//! never from the repository's own code.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::model::{SharedFamily, SharedUse};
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

/// What a service needs to be shared, or the reasons it cannot be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Everything is in place: the service opts in with its `scale` line.
    Eligible(SharedUse),
    /// Everything but the `scale: ${NAME:-1}` line is in place.
    NeedsScaleLine(SharedUse),
    /// A rule refuses the service; each reason says which.
    Refused(Vec<String>),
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
}

#[derive(Debug, Default, Deserialize)]
struct RawModel {
    #[serde(default)]
    services: BTreeMap<String, RawService>,
}

#[derive(Debug, Default, Deserialize)]
struct RawService {
    #[serde(default)]
    environment: BTreeMap<String, Option<serde_json::Value>>,
    #[serde(default)]
    scale: Option<serde_json::Value>,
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

/// Refuses every candidate: without writing, `.env.test` cannot be written
/// and the database name, which only goes through the `.env` blocks, would
/// reach nothing.
pub fn refuse_without_writing(candidates: &mut [SharedCandidate]) {
    for candidate in candidates {
        candidate.verdict = Verdict::Refused(vec![
            "writing is disabled ([write] enabled = false), and the database name only goes through .env"
                .to_owned(),
        ]);
    }
}

/// The services of `input.probed` a shared server could replace, with their
/// verdicts. `raw` gives the uninterpolated model, asked for only when a
/// service passes every other rule. `None` when that model was needed and
/// cannot be read: not knowing is no reason to switch sharing off.
pub fn find_candidates(
    input: &CandidateInput<'_>,
    raw: &dyn Fn() -> Option<String>,
) -> Option<Vec<SharedCandidate>> {
    let config = &input.probed.config;
    let mut raw_model: Option<Option<RawModel>> = None;
    let mut candidates = Vec::new();
    for (name, service) in &config.services {
        let Some((image, family)) = shareable_image(service) else {
            continue;
        };
        let mut reasons = structural_reasons(name, service, config, input);
        let mut details = None;
        if reasons.is_empty() {
            let model = raw_model.get_or_insert_with(|| {
                raw().and_then(|text| serde_json::from_str::<RawModel>(&text).ok())
            });
            match model.as_ref()?.services.get(name) {
                Some(raw_service) => match identifier_variables(raw_service) {
                    Ok(found) => details = Some(found),
                    Err(found) => reasons = found,
                },
                None => reasons.push("the uninterpolated model cannot be read".to_owned()),
            }
        }
        let verdict = match details {
            Some(found) => verdict_of(name, image, family, service, input, &found),
            None => Verdict::Refused(reasons),
        };
        candidates.push(SharedCandidate {
            service: name.clone(),
            image: image.to_owned(),
            verdict,
        });
    }
    Some(candidates)
}

struct Variables {
    user: String,
    password: String,
    database: String,
    scale: Option<String>,
}

fn verdict_of(
    name: &str,
    image: &str,
    family: SharedFamily,
    service: &Service,
    input: &CandidateInput<'_>,
    found: &Variables,
) -> Verdict {
    let Some(port_variable) = published_variable(service, family, input) else {
        return Verdict::Refused(vec![
            "the port is not one of the port variables devslot manages".to_owned(),
        ]);
    };
    let test_database = input.test_files.database_of(&found.database);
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
        port_variable: port_variable.clone(),
        scale_variable,
        user_variable: found.user.clone(),
        password_variable: found.password.clone(),
        database_variable: found.database.clone(),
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
            "the port, scale, user, password and database variables must be five different variables"
                .to_owned(),
        ]);
    }
    Verdict::Eligible(shared)
}

fn with_distinct_variables_needing_scale(shared: SharedUse) -> Verdict {
    let others = [
        shared.port_variable.as_str(),
        shared.user_variable.as_str(),
        shared.password_variable.as_str(),
        shared.database_variable.as_str(),
    ];
    if has_duplicates(&others) {
        return Verdict::Refused(vec![
            "the port, user, password and database variables must be four different variables"
                .to_owned(),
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

fn published_variable(
    service: &Service,
    family: SharedFamily,
    input: &CandidateInput<'_>,
) -> Option<String> {
    let [mapping] = service.ports.as_slice() else {
        return None;
    };
    if input.probed.container_port(mapping) != Some(family.container_port()) {
        return None;
    }
    let variable = input.probed.variable_published_by(mapping)?;
    input
        .managed_variables
        .iter()
        .any(|managed| managed == variable)
        .then(|| variable.to_owned())
}

fn structural_reasons(
    name: &str,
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
        mounts_repository_files(service, input.root),
        "the service mounts files of the repository",
    );
    refuse(
        has_dependants(name, config),
        "another service depends on it",
    );
    refuse(
        published_variable(service, SharedFamily::Postgres, input).is_none(),
        "the port is not one of the port variables devslot manages",
    );
    reasons
}

fn mounts_repository_files(service: &Service, root: &Path) -> bool {
    service.volumes.iter().any(|mount| {
        mount.kind == "bind"
            && !mount.target.as_deref().is_some_and(is_init_target)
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

fn identifier_variables(service: &RawService) -> Result<Variables, Vec<String>> {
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
    let scale = service
        .scale
        .as_ref()
        .and_then(serde_json::Value::as_str)
        .and_then(whole_reference)
        .map(str::to_owned);
    let reserved: Vec<String> = [&user, &password, &database]
        .into_iter()
        .chain(scale.as_ref())
        .filter(|name| is_reserved(name))
        .map(|name| format!("{name} is a reserved variable name"))
        .collect();
    if !reserved.is_empty() {
        return Err(reserved);
    }
    Ok(Variables {
        user,
        password,
        database,
        scale,
    })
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
        find_candidates(&input, &|| Some(raw.to_owned())).unwrap()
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
    fn should_report_nothing_known_when_the_uninterpolated_model_cannot_be_read() {
        let probed = probed(POSTGRES, &VARIABLES);
        let managed = vec!["DB_PORT".to_owned()];
        let input = CandidateInput {
            probed: &probed,
            root: Path::new("/work/app"),
            managed_variables: &managed,
            is_enabled: true,
            test_files: &TestFiles::default(),
        };

        let candidates = find_candidates(&input, &|| None);

        assert_eq!(candidates, None);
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
        find_candidates(&input, &|| Some(RAW.to_owned())).unwrap()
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

    #[test]
    fn should_accept_only_a_whole_variable_reference() {
        assert_eq!(whole_reference("${DB_USER:-app}"), Some("DB_USER"));
        assert_eq!(whole_reference("${DB_USER}"), Some("DB_USER"));
        assert_eq!(whole_reference("app_${DB_USER}"), None);
        assert_eq!(whole_reference("literal"), None);
    }
}
