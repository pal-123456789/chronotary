//! Offline check of the pre-commit hook manifest (OD-07.T9).

use std::path::PathBuf;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hook {
    id: String,
    name: String,
    description: String,
    entry: String,
    language: String,
    files: String,
    pass_filenames: bool,
    require_serial: bool,
}

#[test]
fn od_07_precommit_manifest_is_exact() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.pre-commit-hooks.yaml");
    let text = std::fs::read_to_string(&path).expect("pre-commit manifest");
    let hooks: Vec<Hook> = serde_saphyr::from_str(&text).expect("valid manifest YAML");
    assert_eq!(hooks.len(), 1);
    let hook = &hooks[0];
    assert_eq!(hook.id, "chronotary");
    assert_eq!(hook.name, "chronotary (cron schedules)");
    assert_eq!(hook.language, "system");
    assert!(hook.pass_filenames);
    assert!(!hook.require_serial);
    assert!(hook.entry.ends_with(" --"));
    assert_eq!(
        hook.files,
        r"(\.ya?ml|(^|/)crontab|\.cron(tab)?|(^|/)cron\.d/[^/]+)$"
    );
    assert!(!hook.description.is_empty());
}
