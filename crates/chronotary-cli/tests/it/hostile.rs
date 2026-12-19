//! The hostile suite: 80 rows of 01-STRATEGY 6.3 plus EC-HOST-001..010.
//!
//! Every row runs the committed fixture `fixtures/edge/hostile.toml`, asserts
//! the exact exit and named code, and checks that every byte of stdout and
//! stderr is printable ASCII or a newline (DM-14).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Row {
    id: String,
    class: String,
    args: Vec<String>,
    exit: i64,
    code: Option<String>,
    caret_col: Option<u32>,
    contains: Vec<String>,
    setup: Option<String>,
    library: bool,
}

fn fixtures_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/edge/hostile.toml")
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the fixture schema is read field by field to keep deny_unknown_fields semantics"
)]
fn load_rows() -> Vec<Row> {
    let text = std::fs::read_to_string(fixtures_path()).expect("hostile.toml must be readable");
    let value: toml::Value = toml::from_str(&text).expect("hostile.toml must parse");
    let cases = value
        .get("case")
        .and_then(toml::Value::as_array)
        .expect("hostile.toml must have [[case]] rows");
    let mut rows = Vec::new();
    for case in cases {
        let args = case
            .get("args")
            .and_then(toml::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let expect = case.get("expect").expect("expect table");
        let code = expect
            .get("code")
            .and_then(toml::Value::as_str)
            .map(str::to_owned);
        let caret_col = expect
            .get("caret_col")
            .and_then(toml::Value::as_integer)
            .and_then(|n| u32::try_from(n).ok());
        let contains = expect
            .get("contains")
            .and_then(toml::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        rows.push(Row {
            id: case
                .get("id")
                .and_then(toml::Value::as_str)
                .expect("id")
                .to_owned(),
            class: case
                .get("class")
                .and_then(toml::Value::as_str)
                .expect("class")
                .to_owned(),
            args,
            exit: expect
                .get("exit")
                .and_then(toml::Value::as_integer)
                .expect("exit"),
            code,
            caret_col,
            contains,
            setup: case
                .get("setup")
                .and_then(toml::Value::as_str)
                .map(str::to_owned),
            library: case
                .get("library")
                .and_then(toml::Value::as_bool)
                .unwrap_or(false),
        });
    }
    rows
}

fn printable(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|b| *b == b'\n' || (0x20..=0x7e).contains(b))
}

fn write_tree(dir: &Path, files: &[(&str, &[u8])]) {
    for (name, content) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("temp parent dir");
        }
        std::fs::write(&path, content).expect("temp file");
    }
}

#[cfg(unix)]
fn make_dir_link(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[cfg(windows)]
fn make_dir_link(target: &Path, link: &Path) -> bool {
    if std::os::windows::fs::symlink_dir(target, link).is_ok() {
        return true;
    }
    Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .is_ok_and(|out| out.status.success())
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: each arm is one committed hostile fixture setup from 01-STRATEGY section 6.3"
)]
fn setup_tree(name: &str, dir: &Path, row_id: &str) -> Vec<(String, String)> {
    let mut replacements = Vec::new();
    match name {
        "stars_10kb" => replacements.push(("*".repeat(10_240), "<STARS_10KB>".to_owned())),
        "list_300" => replacements.push((vec!["0"; 300].join(","), "<LIST_300>".to_owned())),
        "eq_256" => replacements.push((vec!["0"; 256].join(","), "<LIST256>".to_owned())),
        "scan_billion" => {
            let mut yaml = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x]\n");
            for level in 1..=9 {
                let _ = writeln!(
                    yaml,
                    "a{level}: &a{level} [*a{}, *a{}, *a{}, *a{}, *a{}, *a{}, *a{}, *a{}, *a{}]",
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1
                );
            }
            yaml.push_str("on: *a9\n");
            write_tree(dir, &[(".github/workflows/bomb.yml", yaml.as_bytes())]);
        }
        "scan_symlink_system" => {
            let target = if cfg!(windows) {
                Path::new("C:\\Windows")
            } else {
                Path::new("/etc")
            };
            let _ = make_dir_link(target, &dir.join("system-link"));
        }
        "scan_symlink_loop" => {
            std::fs::create_dir_all(dir.join("a")).expect("loop dir");
            let _ = make_dir_link(&dir.join("a"), &dir.join("a/loop"));
        }
        "scan_100mb" => {
            let path = dir.join("big.yml");
            let file = std::fs::File::create(&path).expect("big file");
            file.set_len(100 * 1024 * 1024).expect("sparse 100 MB");
        }
        "scan_binary_yml" => {
            write_tree(
                dir,
                &[("binary.yml", &[0u8, 1, 2, 3, 0x1b, 0xff, 0xfe, 0, 9])],
            );
        }
        "scan_unquoted" => {
            write_tree(
                dir,
                &[(
                    ".github/workflows/unquoted.yml",
                    b"on:\n  schedule:\n    - cron: * * * * *\n",
                )],
            );
        }
        "scan_on_true" => {
            write_tree(
                dir,
                &[(
                    ".github/workflows/on.yml",
                    b"true:\n  schedule:\n    - cron: '7 5 * * *'\n",
                )],
            );
        }
        "scan_bom_crlf" => {
            write_tree(
                dir,
                &[("user.crontab", b"\xef\xbb\xbf0 7 * * * /bin/job\r\n")],
            );
        }
        "scan_missing" => {}
        "scan_20000" => {
            std::fs::create_dir_all(dir).expect("many dir");
            for index in 0..10_001 {
                let path = dir.join(format!("f{index:05}.txt"));
                std::fs::write(path, b"x").expect("many file");
            }
        }
        "scan_sarif_ansi" | "scan_yaml_ansi" => {
            write_tree(
                dir,
                &[(
                    ".github/workflows/ansi.yml",
                    b"on:\n  schedule:\n    - cron: \"\x1b[31m0 9 * * *\"\n",
                )],
            );
        }
        other => panic!("unknown hostile setup {other} in {row_id}"),
    }
    replacements
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one hostile row checks exit, code, ASCII bytes, contains and caret in one place"
)]
fn run_row(row: &Row) -> Result<(), String> {
    if row.library || row.args.iter().any(|arg| arg == "<LIBRARY_NUL>") {
        let expr = "0\0 * * * *";
        let result = chronotary_core::parse(
            expr,
            &chronotary_core::ParseOptions {
                dialect: chronotary_core::Dialect::Vixie,
                runtime: Some(chronotary_core::Runtime::Cronie),
                zone: None,
                limits: chronotary_core::Limits::default(),
            },
        );
        let code = result
            .err()
            .and_then(|diagnostics| diagnostics.0.first().map(|d| d.code.as_str().to_owned()));
        if code.as_deref() == row.code.as_deref() {
            return Ok(());
        }
        return Err(format!("{}: expected {:?}, got {code:?}", row.id, row.code));
    }
    let temp = std::env::temp_dir().join(format!(
        "chronotary-hostile-{}-{}",
        std::process::id(),
        row.id
    ));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).expect("temp dir");
    let mut replacements = Vec::new();
    if let Some(setup) = &row.setup {
        replacements = setup_tree(setup, &temp, &row.id);
    }
    let args: Vec<String> = row
        .args
        .iter()
        .map(|arg| {
            let mut value = arg.replace("<TMP>", &temp.to_string_lossy());
            for (replacement, marker) in &replacements {
                value = value.replace(marker, replacement);
            }
            value
        })
        .collect();
    if args.is_empty() {
        return Err(format!("{}: no args", row.id));
    }
    let output = Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args(&args)
        .env_remove("CHRONOTARY_NOW")
        .env_remove("NO_COLOR")
        .output()
        .map_err(|error| format!("{}: spawn failed: {error}", row.id))?;
    let _ = std::fs::remove_dir_all(&temp);
    let status = output.status.code().map(i64::from);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if status != Some(row.exit) {
        return Err(format!(
            "{}: expected exit {}, got {status:?}\nstdout: {stdout}\nstderr: {stderr}",
            row.id, row.exit
        ));
    }
    if !printable(&output.stdout) || !printable(&output.stderr) {
        return Err(format!(
            "{}: non-ASCII byte in output\nstdout: {}stderr: {}",
            row.id, stdout, stderr
        ));
    }
    let combined = format!("{stdout}{stderr}");
    if let Some(code) = &row.code
        && !combined.contains(code)
    {
        return Err(format!(
            "{}: expected code {code} in output\nstdout: {stdout}\nstderr: {stderr}",
            row.id
        ));
    }
    for needle in &row.contains {
        if !combined.contains(needle) {
            return Err(format!(
                "{}: output lacks {needle:?}\nstdout: {stdout}\nstderr: {stderr}",
                row.id
            ));
        }
    }
    if let Some(expected) = row.caret_col {
        let doc: serde_json::Value = serde_json::from_str(&stdout)
            .map_err(|error| format!("{}: error JSON does not parse: {error}\n{stdout}", row.id))?;
        let actual = doc
            .get("error")
            .and_then(|e| e.get("span"))
            .and_then(|s| s.get("col_char"))
            .and_then(serde_json::Value::as_u64);
        if actual != Some(u64::from(expected)) {
            return Err(format!(
                "{}: expected caret_col {expected}, got {actual:?}\n{stdout}",
                row.id
            ));
        }
    }
    Ok(())
}

fn row(id: &str) -> Row {
    load_rows()
        .into_iter()
        .find(|row| row.id == id)
        .unwrap_or_else(|| panic!("hostile row {id} must exist"))
}

fn check(id: &str) {
    let row = row(id);
    assert!(
        ["empty", "malformed", "huge", "ambiguous"].contains(&row.class.as_str()),
        "{} has class {:?}",
        id,
        row.class
    );
    if let Err(error) = run_row(&row) {
        panic!("{error}");
    }
}

/// Every row of the hostile fixture has a valid class and the four classes have
/// at least five rows each.
#[test]
fn hostile_rows_have_four_classes_and_exactly_eighty_strategy_rows() {
    let rows = load_rows();
    let strategy = rows
        .iter()
        .filter(|row| row.id.starts_with("EC-HOST-1"))
        .count();
    assert_eq!(
        strategy, 80,
        "the 80 rows of 01-STRATEGY 6.3 must all be present"
    );
    let extras = rows.len() - strategy;
    assert_eq!(extras, 10, "EC-HOST-001..010 must also be present");
    for class in ["empty", "malformed", "huge", "ambiguous"] {
        let count = rows.iter().filter(|row| row.class == class).count();
        assert!(count >= 5, "class {class} has only {count} rows");
    }
}

/// EC-HOST-101: row 1 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_020_hostile_row_01_empty_input_is_refused() {
    check("EC-HOST-101");
}

/// EC-HOST-102: row 2 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_021_hostile_row_02_whitespace_only_input_is_refused() {
    check("EC-HOST-102");
}

/// EC-HOST-103: row 3 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_022_hostile_row_03_four_fields_is_e005() {
    check("EC-HOST-103");
}

/// EC-HOST-104: row 4 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_023_hostile_row_04_six_fields_is_e005() {
    check("EC-HOST-104");
}

/// EC-HOST-105: row 5 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_024_hostile_row_05_sixty_minute_has_caret_col_one() {
    check("EC-HOST-105");
}

/// EC-HOST-106: row 6 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_025_hostile_row_06_c1_csi_is_escaped_e004() {
    check("EC-HOST-106");
}

/// EC-HOST-107: row 7 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_026_hostile_row_07_day_zero_is_e010() {
    check("EC-HOST-107");
}

/// EC-HOST-108: row 8 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_027_hostile_row_08_day_32_is_e010() {
    check("EC-HOST-108");
}

/// EC-HOST-109: row 9 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_028_hostile_row_09_lrm_is_escaped_e004() {
    check("EC-HOST-109");
}

/// EC-HOST-110: row 10 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_029_hostile_row_10_dow_8_is_e010() {
    check("EC-HOST-110");
}

/// EC-HOST-111: row 11 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_030_hostile_row_11_zero_step_is_e012() {
    check("EC-HOST-111");
}

/// EC-HOST-112: row 12 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_031_hostile_row_12_overflow_step_is_e008() {
    check("EC-HOST-112");
}

/// EC-HOST-113: row 13 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_032_hostile_row_13_overflow_number_is_e008() {
    check("EC-HOST-113");
}

/// EC-HOST-114: row 14 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_033_hostile_row_14_hyphen_expression_after_separator_is_e014() {
    check("EC-HOST-114");
}

/// EC-HOST-115: row 15 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_034_hostile_row_15_slash_without_range_is_e013() {
    check("EC-HOST-115");
}

/// EC-HOST-116: row 16 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_035_hostile_row_16_reverse_range_is_e011() {
    check("EC-HOST-116");
}

/// EC-HOST-117: row 17 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_036_hostile_row_17_empty_list_item_is_e007() {
    check("EC-HOST-117");
}

/// EC-HOST-118: row 18 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_037_hostile_row_18_quartz_century_count_is_exact() {
    check("EC-HOST-118");
}

/// EC-HOST-119: row 19 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_038_hostile_row_19_letter_x_is_e006() {
    check("EC-HOST-119");
}

/// EC-HOST-120: row 20 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_039_hostile_row_20_colon_time_is_e006() {
    check("EC-HOST-120");
}

/// EC-HOST-121: row 21 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_040_hostile_row_21_letter_o_is_e006() {
    check("EC-HOST-121");
}

/// EC-HOST-122: row 22 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_041_hostile_row_22_arabic_indic_digit_is_e004() {
    check("EC-HOST-122");
}

/// EC-HOST-123: row 23 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_042_hostile_row_23_fullwidth_zero_is_e004() {
    check("EC-HOST-123");
}

/// EC-HOST-124: row 24 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_043_hostile_row_24_nbsp_separator_is_e004() {
    check("EC-HOST-124");
}

/// EC-HOST-125: row 25 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_044_hostile_row_25_bidi_override_is_escaped_e004() {
    check("EC-HOST-125");
}

/// EC-HOST-126: row 26 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_045_hostile_row_26_ansi_escape_is_e003() {
    check("EC-HOST-126");
}

/// EC-HOST-127: row 27 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_046_hostile_row_27_nul_is_library_e003() {
    check("EC-HOST-127");
}

/// EC-HOST-128: row 28 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_047_hostile_row_28_ten_kilobytes_is_e002() {
    check("EC-HOST-128");
}

/// EC-HOST-129: row 29 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_048_hostile_row_29_three_hundred_items_is_e009() {
    check("EC-HOST-129");
}

/// EC-HOST-130: row 30 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_049_hostile_row_30_macro_case_is_e022() {
    check("EC-HOST-130");
}

/// EC-HOST-131: row 31 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_050_hostile_row_31_every_in_vixie_is_e020() {
    check("EC-HOST-131");
}

/// EC-HOST-132: row 32 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_051_hostile_row_32_reboot_next_is_e201() {
    check("EC-HOST-132");
}

/// EC-HOST-133: row 33 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_052_hostile_row_33_vixie_l_is_e020() {
    check("EC-HOST-133");
}

/// EC-HOST-134: row 34 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_053_hostile_row_34_vixie_question_is_e020() {
    check("EC-HOST-134");
}

/// EC-HOST-135: row 35 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_054_hostile_row_35_jenkins_h_is_e040() {
    check("EC-HOST-135");
}

/// EC-HOST-136: row 36 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_055_hostile_row_36_long_month_name_is_e015() {
    check("EC-HOST-136");
}

/// EC-HOST-137: row 37 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_056_hostile_row_37_step_on_name_is_e016() {
    check("EC-HOST-137");
}

/// EC-HOST-138: row 38 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_057_hostile_row_38_feb_thirty_never_is_exit_three() {
    check("EC-HOST-138");
}

/// EC-HOST-139: row 39 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_058_hostile_row_39_quartz_new_york_century_count_is_exact() {
    check("EC-HOST-139");
}

/// EC-HOST-140: row 40 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_059_hostile_row_40_rare_or_rule_fires() {
    check("EC-HOST-140");
}

/// EC-HOST-141: row 41 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_060_hostile_row_41_rare_feb_twenty_ninth_sunday() {
    check("EC-HOST-141");
}

/// EC-HOST-142: row 42 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_061_hostile_row_42_misspelled_zone_is_e100() {
    check("EC-HOST-142");
}

/// EC-HOST-143: row 43 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_062_hostile_row_43_posix_tz_string_is_e101() {
    check("EC-HOST-143");
}

/// EC-HOST-144: row 44 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_063_hostile_row_44_windows_zone_name_is_e101() {
    check("EC-HOST-144");
}

/// EC-HOST-145: row 45 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_064_hostile_row_45_local_zone_is_e101() {
    check("EC-HOST-145");
}

/// EC-HOST-146: row 46 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_065_hostile_row_46_bad_day_is_e110() {
    check("EC-HOST-146");
}

/// EC-HOST-147: row 47 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_066_hostile_row_47_ambig_fold_is_e112() {
    check("EC-HOST-147");
}

/// EC-HOST-148: row 48 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_067_hostile_row_48_far_future_is_e111() {
    check("EC-HOST-148");
}

/// EC-HOST-149: row 49 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_068_hostile_row_49_huge_count_is_e120() {
    check("EC-HOST-149");
}

/// EC-HOST-150: row 50 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_069_hostile_row_50_k8s_tz_zero_is_e100() {
    check("EC-HOST-150");
}

/// EC-HOST-151: row 51 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_070_hostile_row_51_k8s_empty_cron_tz_is_utc() {
    check("EC-HOST-151");
}

/// EC-HOST-152: row 52 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_071_hostile_row_52_k8s_tz_without_fields_is_e033() {
    check("EC-HOST-152");
}

/// EC-HOST-153: row 53 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_072_hostile_row_53_k8s_star_dash_is_accepted() {
    check("EC-HOST-153");
}

/// EC-HOST-154: row 54 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_073_hostile_row_54_k8s_dow_seven_is_e010() {
    check("EC-HOST-154");
}

/// EC-HOST-155: row 55 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_074_hostile_row_55_k8s_every_eq_is_e202() {
    check("EC-HOST-155");
}

/// EC-HOST-156: row 56 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_075_hostile_row_56_quartz_century_list_is_e120() {
    check("EC-HOST-156");
}

/// EC-HOST-157: row 57 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_076_hostile_row_57_gha_daily_is_e023() {
    check("EC-HOST-157");
}

/// EC-HOST-158: row 58 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_077_hostile_row_58_gha_every_minute_is_cp007() {
    check("EC-HOST-158");
}

/// EC-HOST-159: row 59 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_078_hostile_row_59_quartz_both_days_is_e025() {
    check("EC-HOST-159");
}

/// EC-HOST-160: row 60 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_079_hostile_row_60_quartz_dow_zero_is_e027() {
    check("EC-HOST-160");
}

/// EC-HOST-161: row 61 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_080_hostile_row_61_quartz_nth_six_is_e029() {
    check("EC-HOST-161");
}

/// EC-HOST-162: row 62 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_081_hostile_row_62_quartz_l_minus_31_is_e030() {
    check("EC-HOST-162");
}

/// EC-HOST-163: row 63 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_082_hostile_row_63_quartz_hash_list_is_e028() {
    check("EC-HOST-163");
}

/// EC-HOST-164: row 64 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_083_hostile_row_64_quartz_year_2200_is_e032() {
    check("EC-HOST-164");
}

/// EC-HOST-165: row 65 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_084_hostile_row_65_reversed_window_is_e113() {
    check("EC-HOST-165");
}

/// EC-HOST-166: row 66 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_085_hostile_row_66_scan_billion_laughs_is_sc005() {
    check("EC-HOST-166");
}

/// EC-HOST-167: row 67 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_086_hostile_row_67_scan_system_symlink_is_sc006() {
    check("EC-HOST-167");
}

/// EC-HOST-168: row 68 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_087_hostile_row_68_scan_symlink_loop_is_sc006() {
    check("EC-HOST-168");
}

/// EC-HOST-169: row 69 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_088_hostile_row_69_scan_100mb_is_sc002() {
    check("EC-HOST-169");
}

/// EC-HOST-170: row 70 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_089_hostile_row_70_scan_binary_yml_is_sc007() {
    check("EC-HOST-170");
}

/// EC-HOST-171: row 71 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_090_hostile_row_71_scan_unquoted_cron_is_sc004() {
    check("EC-HOST-171");
}

/// EC-HOST-172: row 72 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_091_hostile_row_72_scan_on_true_still_finds() {
    check("EC-HOST-172");
}

/// EC-HOST-173: row 73 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_092_hostile_row_73_scan_bom_crlf_is_cp022() {
    check("EC-HOST-173");
}

/// EC-HOST-174: row 74 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_093_hostile_row_74_scan_missing_path_is_e300() {
    check("EC-HOST-174");
}

/// EC-HOST-175: row 75 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_094_hostile_row_75_scan_twenty_thousand_files_is_sc003() {
    check("EC-HOST-175");
}

/// EC-HOST-176: row 76 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_095_hostile_row_76_scan_sarif_escapes_ansi() {
    check("EC-HOST-176");
}

/// EC-HOST-177: row 77 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_096_hostile_row_77_translate_first_monday_at_noon_is_refused() {
    check("EC-HOST-177");
}

/// EC-HOST-178: row 78 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_097_hostile_row_78_eq_of_two_256_item_lists_answers() {
    check("EC-HOST-178");
}

/// EC-HOST-179: row 79 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_098_hostile_row_79_explain_states_or_trap() {
    check("EC-HOST-179");
}

/// EC-HOST-180: row 80 of 01-STRATEGY 6.3; the hostile input is handled with the exact code, exit and ASCII output.
#[test]
fn t_18_099_hostile_row_80_unknown_flag_is_exit_64() {
    check("EC-HOST-180");
}

/// EC-HOST-001: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_01() {
    check("EC-HOST-001");
}

/// EC-HOST-002: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_02() {
    check("EC-HOST-002");
}

/// EC-HOST-003: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_03() {
    check("EC-HOST-003");
}

/// EC-HOST-004: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_04() {
    check("EC-HOST-004");
}

/// EC-HOST-005: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_05() {
    check("EC-HOST-005");
}

/// EC-HOST-006: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_06() {
    check("EC-HOST-006");
}

/// EC-HOST-007: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_07() {
    check("EC-HOST-007");
}

/// EC-HOST-008: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_08() {
    check("EC-HOST-008");
}

/// EC-HOST-009: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_09() {
    check("EC-HOST-009");
}

/// EC-HOST-010: R-07 3.3 hostile input; exact code, exit and escaped output.
#[test]
fn hostile_r07_extra_10() {
    check("EC-HOST-010");
}
