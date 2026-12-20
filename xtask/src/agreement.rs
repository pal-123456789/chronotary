//! `cargo xtask agreement`: the earned-divergence matrix from committed answers.

use anyhow::Result;
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::docs_check::{ComparatorRun, run_comparator_raw};

const USAGE: &str = "usage: cargo xtask agreement [--verify] [--format summary|json]";
const SCHEMA: &str = "chronotary/agreement/v1";
const ROWS: [&str; 6] = ["vixie", "k8s", "quartz", "dst", "accept", "rare"];

/// One oracle entry of the aggregate fixture manifest.
#[derive(Debug, Deserialize)]
struct ManifestOracle {
    oracle: String,
    answer_file: String,
    #[serde(default)]
    answer_lines: usize,
}

/// The aggregate fixture manifest, limited to the keys the matrix needs.
#[derive(Debug, Deserialize)]
struct Manifest {
    schema: String,
    oracles: Vec<ManifestOracle>,
}

/// One agreement matrix cell; field order is the contract order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
struct Cell {
    agree: usize,
    excused: BTreeMap<String, usize>,
    unruled: usize,
    skipped: usize,
}

/// The six-by-columns grid, serialized in the fixed row and column order.
#[derive(Debug)]
struct Cells {
    columns: Vec<String>,
    data: BTreeMap<String, BTreeMap<String, Cell>>,
}

impl Cells {
    fn new(columns: &[String]) -> Self {
        let mut data = BTreeMap::new();
        for row in ROWS {
            let mut cells = BTreeMap::new();
            for column in columns {
                cells.insert(column.clone(), Cell::default());
            }
            data.insert(row.to_string(), cells);
        }
        Self {
            columns: columns.to_vec(),
            data,
        }
    }

    fn cell_mut(&mut self, row: &str, column: &str) -> Result<&mut Cell, String> {
        let cells = self
            .data
            .get_mut(row)
            .ok_or_else(|| format!("unknown agreement row `{row}`"))?;
        cells
            .get_mut(column)
            .ok_or_else(|| format!("unknown agreement column `{column}`"))
    }
}

impl Serialize for Cells {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(ROWS.len()))?;
        for row in ROWS {
            let row_cells = self.data.get(row);
            let ordered = OrderedCells {
                columns: &self.columns,
                cells: row_cells,
            };
            map.serialize_entry(row, &ordered)?;
        }
        map.end()
    }
}

/// One matrix row serialized in the shipped column order.
struct OrderedCells<'a> {
    columns: &'a [String],
    cells: Option<&'a BTreeMap<String, Cell>>,
}

impl Serialize for OrderedCells<'_> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut map = serializer.serialize_map(Some(self.columns.len()))?;
        for column in self.columns {
            let cell = self
                .cells
                .and_then(|cells| cells.get(column))
                .cloned()
                .unwrap_or_default();
            map.serialize_entry(column, &cell)?;
        }
        map.end()
    }
}

/// The whole agreement matrix, serialized with the contract's key order.
#[derive(Debug, Serialize)]
struct Agreement {
    schema: &'static str,
    tzdata: String,
    rows: Vec<&'static str>,
    columns: Vec<String>,
    cells: Cells,
    unruled_total: usize,
}

/// Sums over the full matrix, used by the summary line.
#[derive(Debug, Default, PartialEq, Eq)]
struct Totals {
    answers: usize,
    agree: usize,
    excused: usize,
    skipped: usize,
    unruled: usize,
}

impl Agreement {
    fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for row in self.cells.data.values() {
            for cell in row.values() {
                let excused: usize = cell.excused.values().copied().sum();
                let answers = cell
                    .agree
                    .saturating_add(excused)
                    .saturating_add(cell.unruled)
                    .saturating_add(cell.skipped);
                totals.answers = totals.answers.saturating_add(answers);
                totals.agree = totals.agree.saturating_add(cell.agree);
                totals.excused = totals.excused.saturating_add(excused);
                totals.skipped = totals.skipped.saturating_add(cell.skipped);
                totals.unruled = totals.unruled.saturating_add(cell.unruled);
            }
        }
        totals
    }

    fn problems(&self) -> Vec<String> {
        if self.unruled_total == 0 {
            Vec::new()
        } else {
            vec![format!(
                "{} unruled mismatches (see the cell table in the agreement report)",
                self.unruled_total
            )]
        }
    }
}

/// One comparator cell line before aggregation across profiles.
#[derive(Debug)]
struct RawCell {
    oracle: String,
    profile: String,
    set: String,
    rows: usize,
    agree: usize,
    unruled: usize,
    skipped: usize,
}

/// One comparator excused line before aggregation across profiles.
#[derive(Debug)]
struct RawExcuse {
    oracle: String,
    profile: String,
    set: String,
    id: String,
    count: usize,
}

/// The options accepted by `cargo xtask agreement`.
enum Format {
    Summary,
    Json,
}

struct Options {
    verify: bool,
    format: Format,
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        verify: false,
        format: Format::Summary,
    };
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--verify" => {
                options.verify = true;
                index += 1;
            }
            "--format" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("missing value for --format\n{USAGE}"));
                };
                options.format = parse_format(value)?;
                index += 2;
            }
            other if other.starts_with("--format=") => {
                options.format = parse_format(&other["--format=".len()..])?;
                index += 1;
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    Ok(options)
}

fn parse_format(value: &str) -> Result<Format, String> {
    match value {
        "summary" => Ok(Format::Summary),
        "json" => Ok(Format::Json),
        other => Err(format!("unknown format `{other}`\n{USAGE}")),
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn target_dir(root: &Path) -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(value) => {
            let path = PathBuf::from(value);
            if path.as_os_str().is_empty() {
                root.join("target")
            } else if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        }
        None => root.join("target"),
    }
}

fn display_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn load_columns(root: &Path) -> Result<Vec<String>, String> {
    let path = root.join("fixtures/oracle/manifest.json");
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let manifest: Manifest =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    if manifest.schema != "chronotary/oracle-manifest/v1" {
        return Err(format!(
            "{}: schema {:?} is not chronotary/oracle-manifest/v1",
            path.display(),
            manifest.schema
        ));
    }
    let mut columns: Vec<String> = Vec::new();
    for entry in manifest.oracles {
        let shipped = entry.answer_lines > 0 && root.join(&entry.answer_file).is_file();
        if shipped && !columns.contains(&entry.oracle) {
            columns.push(entry.oracle);
        }
    }
    if columns.is_empty() {
        return Err(format!(
            "{}: no shipped oracles with a committed answer file",
            path.display()
        ));
    }
    Ok(columns)
}

fn load_ruling_ids(root: &Path) -> Result<BTreeSet<String>, String> {
    let path = root.join("fixtures/oracle/divergences.toml");
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut ids = BTreeSet::new();
    if let Some(rulings) = value.get("ruling").and_then(toml::Value::as_array) {
        for ruling in rulings {
            let id = ruling
                .get("id")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| format!("{}: a ruling has no id", path.display()))?;
            ids.insert(id.to_string());
        }
    }
    Ok(ids)
}

fn parse_fields<'a>(tail: &'a str, line: &str) -> Result<BTreeMap<&'a str, &'a str>, String> {
    let mut fields = BTreeMap::new();
    for token in tail.split_whitespace() {
        let Some((key, value)) = token.split_once('=') else {
            return Err(format!("malformed agreement line: {line}"));
        };
        if fields.insert(key, value).is_some() {
            return Err(format!("duplicate field `{key}` in agreement line: {line}"));
        }
    }
    Ok(fields)
}

fn required<'a>(
    fields: &BTreeMap<&'a str, &'a str>,
    key: &str,
    line: &str,
) -> Result<&'a str, String> {
    fields
        .get(key)
        .copied()
        .ok_or_else(|| format!("agreement line lacks `{key}`: {line}"))
}

fn number(fields: &BTreeMap<&str, &str>, key: &str, line: &str) -> Result<usize, String> {
    let raw = required(fields, key, line)?;
    raw.parse::<usize>()
        .map_err(|error| format!("agreement {key}={raw:?} is not a count: {error}"))
}

fn parse_comparator_output(stdout: &str) -> Result<(Vec<RawCell>, Vec<RawExcuse>), String> {
    let mut cells = Vec::new();
    let mut excuses = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("agreement ") else {
            continue;
        };
        let Some((kind, tail)) = rest.split_once(' ') else {
            return Err(format!("malformed agreement line: {trimmed}"));
        };
        let fields = parse_fields(tail, trimmed)?;
        let text = |key: &str| required(&fields, key, trimmed).map(str::to_string);
        match kind {
            "cell" => cells.push(RawCell {
                oracle: text("oracle")?,
                profile: text("profile")?,
                set: text("set")?,
                rows: number(&fields, "rows", trimmed)?,
                agree: number(&fields, "agree", trimmed)?,
                unruled: number(&fields, "unruled", trimmed)?,
                skipped: number(&fields, "skipped", trimmed)?,
            }),
            "excused" => excuses.push(RawExcuse {
                oracle: text("oracle")?,
                profile: text("profile")?,
                set: text("set")?,
                id: text("id")?,
                count: number(&fields, "count", trimmed)?,
            }),
            other => return Err(format!("unknown agreement line kind `{other}`")),
        }
    }
    Ok((cells, excuses))
}

type CellKey = (String, String, String);
type ExcuseMap = BTreeMap<CellKey, BTreeMap<String, usize>>;

fn cell_key(oracle: &str, profile: &str, set: &str) -> CellKey {
    (oracle.to_string(), profile.to_string(), set.to_string())
}

fn index_cells(
    raw_cells: Vec<RawCell>,
    columns: &[String],
    shipped: &BTreeSet<&str>,
) -> Result<BTreeMap<CellKey, RawCell>, String> {
    if raw_cells.is_empty() {
        return Err("the comparator printed no agreement cells".to_string());
    }
    let mut cells_by_key: BTreeMap<CellKey, RawCell> = BTreeMap::new();
    for cell in raw_cells {
        validate_cell(&cell, shipped)?;
        let key = cell_key(&cell.oracle, &cell.profile, &cell.set);
        if cells_by_key.insert(key, cell).is_some() {
            return Err("the comparator printed a duplicate agreement cell".to_string());
        }
    }
    for column in columns {
        if !cells_by_key.values().any(|cell| cell.oracle == *column) {
            return Err(format!(
                "the comparator printed no cells for shipped oracle `{column}`"
            ));
        }
    }
    Ok(cells_by_key)
}

fn fill_cells(
    cells_by_key: &BTreeMap<CellKey, RawCell>,
    excuse_by_key: &ExcuseMap,
    columns: &[String],
) -> Result<Cells, String> {
    let mut cells = Cells::new(columns);
    for (key, raw) in cells_by_key {
        let excused = excuse_by_key.get(key).cloned().unwrap_or_default();
        let excused_total = excused.values().copied().sum::<usize>();
        let accounted = raw
            .agree
            .saturating_add(excused_total)
            .saturating_add(raw.unruled)
            .saturating_add(raw.skipped);
        if accounted != raw.rows {
            return Err(format!(
                "comparator cell {} {} {}: rows {} != agree {} + excused {} + unruled {} + skipped {}",
                raw.oracle,
                raw.profile,
                raw.set,
                raw.rows,
                raw.agree,
                excused_total,
                raw.unruled,
                raw.skipped
            ));
        }
        let cell = cells.cell_mut(&raw.set, &raw.oracle)?;
        cell.agree = cell.agree.saturating_add(raw.agree);
        cell.unruled = cell.unruled.saturating_add(raw.unruled);
        cell.skipped = cell.skipped.saturating_add(raw.skipped);
        for (id, count) in excused {
            let entry = cell.excused.entry(id).or_default();
            *entry = entry.saturating_add(count);
        }
    }
    Ok(cells)
}

fn total_unruled(cells: &Cells) -> usize {
    let mut unruled_total = 0usize;
    for row in cells.data.values() {
        for cell in row.values() {
            unruled_total = unruled_total.saturating_add(cell.unruled);
        }
    }
    unruled_total
}

fn build_agreement(
    columns: Vec<String>,
    tzdata: &str,
    stdout: &str,
    known_ruling_ids: &BTreeSet<String>,
) -> Result<Agreement, String> {
    let (raw_cells, raw_excuses) = parse_comparator_output(stdout)?;
    let shipped: BTreeSet<&str> = columns.iter().map(String::as_str).collect();
    let cells_by_key = index_cells(raw_cells, &columns, &shipped)?;
    let excuse_by_key = collect_excuses(raw_excuses, &shipped, known_ruling_ids, &cells_by_key)?;
    let cells = fill_cells(&cells_by_key, &excuse_by_key, &columns)?;
    let unruled_total = total_unruled(&cells);
    Ok(Agreement {
        schema: SCHEMA,
        tzdata: tzdata.to_string(),
        rows: ROWS.to_vec(),
        columns,
        cells,
        unruled_total,
    })
}

fn validate_cell(cell: &RawCell, shipped: &BTreeSet<&str>) -> Result<(), String> {
    if !ROWS.contains(&cell.set.as_str()) {
        return Err(format!(
            "comparator reported unknown query set `{}` for oracle `{}`",
            cell.set, cell.oracle
        ));
    }
    if !shipped.contains(cell.oracle.as_str()) {
        return Err(format!(
            "comparator reported oracle `{}` which is not a shipped column",
            cell.oracle
        ));
    }
    if cell.profile.is_empty() {
        return Err(format!(
            "comparator reported an empty profile for oracle `{}` set `{}`",
            cell.oracle, cell.set
        ));
    }
    Ok(())
}

fn collect_excuses(
    raw_excuses: Vec<RawExcuse>,
    shipped: &BTreeSet<&str>,
    known_ruling_ids: &BTreeSet<String>,
    cells_by_key: &BTreeMap<CellKey, RawCell>,
) -> Result<ExcuseMap, String> {
    let mut excuse_by_key: ExcuseMap = BTreeMap::new();
    for excuse in raw_excuses {
        if !ROWS.contains(&excuse.set.as_str()) {
            return Err(format!(
                "comparator excused rows in unknown query set `{}`",
                excuse.set
            ));
        }
        if !shipped.contains(excuse.oracle.as_str()) {
            return Err(format!(
                "comparator excused rows for oracle `{}` which is not a shipped column",
                excuse.oracle
            ));
        }
        if !known_ruling_ids.contains(&excuse.id) {
            return Err(format!(
                "comparator excused rows under unknown divergence id `{}`",
                excuse.id
            ));
        }
        let key = cell_key(&excuse.oracle, &excuse.profile, &excuse.set);
        if !cells_by_key.contains_key(&key) {
            return Err(format!(
                "comparator excused rows for a cell it did not report: {} {} {}",
                excuse.oracle, excuse.profile, excuse.set
            ));
        }
        let entry = excuse_by_key
            .entry(key)
            .or_default()
            .entry(excuse.id)
            .or_default();
        *entry = entry.saturating_add(excuse.count);
    }
    Ok(excuse_by_key)
}

fn tail_text(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    let mut start = text.len() - limit;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

fn encode(agreement: &Agreement) -> Result<String, Vec<String>> {
    let mut text = serde_json::to_string_pretty(agreement)
        .map_err(|error| vec![format!("encode agreement.json: {error}")])?;
    text.push('\n');
    Ok(text)
}

fn write_or_verify(root: &Path, path: &Path, text: &str, verify: bool, problems: &mut Vec<String>) {
    if verify {
        match fs::read_to_string(path) {
            Ok(existing) if existing == text => {}
            Ok(_) => problems.push(format!(
                "{} is stale; run `cargo xtask agreement`",
                display_path(root, path)
            )),
            Err(error) => problems.push(format!(
                "{}: {error}; run `cargo xtask agreement`",
                display_path(root, path)
            )),
        }
        return;
    }
    let result = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(path, text));
    if let Err(error) = result {
        problems.push(format!("{}: {error}", display_path(root, path)));
    }
}

fn build_run_agreement(
    columns: Vec<String>,
    known_ruling_ids: &BTreeSet<String>,
    run: &ComparatorRun,
) -> Result<Agreement, Vec<String>> {
    match build_agreement(
        columns,
        chronotary_core::tzdata_version(),
        &run.stdout,
        known_ruling_ids,
    ) {
        Ok(agreement) => Ok(agreement),
        Err(message) => {
            if run.success {
                return Err(vec![message]);
            }
            let detail = tail_text(run.stderr.trim(), 2_000);
            Err(vec![format!(
                "the P-015 comparator test failed: {message}\n{detail}"
            )])
        }
    }
}

fn prepare(
    root: &Path,
    options: &Options,
) -> Result<(Agreement, String, Vec<String>, PathBuf), Vec<String>> {
    let columns = load_columns(root).map_err(|error| vec![error])?;
    let known_ruling_ids = load_ruling_ids(root).map_err(|error| vec![error])?;
    let run = run_comparator_raw(root).map_err(|error| vec![error])?;
    let agreement = build_run_agreement(columns, &known_ruling_ids, &run)?;
    let mut problems = agreement.problems();
    if !run.success && agreement.unruled_total == 0 {
        let detail = tail_text(run.stderr.trim(), 2_000);
        problems.push(format!("the P-015 comparator test failed:\n{detail}"));
    }
    let text = encode(&agreement)?;
    let path = target_dir(root).join("chronotary").join("agreement.json");
    write_or_verify(root, &path, &text, options.verify, &mut problems);
    Ok((agreement, text, problems, path))
}

fn report_json(text: &str, problems: &[String]) -> ExitCode {
    if problems.is_empty() {
        print!("{text}");
        ExitCode::SUCCESS
    } else {
        for problem in problems {
            eprintln!("problem: {problem}");
        }
        eprintln!("xtask agreement: FAILED ({} problems)", problems.len());
        ExitCode::from(1)
    }
}

fn report_summary(
    root: &Path,
    options: &Options,
    agreement: &Agreement,
    problems: &[String],
    path: &Path,
) -> ExitCode {
    let totals = agreement.totals();
    println!(
        "agreement: tzdata {}; {} rows x {} shipped oracles; {} answers; agree {}, excused {}, skipped {}, unruled {}",
        agreement.tzdata,
        agreement.rows.len(),
        agreement.columns.len(),
        totals.answers,
        totals.agree,
        totals.excused,
        totals.skipped,
        totals.unruled
    );
    for problem in problems {
        println!("problem: {problem}");
    }
    if !problems.is_empty() {
        println!("xtask agreement: FAILED ({} problems)", problems.len());
        return ExitCode::from(1);
    }
    let shown = display_path(root, path);
    if options.verify {
        println!("agreement: {shown} is up to date");
    }
    println!("xtask agreement: OK ({shown})");
    ExitCode::SUCCESS
}

fn execute(root: &Path, options: &Options) -> Result<ExitCode, Vec<String>> {
    let (agreement, text, problems, path) = prepare(root, options)?;
    Ok(match options.format {
        Format::Json => report_json(&text, &problems),
        Format::Summary => report_summary(root, options, &agreement, &problems, &path),
    })
}

/// Compute the agreement matrix and return exit code 0, 1 or 64.
pub fn run(args: &[String]) -> ExitCode {
    let options = match parse_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(64);
        }
    };
    let root = repo_root();
    match execute(&root, &options) {
        Ok(code) => code,
        Err(problems) => {
            for problem in &problems {
                println!("problem: {problem}");
            }
            println!("xtask agreement: FAILED ({} problems)", problems.len());
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Agreement, ROWS, build_agreement, load_columns, parse_comparator_output, parse_options,
    };
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::PathBuf;

    fn known(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_string()).collect()
    }

    /// The matrix JSON keeps the v1 schema, fixed row order and cell field order.
    #[test]
    fn agreement_json_keeps_the_v1_schema_and_field_order() {
        let stdout = "\
agreement cell oracle=robfig-v3.0.1 profile=robfig set=k8s rows=2 agree=1 unruled=0 skipped=1
agreement cell oracle=cronsim-2.9 profile=cronsim set=k8s rows=2 agree=1 unruled=0 skipped=0
agreement excused oracle=cronsim-2.9 profile=cronsim set=k8s id=DIV-A count=1
";
        let agreement = build_agreement(
            vec!["robfig-v3.0.1".to_string(), "cronsim-2.9".to_string()],
            "2026f",
            stdout,
            &known(&["DIV-A"]),
        )
        .expect("the matrix builds");
        let text = serde_json::to_string(&agreement).expect("the matrix serializes");
        assert!(text.starts_with(
            "{\"schema\":\"chronotary/agreement/v1\",\"tzdata\":\"2026f\",\"rows\":[\"vixie\",\"k8s\",\"quartz\",\"dst\",\"accept\",\"rare\"],\"columns\":[\"robfig-v3.0.1\",\"cronsim-2.9\"],\"cells\":{"
        ));
        assert!(text.contains(
            "\"k8s\":{\"robfig-v3.0.1\":{\"agree\":1,\"excused\":{},\"unruled\":0,\"skipped\":1},\"cronsim-2.9\":{\"agree\":1,\"excused\":{\"DIV-A\":1},\"unruled\":0,\"skipped\":0}}"
        ));
        assert!(text.ends_with(",\"unruled_total\":0}"));
        assert_eq!(agreement.rows, ROWS.to_vec());
        assert_eq!(agreement.totals().answers, 4);
    }

    /// A comparator row for a query set outside the six known rows must fail.
    #[test]
    fn unknown_query_set_is_rejected() {
        let stdout = "agreement cell oracle=robfig-v3.0.1 profile=robfig set=monthly rows=1 agree=1 unruled=0 skipped=0\n";
        let error = build_agreement(
            vec!["robfig-v3.0.1".to_string()],
            "2026f",
            stdout,
            &BTreeSet::new(),
        )
        .expect_err("an unknown set must fail");
        assert!(error.contains("unknown query set"), "{error}");
        assert!(error.contains("monthly"), "{error}");
    }

    /// An oracle outside the shipped columns and an unknown DIV id are rejected.
    #[test]
    fn unattributed_oracle_and_unknown_excuse_are_rejected() {
        let columns = vec!["cronsim-2.9".to_string()];
        let foreign = "agreement cell oracle=other-1.0 profile=other set=k8s rows=1 agree=1 unruled=0 skipped=0\n";
        let error = build_agreement(columns.clone(), "2026f", foreign, &BTreeSet::new())
            .expect_err("an unshipped oracle must fail");
        assert!(error.contains("not a shipped column"), "{error}");

        let unknown_id = "\
agreement cell oracle=cronsim-2.9 profile=cronsim set=k8s rows=1 agree=0 unruled=0 skipped=0
agreement excused oracle=cronsim-2.9 profile=cronsim set=k8s id=DIV-NOPE count=1
";
        let error = build_agreement(columns, "2026f", unknown_id, &BTreeSet::new())
            .expect_err("an unknown ruling must fail");
        assert!(error.contains("unknown divergence id"), "{error}");
        assert!(error.contains("DIV-NOPE"), "{error}");
    }

    /// An excused line without its cell is unattributed and must fail.
    #[test]
    fn excuse_without_a_reported_cell_is_rejected() {
        let stdout = "\
agreement cell oracle=robfig-v3.0.1 profile=robfig set=k8s rows=1 agree=1 unruled=0 skipped=0
agreement excused oracle=robfig-v3.0.1 profile=robfig set=vixie id=DIV-A count=1
";
        let error = build_agreement(
            vec!["robfig-v3.0.1".to_string()],
            "2026f",
            stdout,
            &known(&["DIV-A"]),
        )
        .expect_err("an unattributed excuse must fail");
        assert!(error.contains("cell it did not report"), "{error}");
    }

    /// An unruled mismatch is a nonzero command result, not a silent OK.
    #[test]
    fn unruled_mismatch_is_reported_as_a_failure() {
        let stdout = "agreement cell oracle=robfig-v3.0.1 profile=robfig set=k8s rows=1 agree=0 unruled=1 skipped=0\n";
        let agreement = build_agreement(
            vec!["robfig-v3.0.1".to_string()],
            "2026f",
            stdout,
            &BTreeSet::new(),
        )
        .expect("the matrix still builds");
        assert_eq!(agreement.unruled_total, 1);
        let problems = agreement.problems();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("1 unruled"), "{problems:?}");
        assert_eq!(agreement.totals().unruled, 1);
    }

    /// Rows an oracle did not answer stay in the grid as zero cells.
    #[test]
    fn rows_without_answers_are_zero_cells() {
        let stdout = "agreement cell oracle=robfig-v3.0.1 profile=robfig set=k8s rows=1 agree=1 unruled=0 skipped=0\n";
        let agreement: Agreement = build_agreement(
            vec!["robfig-v3.0.1".to_string()],
            "2026f",
            stdout,
            &BTreeSet::new(),
        )
        .expect("the matrix builds");
        let vixie = agreement
            .cells
            .data
            .get("vixie")
            .and_then(|row| row.get("robfig-v3.0.1"))
            .expect("the zero cell exists");
        assert_eq!(*vixie, super::Cell::default());
        assert_eq!(agreement.rows.len(), 6);
        assert_eq!(agreement.totals().answers, 1);
    }

    /// Two croniter profiles aggregate into one oracle column and sum the excuses.
    #[test]
    fn profiles_aggregate_into_one_oracle_column() {
        let stdout = "\
agreement cell oracle=croniter-7.0.0 profile=croniter:cron_bug=1 set=vixie rows=1 agree=0 unruled=0 skipped=0
agreement excused oracle=croniter-7.0.0 profile=croniter:cron_bug=1 set=vixie id=DIV-A count=1
agreement cell oracle=croniter-7.0.0 profile=croniter:cron_bug=0 set=vixie rows=1 agree=0 unruled=0 skipped=0
agreement excused oracle=croniter-7.0.0 profile=croniter:cron_bug=0 set=vixie id=DIV-A count=1
";
        let agreement = build_agreement(
            vec!["croniter-7.0.0".to_string()],
            "2026f",
            stdout,
            &known(&["DIV-A"]),
        )
        .expect("the matrix builds");
        let cell = agreement
            .cells
            .data
            .get("vixie")
            .and_then(|row| row.get("croniter-7.0.0"))
            .expect("the aggregated cell exists");
        assert_eq!(cell.excused.get("DIV-A"), Some(&2));
        assert_eq!(agreement.totals().answers, 2);
    }

    /// Only oracles with a committed answer file become matrix columns.
    #[test]
    fn shipped_columns_require_a_committed_answer_file() {
        let root = temp_root("agreement-columns");
        let oracle_dir = root.join("fixtures/oracle");
        let answers = oracle_dir.join("answers");
        fs::create_dir_all(&answers).unwrap();
        fs::write(answers.join("shipped.jsonl"), "{}\n{\"qid\":\"a\"}\n").unwrap();
        fs::write(
            oracle_dir.join("manifest.json"),
            r#"{"schema":"chronotary/oracle-manifest/v1","oracles":[
                {"oracle":"shipped-1.0","answer_file":"fixtures/oracle/answers/shipped.jsonl","answer_lines":1},
                {"oracle":"missing-2.0","answer_file":"fixtures/oracle/answers/missing.jsonl","answer_lines":1},
                {"oracle":"empty-3.0","answer_file":"fixtures/oracle/answers/shipped.jsonl","answer_lines":0}
            ]}"#,
        )
        .unwrap();
        let columns = load_columns(&root).expect("columns load");
        assert_eq!(columns, vec!["shipped-1.0".to_string()]);
        let _ = fs::remove_dir_all(&root);
    }

    /// The comparator lines parse into cells and excused counts.
    #[test]
    fn comparator_lines_parse_into_cells_and_excuses() {
        let stdout = "\
noise line
agreement cell oracle=quartz-2.5.2 profile=quartz set=quartz rows=3 agree=2 unruled=0 skipped=1
agreement excused oracle=quartz-2.5.2 profile=quartz set=quartz id=DIV-QZ-32 count=1
";
        let (cells, excuses) = parse_comparator_output(stdout).expect("lines parse");
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].rows, 3);
        assert_eq!(excuses.len(), 1);
        assert_eq!(excuses[0].id, "DIV-QZ-32");
        assert!(parse_comparator_output("agreement weird\n").is_err());
        assert!(parse_comparator_output("agreement mystery key=value\n").is_err());
    }

    /// Unknown arguments exit with the usage code instead of being ignored.
    #[test]
    fn options_reject_unknown_arguments() {
        assert!(parse_options(&["--verify".to_string()]).is_ok());
        assert!(parse_options(&["--format=json".to_string()]).is_ok());
        assert!(parse_options(&["--format".to_string()]).is_err());
        assert!(parse_options(&["--nope".to_string()]).is_err());
    }

    fn temp_root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "chronotary-agreement-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }
}
