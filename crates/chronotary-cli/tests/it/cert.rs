//! CLI tests for `--emit-cert` (chronotary/cert/v1) and its E207 refusals.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-18T18:00:00Z";

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_chronotary")
}

fn temp_path(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "chronotary-cert-{}-{}-{name}",
        std::process::id(),
        id
    ))
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .env_remove("CHRONOTARY_TEST_BRIDGE_SHIFT")
        .env_remove("CHRONOTARY_TEST_AUDIT_SHIFT")
        .output()
        .expect("the chronotary binary must start")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A whole run's stdout must not change when a certificate is requested.
#[test]
fn t_11_064_eq_certificate_has_the_documented_key_order_and_determinism() {
    let first = temp_path("first.json");
    let second = temp_path("second.json");
    let first_text = first.to_string_lossy().into_owned();
    let second_text = second.to_string_lossy().into_owned();
    let plain = run(&["eq", "0 9 * * 1-5", "0 9 * * MON-FRI", "--now", NOW]);
    let with_cert = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--now",
        NOW,
        "--emit-cert",
        &first_text,
    ]);
    assert_eq!(plain.status.code(), Some(0));
    assert_eq!(with_cert.status.code(), Some(0));
    assert_eq!(stdout(&plain), stdout(&with_cert), "stdout must not change");
    assert!(
        stderr(&with_cert).contains(&format!("certificate written: {first_text}")),
        "stderr was {:?}",
        stderr(&with_cert)
    );
    let body = fs::read_to_string(&first).expect("the certificate exists");
    let expected = format!(
        concat!(
            "{{\"schema\":\"chronotary/cert/v1\",\"chronotary\":\"{}\",\"tzdata\":\"2026f\",",
            "\"question\":\"eq\",",
            "\"left\":{{\"expr\":\"0 9 * * 1-5\",\"dialect\":\"vixie\",\"runtime\":\"cronie\",",
            "\"row\":\"cronie.sys\",\"offset_s\":0}},",
            "\"right\":{{\"expr\":\"0 9 * * MON-FRI\",\"dialect\":\"vixie\",\"runtime\":\"cronie\",",
            "\"row\":\"cronie.sys\",\"offset_s\":0}},",
            "\"claim\":\"equal\",\"witness\":null,",
            "\"counts\":{{\"left_days\":104355,\"right_days\":104355,",
            "\"left_times\":1,\"right_times\":1}}}}"
        ),
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(body, expected);
    let again = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--now",
        NOW,
        "--emit-cert",
        &second_text,
    ]);
    assert_eq!(again.status.code(), Some(0));
    assert_eq!(
        fs::read(&first).expect("first certificate"),
        fs::read(&second).expect("second certificate"),
        "certificates must be byte-identical across runs"
    );
    let _ = fs::remove_file(&first);
    let _ = fs::remove_file(&second);
}

/// Subset and never certificates carry the negative witness shapes and exit codes.
#[test]
fn t_11_064_subset_and_never_certificates_state_the_claim() {
    let subset_path = temp_path("subset.json");
    let subset_text = subset_path.to_string_lossy().into_owned();
    let subset = run(&[
        "subset",
        "0 9 * * *",
        "0 9 * * 1-5",
        "--now",
        NOW,
        "--emit-cert",
        &subset_text,
    ]);
    assert_eq!(subset.status.code(), Some(1), "NOT SUBSET exits 1");
    let subset_body = fs::read_to_string(&subset_path).expect("subset certificate");
    assert!(subset_body.contains("\"claim\":\"not_subset\""));
    assert!(subset_body.contains(
        "\"witness\":{\"utc\":\"2026-12-19T09:00:00Z\",\"left_fires\":true,\"right_fires\":false}"
    ));

    let never_path = temp_path("never.json");
    let never_text = never_path.to_string_lossy().into_owned();
    let never = run(&[
        "never",
        "0 0 30 2 *",
        "--now",
        NOW,
        "--emit-cert",
        &never_text,
    ]);
    assert_eq!(never.status.code(), Some(3), "NEVER FIRES exits 3");
    let never_body = fs::read_to_string(&never_path).expect("never certificate");
    assert!(never_body.contains("\"claim\":\"never\""));
    assert!(never_body.contains("\"right\":null"));
    assert!(never_body.contains("\"witness\":null"));
    assert!(never_body.contains(
        "\"counts\":{\"left_days\":0,\"right_days\":0,\"left_times\":1,\"right_times\":0}"
    ));

    let fires_path = temp_path("fires.json");
    let fires_text = fires_path.to_string_lossy().into_owned();
    let fires = run(&[
        "never",
        "0 0 1 * *",
        "--now",
        NOW,
        "--emit-cert",
        &fires_text,
    ]);
    assert_eq!(fires.status.code(), Some(0), "FIRES exits 0");
    let fires_body = fs::read_to_string(&fires_path).expect("fires certificate");
    assert!(fires_body.contains("\"claim\":\"fires\""));
    assert!(fires_body.contains(
        "\"witness\":{\"utc\":\"2027-01-01T00:00:00Z\",\"left_fires\":true,\"right_fires\":null}"
    ));
    let _ = fs::remove_file(&subset_path);
    let _ = fs::remove_file(&never_path);
    let _ = fs::remove_file(&fires_path);
}

/// A zoned question must refuse with E207, exit 8, no file and unchanged stdout.
/// EC-ORA-041
#[test]
fn t_11_056_zoned_question_refuses_with_e207_and_writes_no_file() {
    let path = temp_path("zoned.json");
    let path_text = path.to_string_lossy().into_owned();
    let plain = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--tz",
        "America/New_York",
        "--now",
        NOW,
    ]);
    let bounded = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--tz",
        "America/New_York",
        "--now",
        NOW,
        "--emit-cert",
        &path_text,
    ]);
    assert_eq!(bounded.status.code(), Some(8), "exit 8");
    assert!(
        stderr(&bounded).contains("E207"),
        "stderr was {:?}",
        stderr(&bounded)
    );
    assert_eq!(stdout(&plain), stdout(&bounded), "stdout must not change");
    assert!(!path.exists(), "no certificate file may be written");
}

/// One shared fixed offset certifies with the offset recorded in both sides.
#[test]
fn t_11_065_fixed_offsets_certify_with_the_shared_offset() {
    let path = temp_path("fixed.json");
    let path_text = path.to_string_lossy().into_owned();
    let output = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--tz",
        "+05:30",
        "--now",
        NOW,
        "--emit-cert",
        &path_text,
    ]);
    assert_eq!(output.status.code(), Some(0));
    let body = fs::read_to_string(&path).expect("fixed-offset certificate");
    assert!(body.contains("\"offset_s\":19800"));
    let _ = fs::remove_file(&path);
}

/// Two different fixed offsets and unreadable text refuse with E207 and no file.
#[test]
fn t_11_067_mixed_offsets_and_unreadable_text_use_e207() {
    let mixed_path = temp_path("mixed.json");
    let mixed_text = mixed_path.to_string_lossy().into_owned();
    let mixed = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--left-tz",
        "+05:30",
        "--right-tz",
        "+02:00",
        "--now",
        NOW,
        "--emit-cert",
        &mixed_text,
    ]);
    assert_eq!(mixed.status.code(), Some(8));
    assert!(
        stderr(&mixed).contains("E207"),
        "stderr was {:?}",
        stderr(&mixed)
    );
    assert!(!mixed_path.exists());

    let unreadable_path = temp_path("unreadable.json");
    let unreadable_text = unreadable_path.to_string_lossy().into_owned();
    let unreadable = run(&[
        "eq",
        "CRON_TZ=UTC 0 9 * * *",
        "CRON_TZ=UTC 0 9 * * *",
        "--dialect",
        "k8s",
        "--now",
        NOW,
        "--emit-cert",
        &unreadable_text,
    ]);
    assert_eq!(
        unreadable.status.code(),
        Some(8),
        "stderr was {:?}",
        stderr(&unreadable)
    );
    assert!(
        stderr(&unreadable).contains("the oracle cannot read this text"),
        "stderr was {:?}",
        stderr(&unreadable)
    );
    assert!(!unreadable_path.exists());
}

/// `--emit-cert` exists only on eq, subset and never: other commands get a clap usage error.
#[test]
fn t_11_066_emit_cert_is_refused_on_other_commands() {
    let path = temp_path("other.json");
    let path_text = path.to_string_lossy().into_owned();
    for args in [
        vec!["parse", "* * * * *", "--emit-cert", &path_text],
        vec![
            "overlap",
            "0 9 * * *",
            "0 10 * * *",
            "--emit-cert",
            &path_text,
        ],
        vec!["rare", "0 0 29 2 *", "--emit-cert", &path_text],
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert!(!path.exists(), "no file for {args:?}");
    }
}
