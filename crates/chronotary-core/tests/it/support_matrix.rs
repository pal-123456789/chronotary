//! The dialect x construct support matrix (T-18-010, T-18-011).
//!
//! Every cell of `docs/SUPPORT_MATRIX.md` is either supported, refused with a
//! named code, or n/a. The test feeds a minimal example per cell and asserts
//! the outcome; a blank cell fails.

use chronotary_core::{Limits, ParseOptions, parse};

use crate::common::{dialect_of, repo_root};

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

fn dialect_of_column(header: &str) -> Option<&'static str> {
    let lower = header.to_ascii_lowercase();
    if lower.starts_with("vixie") {
        Some("vixie")
    } else if lower.starts_with("posix") {
        Some("posix")
    } else if lower.starts_with("gha") {
        Some("gha")
    } else if lower.starts_with("k8s") {
        Some("k8s")
    } else if lower.starts_with("quartz") {
        Some("quartz")
    } else if lower.starts_with("spring") {
        Some("spring")
    } else if lower.starts_with("aws") {
        Some("aws")
    } else if lower.starts_with("systemd") {
        Some("systemd")
    } else {
        None
    }
}

/// Check that no cell of the matrix table is blank.
pub fn check_matrix_text(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut columns: Option<usize> = None;
    for (number, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("| Construct") {
            columns = Some(cells(trimmed).len());
            continue;
        }
        if columns.is_none() || !trimmed.starts_with('|') {
            continue;
        }
        if trimmed.contains("---") {
            continue;
        }
        let row = cells(trimmed);
        if row.len() != columns.unwrap_or(0) {
            problems.push(format!(
                "line {}: {} cells, expected {}",
                number + 1,
                row.len(),
                columns.unwrap_or(0)
            ));
        }
        for (index, cell) in row.iter().enumerate() {
            if cell.is_empty() {
                problems.push(format!(
                    "line {} column {}: blank cell",
                    number + 1,
                    index + 1
                ));
            }
        }
    }
    if columns.is_none() {
        problems.push("matrix has no header row".to_owned());
    }
    problems
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one minimal example per construct and dialect cell of the generated matrix"
)]
fn example_for(construct: &str, dialect: &str) -> &'static str {
    if dialect == "aws" {
        return aws_example(construct);
    }
    let quartz = dialect == "quartz";
    // Quartz and Spring both use six fields; the cell expectations differ.
    let six = quartz || dialect == "spring";
    if construct.contains("OnCalendar") {
        return if dialect == "systemd" {
            "*-*-* 01:30"
        } else {
            "* * * * *"
        };
    }
    if dialect == "systemd" {
        return systemd_example_for(construct).unwrap_or("*-*-*");
    }
    if construct.starts_with("`*`") {
        return if six { "* * * * * ?" } else { "* * * * *" };
    }
    if construct.starts_with("`a-b`") {
        return if six { "0 0 0 1-5 * ?" } else { "0 0 1-5 * *" };
    }
    if construct.starts_with("`/n`") {
        return if six {
            "0 */15 * * * ?"
        } else {
            "*/15 * * * *"
        };
    }
    if construct.starts_with("list") {
        return if six {
            "0 0 0 1,15 * ?"
        } else {
            "0 0 1,15 * *"
        };
    }
    if construct.starts_with("names") {
        return if six {
            "0 0 0 ? JAN MON"
        } else {
            "0 0 * JAN MON"
        };
    }
    if construct.starts_with("`?`") {
        return if six { "0 0 0 ? * *" } else { "0 0 ? * *" };
    }
    if construct.starts_with("`L`") {
        return if six { "0 0 0 L * ?" } else { "0 0 L * *" };
    }
    if construct.starts_with("`L-n`") {
        return if six { "0 0 0 L-3 * ?" } else { "0 0 L-3 * *" };
    }
    if construct.starts_with("`LW`") {
        return if six { "0 0 0 LW * ?" } else { "0 0 LW * *" };
    }
    if construct.starts_with("`#`") {
        return if six {
            "0 0 0 ? * MON#1"
        } else {
            "0 0 * * MON#1"
        };
    }
    if construct.starts_with("year field") {
        return if six {
            "0 0 0 1 1 ? 2027"
        } else {
            "0 0 0 1 1 * 2027"
        };
    }
    if construct.starts_with("seconds field") {
        return if six { "0 0 0 * * ?" } else { "0 0 0 * * *" };
    }
    if construct.starts_with("`@daily`") {
        return "@daily";
    }
    if construct.starts_with("`@reboot`") {
        return "@reboot";
    }
    if construct.starts_with("`@every") {
        return if dialect == "k8s" {
            "@every 1h"
        } else {
            "@every 5m"
        };
    }
    if construct.starts_with("`~`") {
        return if six {
            "0 6~15 * * * ?"
        } else {
            "0 6~15 * * *"
        };
    }
    if construct.starts_with("`H`") {
        return if six { "H H * * * ?" } else { "H H * * *" };
    }
    if construct.starts_with("`TZ=`") {
        return if quartz {
            "TZ=UTC 0 0 0 * * ?"
        } else {
            "TZ=UTC 0 0 * * *"
        };
    }
    if construct.starts_with("`$`") {
        return if six { "0 0 0 $ * ?" } else { "0 0 $ * *" };
    }
    if construct.starts_with("DOW `7`") {
        return if six { "0 0 0 ? * 7" } else { "* * * * 7" };
    }
    if construct.starts_with("DOW `0`") {
        return if six { "0 0 0 ? * 0" } else { "* * * * 0" };
    }
    if construct.starts_with("`rate()`") {
        return "rate(5 minutes)";
    }
    if construct.starts_with("DOM and DOW") {
        return if six { "0 0 0 1 * 1" } else { "0 0 1 * 1" };
    }
    "* * * * *"
}

/// The minimal systemd `OnCalendar=` spec that exercises one matrix construct.
fn systemd_example_for(construct: &str) -> Option<&'static str> {
    if construct.starts_with("`*`") {
        return Some("*-*-*");
    }
    if construct.starts_with("`a-b`") {
        return Some("*-*-1..5");
    }
    if construct.starts_with("`/n`") {
        return Some("*-*-* 00/15:00");
    }
    if construct.starts_with("list") {
        return Some("*-*-1,15");
    }
    if construct.starts_with("names") {
        return Some("Mon");
    }
    if construct.starts_with("year field") {
        return Some("2027-01-01");
    }
    if construct.starts_with("seconds field") {
        return Some("*-*-* 00:00:05");
    }
    if construct.starts_with("`@daily`") {
        return Some("daily");
    }
    if construct.starts_with("DOM and DOW") {
        return Some("Sat *-*-1..7 18:00");
    }
    None
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one minimal AWS example per construct row of the support matrix"
)]
fn aws_example(construct: &str) -> &'static str {
    if construct.starts_with("`*`") {
        return "cron(* * * * ? *)";
    }
    if construct.starts_with("`a-b`") {
        return "cron(0 0 1-5 * ? *)";
    }
    if construct.starts_with("`/n`") {
        return "cron(0 */15 * * ? *)";
    }
    if construct.starts_with("list") {
        return "cron(0 0 1,15 * ? *)";
    }
    if construct.starts_with("names") {
        return "cron(0 0 ? JAN MON *)";
    }
    if construct.starts_with("`?`") {
        return "cron(0 0 ? * * *)";
    }
    if construct.starts_with("`L`") {
        return "cron(0 0 L * ? *)";
    }
    if construct.starts_with("`L-n`") {
        return "cron(0 0 L-3 * ? *)";
    }
    if construct.starts_with("`LW`") {
        return "cron(0 0 14W * ? *)";
    }
    if construct.starts_with("`#`") {
        return "cron(0 0 ? * MON#1 *)";
    }
    if construct.starts_with("year field") {
        return "cron(0 0 1 1 ? 2027)";
    }
    if construct.starts_with("seconds field") {
        return "cron(0 0 0 * * ? *)";
    }
    if construct.starts_with("`@daily`") {
        return "@daily";
    }
    if construct.starts_with("`@reboot`") {
        return "@reboot";
    }
    if construct.starts_with("`@every") {
        return "@every 5m";
    }
    if construct.starts_with("`~`") {
        return "cron(0 6~15 * * ? *)";
    }
    if construct.starts_with("`H`") {
        return "cron(H H * * ? *)";
    }
    if construct.starts_with("`TZ=`") {
        return "cron(TZ=UTC 0 0 * * ? *)";
    }
    if construct.starts_with("`$`") {
        return "cron(0 0 $ * ? *)";
    }
    if construct.starts_with("DOW `7`") {
        return "cron(0 0 ? * 7 *)";
    }
    if construct.starts_with("DOW `0`") {
        return "cron(0 0 ? * 0 *)";
    }
    if construct.starts_with("`rate()`") {
        return "rate(5 minutes)";
    }
    if construct.starts_with("DOM and DOW") {
        return "cron(0 0 1 * 1 *)";
    }
    "cron(* * * * ? *)"
}

fn first_ecode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 4 <= bytes.len() {
        if bytes[index] == b'E' && bytes[index + 1..index + 4].iter().all(u8::is_ascii_digit) {
            return Some(text[index..index + 4].to_owned());
        }
        index += 1;
    }
    None
}

fn check_cell(construct: &str, dialect: &str, cell: &str) -> Result<(), String> {
    if cell == "n/a" || cell == "—" || cell == "-" {
        return Ok(());
    }
    let expr = example_for(construct, dialect);
    let result = parse(
        expr,
        &ParseOptions {
            dialect: dialect_of(dialect),
            runtime: None,
            zone: None,
            limits: Limits::default(),
        },
    );
    if cell.contains("refused (not shipped)") {
        let expected = first_ecode(cell).unwrap_or_else(|| "E034".to_owned());
        return match result {
            Err(diagnostics) => {
                let code = diagnostics.0.first().map(|d| d.code.as_str().to_owned());
                if code.as_deref() == Some(expected.as_str()) {
                    Ok(())
                } else {
                    Err(format!(
                        "{construct} / {dialect}: expected {expected}, got {code:?} for {expr:?}"
                    ))
                }
            }
            Ok(_) => Err(format!(
                "{construct} / {dialect}: expected {expected}, parsed {expr:?}"
            )),
        };
    }
    if cell.starts_with('S') {
        return result.map(|_| ()).map_err(|diagnostics| {
            format!("{construct} / {dialect}: expected supported, got {diagnostics} for {expr:?}")
        });
    }
    if let Some(expected) = first_ecode(cell) {
        return match result {
            Err(diagnostics) => {
                let code = diagnostics.0.first().map(|d| d.code.as_str().to_owned());
                if code.as_deref() == Some(expected.as_str()) {
                    Ok(())
                } else {
                    Err(format!(
                        "{construct} / {dialect}: expected {expected}, got {code:?} for {expr:?}"
                    ))
                }
            }
            Ok(_) => Err(format!(
                "{construct} / {dialect}: expected {expected}, parsed {expr:?}"
            )),
        };
    }
    Err(format!("{construct} / {dialect}: unknown cell {cell:?}"))
}

/// T-18-010: every support-matrix cell is never blank and matches the parser.
#[test]
fn t_18_010_support_matrix_cells_are_never_blank() {
    let path = repo_root().join("docs/SUPPORT_MATRIX.md");
    let text = std::fs::read_to_string(&path).expect("docs/SUPPORT_MATRIX.md must exist");
    let blank = check_matrix_text(&text);
    assert!(blank.is_empty(), "{}", blank.join("\n"));
    let mut headers: Vec<String> = Vec::new();
    let mut problems = Vec::new();
    let mut checked = 0usize;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("| Construct") {
            headers = cells(trimmed).into_iter().skip(1).collect();
            continue;
        }
        if headers.is_empty() || !trimmed.starts_with('|') || trimmed.contains("---") {
            continue;
        }
        let row = cells(trimmed);
        let Some(construct) = row.first() else {
            continue;
        };
        for (index, cell) in row.iter().skip(1).enumerate() {
            let Some(header) = headers.get(index) else {
                continue;
            };
            let Some(dialect) = dialect_of_column(header) else {
                problems.push(format!("unknown matrix column {header:?}"));
                continue;
            };
            checked += 1;
            if let Err(problem) = check_cell(construct, dialect, cell) {
                problems.push(problem);
            }
        }
    }
    assert!(checked >= 100, "only {checked} cells checked");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// T-18-011: a blank support-matrix cell is reported by name.
#[test]
fn t_18_011_blank_cell_is_reported() {
    let matrix = "| Construct | vixie |\n|---|---|\n| `*` |  |";
    let problems = check_matrix_text(matrix);
    assert!(problems.iter().any(|problem| problem.contains("blank")));
}
