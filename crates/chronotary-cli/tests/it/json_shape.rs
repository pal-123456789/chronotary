//! T-18-118: every JSON command document parses and carries `schema` and `tzdata`.

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start")
}

/// T-18-118: JSON output always parses and has schema and tzdata.
#[test]
fn t_18_118_json_output_always_parses_and_has_schema_and_tzdata() {
    let cases: &[&[&str]] = &[
        &["version", "--format", "json"],
        &["parse", "* * * * *", "--format", "json"],
        &[
            "next",
            "* * * * *",
            "--now",
            "2026-12-18T18:00:00Z",
            "--format",
            "json",
        ],
        &[
            "count",
            "* * * * *",
            "--from",
            "2026-12-18T18:00:00Z",
            "--to",
            "2026-12-19T18:00:00Z",
            "--format",
            "json",
        ],
        &[
            "eq",
            "0 * * * *",
            "0 * * * *",
            "--now",
            "2026-12-18T18:00:00Z",
            "--format",
            "json",
        ],
        &["lint", "0 * * * *", "--format", "json"],
    ];
    for args in cases {
        let output = run(args);
        assert!(output.status.success(), "{args:?} failed: {output:?}");
        let text = String::from_utf8_lossy(&output.stdout);
        let value: serde_json::Value =
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("{args:?}: {error}\n{text}"));
        assert!(
            value
                .get("schema")
                .and_then(serde_json::Value::as_str)
                .is_some(),
            "{args:?} lacks schema"
        );
        assert!(
            value
                .get("tzdata")
                .and_then(serde_json::Value::as_str)
                .is_some(),
            "{args:?} lacks tzdata"
        );
    }
}
