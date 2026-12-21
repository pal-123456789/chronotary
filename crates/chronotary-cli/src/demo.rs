//! The `demo` command: a fixed-clock guided tour of the main questions.
//!
//! Every beat runs the real command in-process and prints its real output.
//! A beat whose command is absent from this build (usage error) is skipped with
//! a note instead of failing the tour.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chronotary_core::escape_for_display;

use crate::args::{
    ColorChoice, CommonOpts, CrontabRuntimeArg, DemoArgs, DialectArg, EqArgs, FailOnArg, Format,
    LintArgs, RuntimeArg, ScanArgs, ScheduleArgs, TranslateArgs, WhyArgs,
};
use crate::commands;
use crate::exit::{Outcome, exit_code};

const DEMO_NOW: &str = "2026-12-18T18:00:00Z";
const TOTAL_BEATS: usize = 6;

/// The trap repository's schedule files, embedded so the demo works from any folder.
const TRAP_TEXT_FILES: &[(&str, &str)] = &[
    (
        ".github/workflows/backup.yml",
        include_str!("../../../examples/trap-repo/.github/workflows/backup.yml"),
    ),
    (
        ".github/workflows/bad-zone.yml",
        include_str!("../../../examples/trap-repo/.github/workflows/bad-zone.yml"),
    ),
    (
        ".github/workflows/leap.yml",
        include_str!("../../../examples/trap-repo/.github/workflows/leap.yml"),
    ),
    (
        ".github/workflows/nightly.yml",
        include_str!("../../../examples/trap-repo/.github/workflows/nightly.yml"),
    ),
    (
        ".github/workflows/poll.yml",
        include_str!("../../../examples/trap-repo/.github/workflows/poll.yml"),
    ),
    (
        ".github/workflows/report.yml",
        include_str!("../../../examples/trap-repo/.github/workflows/report.yml"),
    ),
    (
        ".github/workflows/unquoted.yml",
        include_str!("../../../examples/trap-repo/.github/workflows/unquoted.yml"),
    ),
    (
        ".github/workflows/yearly.yml",
        include_str!("../../../examples/trap-repo/.github/workflows/yearly.yml"),
    ),
    (
        "deploy/k8s/cleanup-cronjob.yaml",
        include_str!("../../../examples/trap-repo/deploy/k8s/cleanup-cronjob.yaml"),
    ),
    (
        "deploy/k8s/multi.yaml",
        include_str!("../../../examples/trap-repo/deploy/k8s/multi.yaml"),
    ),
    (
        "deploy/k8s/poller-cronjob.yaml",
        include_str!("../../../examples/trap-repo/deploy/k8s/poller-cronjob.yaml"),
    ),
    (
        "deploy/k8s/robfig-quirk.yaml",
        include_str!("../../../examples/trap-repo/deploy/k8s/robfig-quirk.yaml"),
    ),
    (
        "deploy/k8s/star-step.yaml",
        include_str!("../../../examples/trap-repo/deploy/k8s/star-step.yaml"),
    ),
    (
        "deploy/k8s/tz-in-schedule.yaml",
        include_str!("../../../examples/trap-repo/deploy/k8s/tz-in-schedule.yaml"),
    ),
    (
        "ops/cron/hourly.crontab",
        include_str!("../../../examples/trap-repo/ops/cron/hourly.crontab"),
    ),
    (
        "ops/cron/etc/cron.d/backup",
        include_str!("../../../examples/trap-repo/ops/cron/etc/cron.d/backup"),
    ),
    (
        "ops/cron/etc/cron.d/collide",
        include_str!("../../../examples/trap-repo/ops/cron/etc/cron.d/collide"),
    ),
    (
        "ops/cron/etc/cron.d/stamp",
        include_str!("../../../examples/trap-repo/ops/cron/etc/cron.d/stamp"),
    ),
    (
        "TRAPS.md",
        include_str!("../../../examples/trap-repo/TRAPS.md"),
    ),
];

// CRLF must stay byte-exact: cronie rejects the line and the scanner reports CP022.
const TRAP_USER_CRONTAB: &[u8] =
    include_bytes!("../../../examples/trap-repo/ops/cron/user.crontab");

/// A temporary trap-repository copy that removes its folder on every exit path.
struct TempTrapRepo {
    root: PathBuf,
}

impl TempTrapRepo {
    fn create() -> io::Result<Self> {
        let root = std::env::temp_dir().join(format!("chronotary-demo-{}", std::process::id()));
        let guard = Self { root };
        fs::create_dir_all(&guard.root)?;
        for (rel, content) in TRAP_TEXT_FILES {
            write_embedded(&guard.root, rel, content.as_bytes())?;
        }
        write_embedded(&guard.root, "ops/cron/user.crontab", TRAP_USER_CRONTAB)?;
        Ok(guard)
    }

    fn root(&self) -> &Path {
        &self.root
    }
}

impl Drop for TempTrapRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn write_embedded(root: &Path, rel: &str, bytes: &[u8]) -> io::Result<()> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)
}

fn common() -> CommonOpts {
    CommonOpts {
        format: Format::Text,
        color: ColorChoice::Auto,
        now: Some(DEMO_NOW.to_string()),
        no_certify: false,
        strict: false,
        anchor: None,
        fold: None,
        timing: false,
        policy: None,
        no_config: true,
        policy_selection: None,
    }
}

struct BeatResult {
    code: u8,
    stdout: String,
    stderr: String,
}

fn capture<F>(run: F) -> BeatResult
where
    F: FnOnce(&mut dyn Write, &mut dyn Write) -> Outcome,
{
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let outcome = run(&mut stdout, &mut stderr);
    BeatResult {
        code: exit_code(&outcome),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    }
}

fn beat<F>(out: &mut dyn Write, command: &str, name: &str, run: F) -> bool
where
    F: FnOnce(&mut dyn Write, &mut dyn Write) -> Outcome,
{
    let result = capture(run);
    let _ = writeln!(out, "$ chronotary {command}");
    if result.code == 64 {
        let _ = writeln!(out, "(skipped: {name} is not in this build yet)");
        return false;
    }
    let _ = out.write_all(result.stdout.as_bytes());
    let _ = out.write_all(result.stderr.as_bytes());
    result.code == 7
}

/// Run the `demo` command and return its outcome.
pub(crate) fn run(
    args: &DemoArgs,
    _common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let common = common();
    let mut failed = false;
    failed |= beat_lint(&common, color, out);
    pause(args, 1, out, err);
    failed |= beat_translate(&common, color, out);
    pause(args, 2, out, err);
    failed |= beat_cronie_fold(&common, color, out);
    pause(args, 3, out, err);
    failed |= beat_eq_dialects(&common, color, out);
    pause(args, 4, out, err);
    failed |= beat_translate_refused(&common, color, out);
    pause(args, 5, out, err);
    failed |= beat_scan(&common, color, out);
    if failed {
        Outcome::of(chronotary_core::ExitClass::InternalMismatch)
    } else {
        Outcome::ok()
    }
}

fn beat_lint(common: &CommonOpts, color: bool, out: &mut dyn Write) -> bool {
    beat(
        out,
        &format!("lint \"0 9 1-7 * 1\" --now {DEMO_NOW}"),
        "lint",
        |out, err| {
            commands::lint::run(
                &LintArgs {
                    expr: Some("0 9 1-7 * 1".to_string()),
                    dialect: DialectArg::Vixie,
                    runtime: None,
                    tz: None,
                    fix: false,
                    dry_run: false,
                    path: None,
                    portable: false,
                    runtime_crontab: crate::args::CrontabRuntimeArg::Cronie,
                    tz_crontab: None,
                    assume_k8s_zone: None,
                    exclude: Vec::new(),
                    fail_on: FailOnArg::Warning,
                    rules: Vec::new(),
                    disable: Vec::new(),
                },
                common,
                color,
                out,
                err,
            )
        },
    )
}

fn translate_args(to: DialectArg) -> TranslateArgs {
    TranslateArgs {
        expr: "0 0 9 ? * MON#1".to_string(),
        from: DialectArg::Quartz,
        to,
        from_runtime: None,
        to_runtime: None,
        tz: None,
        to_tz: None,
    }
}

fn beat_translate(common: &CommonOpts, color: bool, out: &mut dyn Write) -> bool {
    let vixie = beat(
        out,
        &format!("translate \"0 0 9 ? * MON#1\" --from quartz --to vixie --now {DEMO_NOW}"),
        "translate",
        |out, err| {
            commands::translate::run(&translate_args(DialectArg::Vixie), common, color, out, err)
        },
    );
    let k8s = beat(
        out,
        &format!("translate \"0 0 9 ? * MON#1\" --from quartz --to k8s --now {DEMO_NOW}"),
        "translate",
        |out, err| {
            commands::translate::run(&translate_args(DialectArg::K8s), common, color, out, err)
        },
    );
    vixie || k8s
}

fn eq_cronie_args() -> EqArgs {
    EqArgs {
        left: "30 * * * *".to_string(),
        right: "30 0-23 * * *".to_string(),
        dialect: DialectArg::Vixie,
        runtime: Some(RuntimeArg::Cronie),
        tz: Some("America/New_York".to_string()),
        left_dialect: None,
        left_runtime: None,
        left_tz: None,
        right_dialect: None,
        right_runtime: None,
        right_tz: None,
        since: None,
        certify_trace: false,
        audit: false,
        emit_cert: None,
    }
}

fn beat_cronie_fold(common: &CommonOpts, color: bool, out: &mut dyn Write) -> bool {
    let eq = beat(
        out,
        &format!(
            "eq \"30 * * * *\" \"30 0-23 * * *\" --tz America/New_York --runtime cronie --now {DEMO_NOW}"
        ),
        "eq",
        |out, err| commands::eq::run(&eq_cronie_args(), common, color, out, err),
    );
    let why = beat(
        out,
        "why \"30 0-23 * * *\" --tz America/New_York --runtime cronie --at 2027-11-07T06:30:00Z",
        "why",
        |out, err| {
            commands::why::run(
                &WhyArgs {
                    schedule: ScheduleArgs {
                        expr: "30 0-23 * * *".to_string(),
                        dialect: DialectArg::Vixie,
                        runtime: Some(RuntimeArg::Cronie),
                        tz: Some("America/New_York".to_string()),
                    },
                    at: "2027-11-07T06:30:00Z".to_string(),
                },
                common,
                color,
                out,
                err,
            )
        },
    );
    eq || why
}

fn beat_eq_dialects(common: &CommonOpts, color: bool, out: &mut dyn Write) -> bool {
    let args = EqArgs {
        left: "0 0 */2 * 1".to_string(),
        right: "0 0 */2 * 1".to_string(),
        dialect: DialectArg::Vixie,
        runtime: None,
        tz: None,
        left_dialect: Some(DialectArg::Vixie),
        left_runtime: None,
        left_tz: None,
        right_dialect: Some(DialectArg::K8s),
        right_runtime: None,
        right_tz: None,
        since: None,
        certify_trace: false,
        audit: false,
        emit_cert: None,
    };
    beat(
        out,
        &format!(
            "eq --left-dialect vixie --right-dialect k8s \"0 0 */2 * 1\" \"0 0 */2 * 1\" --now {DEMO_NOW}"
        ),
        "eq",
        |out, err| commands::eq::run(&args, common, color, out, err),
    )
}

fn beat_translate_refused(common: &CommonOpts, color: bool, out: &mut dyn Write) -> bool {
    beat(
        out,
        &format!("translate --from vixie --to k8s \"0 0 */2 * 1\" --now {DEMO_NOW}"),
        "translate",
        |out, err| {
            commands::translate::run(
                &TranslateArgs {
                    expr: "0 0 */2 * 1".to_string(),
                    from: DialectArg::Vixie,
                    to: DialectArg::K8s,
                    from_runtime: None,
                    to_runtime: None,
                    tz: None,
                    to_tz: None,
                },
                common,
                color,
                out,
                err,
            )
        },
    )
}

fn beat_scan(common: &CommonOpts, color: bool, out: &mut dyn Write) -> bool {
    let _ = writeln!(out, "$ chronotary scan examples/trap-repo --now {DEMO_NOW}");
    let repo = match TempTrapRepo::create() {
        Ok(repo) => repo,
        Err(error) => {
            let _ = writeln!(
                out,
                "(skipped: the embedded trap repository could not be written: {})",
                escape_for_display(&error.to_string())
            );
            return false;
        }
    };
    let path = repo.root().to_string_lossy().into_owned();
    let result = capture(|out, err| {
        commands::scan::run(
            &ScanArgs {
                paths: vec![std::path::PathBuf::from(path)],
                output: None,
                fail_on: FailOnArg::Warning,
                runtime_crontab: CrontabRuntimeArg::Cronie,
                tz_crontab: None,
                assume_k8s_zone: None,
                collision_limit: 200,
                exclude: Vec::new(),
            },
            common,
            color,
            out,
            err,
        )
    });
    drop(repo);
    let _ = out.write_all(result.stdout.as_bytes());
    let _ = out.write_all(result.stderr.as_bytes());
    result.code == 7
}

fn pause(args: &DemoArgs, beat: usize, out: &mut dyn Write, err: &mut dyn Write) {
    if !args.pause || beat >= TOTAL_BEATS {
        return;
    }
    let _ = write!(out, "(press Enter for beat {}) ", beat + 1);
    let _ = out.flush();
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    let _ = writeln!(err);
}
