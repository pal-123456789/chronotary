//! Schedule extraction from workflows, manifests and crontabs.

pub(crate) mod aws;
pub(crate) mod crontab;
pub(crate) mod gha;
pub(crate) mod k8s;
pub(crate) mod systemd;

use chronotary_core::{Dialect, Runtime, ZoneSource, ZoneSpec};
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_saphyr::{Location, Spanned};
use std::fmt;

use crate::ScanNote;
use crate::finding::FindingDraft;
use crate::meta::{SourceKind, SourceMeta};

/// How a schedule value is spelled in its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuoteStyle {
    /// A YAML plain scalar.
    Plain,
    /// A YAML single-quoted scalar.
    Single,
    /// A YAML double-quoted scalar.
    Double,
    /// A crontab expression split into fields.
    CrontabFields,
}

/// The byte range and style of one schedule value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawSpan {
    /// Byte offset of the content, quotes excluded.
    pub start: usize,
    /// Byte offset one past the content, quotes excluded.
    pub end: usize,
    /// How the content is spelled.
    pub style: QuoteStyle,
    /// For `CrontabFields`, one byte range per expression field.
    pub fields: Vec<(usize, usize)>,
}

/// One extracted schedule candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extracted {
    /// The schedule expression.
    pub expr: String,
    /// Dialect.
    pub dialect: Dialect,
    /// Runtime.
    pub runtime: Runtime,
    /// Explicit zone, when the source gives one.
    pub zone: Option<ZoneSpec>,
    /// Where the zone came from.
    pub zone_source: ZoneSource,
    /// One-based line of the expression.
    pub line: u32,
    /// One-based UTF-16 column of the expression.
    pub col_utf16: u32,
    /// Source metadata.
    pub meta: SourceMeta,
    /// Informational notes attached to this schedule.
    pub notes: Vec<ScanNote>,
    /// Job or workflow name.
    pub name: Option<String>,
    /// The command text of a crontab entry, kept for command checks.
    pub command: Option<String>,
    /// The byte range of the value in the file content, when addressable.
    /// Block scalars (`|`, `>`) are always `None`.
    pub raw: Option<RawSpan>,
}

/// What one extractor found in a file.
#[derive(Clone, Debug, Default)]
pub(crate) struct Extraction {
    /// Extracted schedules.
    pub schedules: Vec<Extracted>,
    /// File-level scanner findings.
    pub findings: Vec<FindingDraft>,
    /// File-level scanner notes.
    pub notes: Vec<ScanNote>,
}

/// A YAML scalar or collection with source locations.
#[derive(Clone, Debug)]
pub(crate) enum YamlNode {
    /// Null or empty.
    Null,
    /// A quoted or plain string.
    Text(String),
    /// A boolean scalar.
    Bool(bool),
    /// A numeric scalar, kept as its spelling from the deserializer.
    Number(String),
    /// A sequence.
    Seq(Vec<Spanned<YamlNode>>),
    /// A mapping, preserving key order.
    Map(Vec<(Spanned<YamlNode>, Spanned<YamlNode>)>),
}

impl<'de> Deserialize<'de> for YamlNode {
    #[expect(
        clippy::too_many_lines,
        reason = "INVARIANT: one visitor maps every YAML scalar kind; t_15_033 fuzzes the extractor"
    )]
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct NodeVisitor;

        impl<'de> Visitor<'de> for NodeVisitor {
            type Value = YamlNode;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a YAML value")
            }

            fn visit_bool<E>(self, value: bool) -> Result<Self::Value, E> {
                Ok(YamlNode::Bool(value))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Self::Value, E> {
                Ok(YamlNode::Number(value.to_string()))
            }

            fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E> {
                Ok(YamlNode::Number(value.to_string()))
            }

            fn visit_f64<E>(self, value: f64) -> Result<Self::Value, E> {
                Ok(YamlNode::Number(value.to_string()))
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                Ok(YamlNode::Text(value.to_string()))
            }

            fn visit_string<E>(self, value: String) -> Result<Self::Value, E> {
                Ok(YamlNode::Text(value))
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(YamlNode::Null)
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(YamlNode::Null)
            }

            fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
            where
                D: Deserializer<'de>,
            {
                YamlNode::deserialize(deserializer)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<Spanned<YamlNode>>()? {
                    items.push(item);
                }
                Ok(YamlNode::Seq(items))
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut entries = Vec::new();
                while let Some(key) = map.next_key::<Spanned<YamlNode>>()? {
                    let value = map.next_value::<Spanned<YamlNode>>()?;
                    entries.push((key, value));
                }
                Ok(YamlNode::Map(entries))
            }
        }

        deserializer.deserialize_any(NodeVisitor)
    }
}

impl YamlNode {
    /// The mapping entries, if this node is a mapping.
    pub(crate) fn as_map(&self) -> Option<&[(Spanned<YamlNode>, Spanned<YamlNode>)]> {
        match self {
            Self::Map(entries) => Some(entries),
            _ => None,
        }
    }

    /// The sequence items, if this node is a sequence.
    pub(crate) fn as_seq(&self) -> Option<&[Spanned<YamlNode>]> {
        match self {
            Self::Seq(items) => Some(items),
            _ => None,
        }
    }

    /// The string value, if this node is a string.
    pub(crate) fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// A mapping key rendered as text; booleans become `true`/`false`.
    pub(crate) fn key_text(&self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.clone()),
            Self::Bool(value) => Some(value.to_string()),
            Self::Number(value) => Some(value.clone()),
            Self::Null | Self::Seq(_) | Self::Map(_) => None,
        }
    }
}

/// A YAML parser failing in one of the three scanner categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlFailureKind {
    /// Parse error (`SC004`).
    Parse,
    /// Budget or alias limit (`SC005`).
    Budget,
    /// Duplicate mapping key (`SC011`).
    Duplicate,
}

/// A classified YAML failure with its source position.
#[derive(Clone, Debug)]
pub(crate) struct YamlFailure {
    /// Category.
    pub kind: YamlFailureKind,
    /// One-based line.
    pub line: u32,
    /// One-based UTF-16 column.
    pub col: u32,
    /// Duplicate key, when known.
    pub key: Option<String>,
    /// Original error text.
    pub message: String,
}

/// Build the serde-saphyr options from the scanner budgets.
pub(crate) fn yaml_options(budget: &crate::YamlBudget) -> serde_saphyr::Options {
    serde_saphyr::options! {
        strict_booleans: true,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::Error,
        budget: serde_saphyr::budget! {
            max_aliases: budget.max_aliases,
            max_depth: budget.max_depth,
            max_nodes: budget.max_nodes,
            max_documents: budget.max_documents,
            max_events: budget.max_events,
        },
        alias_limits: serde_saphyr::alias_limits! {
            max_total_replayed_events: budget.max_total_replayed_events,
            max_replay_stack_depth: budget.max_replay_stack_depth,
        },
    }
}

fn alias_budget_failure() -> YamlFailure {
    YamlFailure {
        kind: YamlFailureKind::Budget,
        line: 1,
        col: 1,
        key: None,
        message: "YAML exceeds alias/depth/node limits".to_string(),
    }
}

fn is_comment_start(bytes: &[u8], index: usize) -> bool {
    index
        .checked_sub(1)
        .is_none_or(|previous| matches!(bytes[previous], b' ' | b'\t' | b'\n' | b'\r'))
}

/// Cheap alias-count precheck before invoking the full YAML parser.
///
/// The parser enforces the same `max_aliases` budget; this guard exists so a
/// small flow-style alias bomb (EC-SCAN-005) is rejected in microseconds
/// instead of after the parser has replayed its alias stack. It deliberately
/// counts only tokens in alias positions (after `:`, `[`, `,`, `{`, `?` or at
/// line start) outside quotes and comments, so ordinary `*` characters in
/// quoted cron strings or shell text are not aliases.
fn alias_overflow(text: &str, budget: &crate::YamlBudget) -> Result<(), YamlFailure> {
    let bytes = text.as_bytes();
    let mut count = 0usize;
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut previous_non_space: Option<u8> = None;
    while i < bytes.len() {
        let byte = bytes[i];
        if let Some(active) = quote {
            if active == b'"' && byte == b'\\' {
                i += 2;
                continue;
            }
            if byte == active {
                if active == b'\'' && bytes.get(i + 1) == Some(&b'\'') {
                    i += 2;
                    continue;
                }
                quote = None;
            }
            i += 1;
            continue;
        }
        if byte == b'\'' || byte == b'"' {
            quote = Some(byte);
            previous_non_space = Some(byte);
            i += 1;
            continue;
        }
        if byte == b'#' && is_comment_start(bytes, i) {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if byte == b'*' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            let name_start = next.is_ascii_alphanumeric() || next == b'_' || next == b'-';
            let context_ok = previous_non_space
                .is_none_or(|previous| matches!(previous, b':' | b'[' | b',' | b'{' | b'?'));
            if name_start && context_ok {
                count += 1;
                if count > budget.max_aliases {
                    return Err(alias_budget_failure());
                }
            }
        }
        if !matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
            previous_non_space = Some(byte);
        }
        i += 1;
    }
    Ok(())
}

/// Parse one YAML document.
pub(crate) fn parse_one(
    text: &str,
    budget: &crate::YamlBudget,
) -> Result<Spanned<YamlNode>, YamlFailure> {
    alias_overflow(text, budget)?;
    serde_saphyr::from_str_with_options::<Spanned<YamlNode>>(text, yaml_options(budget))
        .map_err(|error| classify_error(&error, text, 0))
}

/// Parse all YAML documents in one file.
pub(crate) fn parse_many(
    text: &str,
    budget: &crate::YamlBudget,
) -> Result<Vec<Spanned<YamlNode>>, YamlFailure> {
    alias_overflow(text, budget)?;
    serde_saphyr::from_str_multiple_with_options::<Spanned<YamlNode>, Vec<Spanned<YamlNode>>>(
        text,
        yaml_options(budget),
    )
    .map_err(|error| classify_error(&error, text, 0))
}

/// One `---`-delimited document slice with its starting line offset.
pub(crate) struct DocumentSlice<'a> {
    /// Document text.
    pub text: &'a str,
    /// Lines before the document text.
    pub line_offset: u32,
    /// Byte offset of the document text in the file.
    pub start_byte: usize,
}

/// Split a YAML file into `---`-delimited document slices.
pub(crate) fn split_documents(text: &str) -> Vec<DocumentSlice<'_>> {
    let mut documents = Vec::new();
    let mut start_byte = 0usize;
    let mut start_line = 1u32;
    let mut line_number = 1u32;
    let mut line_start = 0usize;
    let mut has_content = false;
    for line in text.split_inclusive('\n') {
        let raw = line.strip_suffix('\n').unwrap_or(line);
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if raw.trim_end() == "---" {
            if has_content {
                let slice = text.get(start_byte..line_start).unwrap_or("");
                documents.push(DocumentSlice {
                    text: slice,
                    line_offset: start_line.saturating_sub(1),
                    start_byte,
                });
            }
            start_byte = line_start.saturating_add(line.len());
            start_line = line_number.saturating_add(1);
            has_content = false;
        } else {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                has_content = true;
            }
        }
        line_start = line_start.saturating_add(line.len());
        line_number = line_number.saturating_add(1);
    }
    if has_content {
        let slice = text.get(start_byte..).unwrap_or("");
        documents.push(DocumentSlice {
            text: slice,
            line_offset: start_line.saturating_sub(1),
            start_byte,
        });
    }
    documents
}

fn inner_error(error: &serde_saphyr::Error) -> &serde_saphyr::Error {
    match error {
        serde_saphyr::Error::WithSnippet { error, .. }
        | serde_saphyr::Error::AliasError { error, .. } => inner_error(error),
        other => other,
    }
}

fn failure_kind(error: &serde_saphyr::Error) -> YamlFailureKind {
    match inner_error(error) {
        serde_saphyr::Error::Budget { .. }
        | serde_saphyr::Error::AliasReplayCounterOverflow { .. }
        | serde_saphyr::Error::AliasReplayLimitExceeded { .. }
        | serde_saphyr::Error::AliasExpansionLimitExceeded { .. }
        | serde_saphyr::Error::AliasReplayStackDepthExceeded { .. } => YamlFailureKind::Budget,
        serde_saphyr::Error::DuplicateMappingKey { .. } => YamlFailureKind::Duplicate,
        _ => {
            let message = error.to_string().to_ascii_lowercase();
            if message.contains("recursion limit") || message.contains("depth limit") {
                YamlFailureKind::Budget
            } else {
                YamlFailureKind::Parse
            }
        }
    }
}

fn duplicate_key(error: &serde_saphyr::Error) -> Option<String> {
    match inner_error(error) {
        serde_saphyr::Error::DuplicateMappingKey { key, .. } => key.clone(),
        _ => None,
    }
}

/// Turn a serde-saphyr error into a classified failure with a file position.
pub(crate) fn classify_error(
    error: &serde_saphyr::Error,
    source: &str,
    line_offset: u32,
) -> YamlFailure {
    let kind = failure_kind(error);
    let location = error.location();
    let (line, col) = match location {
        Some(location) => {
            let (line, col) = position_at(source, location, line_offset);
            (line, col)
        }
        None => (line_offset.saturating_add(1), 1),
    };
    YamlFailure {
        kind,
        line,
        col,
        key: duplicate_key(error),
        message: error.to_string(),
    }
}

/// Convert a parser location to one-based line and UTF-16 column.
pub(crate) fn position_at(source: &str, location: Location, line_offset: u32) -> (u32, u32) {
    let line_number = location.line();
    let relative = usize::try_from(line_number.saturating_sub(1)).unwrap_or(0);
    let line_text = source
        .split('\n')
        .nth(relative)
        .map_or("", |line| line.strip_suffix('\r').unwrap_or(line));
    let char_index = usize::try_from(location.column().saturating_sub(1)).unwrap_or(0);
    let byte_index = line_text
        .char_indices()
        .nth(char_index)
        .map_or(line_text.len(), |(index, _)| index);
    let utf16 = line_text
        .get(..byte_index)
        .map_or(0, |prefix| prefix.encode_utf16().count());
    let line = line_number.saturating_add(u64::from(line_offset));
    let line = u32::try_from(line).unwrap_or(u32::MAX).max(1);
    let col = u32::try_from(utf16.saturating_add(1)).unwrap_or(u32::MAX);
    (line, col)
}

/// The character at a parser location, used to detect quoting and block scalars.
fn char_at(source: &str, location: Location) -> Option<char> {
    let relative = usize::try_from(location.line().saturating_sub(1)).unwrap_or(0);
    let line_text = source.split('\n').nth(relative)?;
    let line_text = line_text.strip_suffix('\r').unwrap_or(line_text);
    let char_index = usize::try_from(location.column().saturating_sub(1)).unwrap_or(0);
    line_text.chars().nth(char_index)
}

/// The start position and style of a scalar node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScalarLoc {
    /// One-based file line.
    pub line: u32,
    /// One-based UTF-16 file column of the scalar content.
    pub col: u32,
    /// Whether the scalar was a block scalar (`|` or `>`).
    pub block: bool,
}

/// Locate the start of a scalar's content.
pub(crate) fn scalar_loc(source: &str, node: &Spanned<YamlNode>, line_offset: u32) -> ScalarLoc {
    let location = if node.defined.line() == 0 {
        node.referenced
    } else {
        node.defined
    };
    let (line, mut col) = position_at(source, location, line_offset);
    let mut block = false;
    if let Some(ch) = char_at(source, location) {
        if ch == '\'' || ch == '"' {
            col = col.saturating_add(1);
        } else if ch == '|' || ch == '>' {
            block = true;
        }
    }
    if !block && block_indicator_before(source, location) {
        block = true;
    }
    ScalarLoc { line, col, block }
}

fn block_indicator_before(source: &str, location: Location) -> bool {
    let Some(previous) = location.line().checked_sub(2) else {
        return false;
    };
    let Some(line) = source
        .split('\n')
        .nth(usize::try_from(previous).unwrap_or(usize::MAX))
    else {
        return false;
    };
    let Some((_, rest)) = line.rsplit_once(':') else {
        return false;
    };
    let rest = rest.split('#').next().unwrap_or(rest).trim();
    rest.starts_with('|') || rest.starts_with('>')
}

/// The byte offset of a parser location inside `source`.
fn location_offset(source: &str, location: Location) -> Option<usize> {
    let target = usize::try_from(location.line().checked_sub(1)?).ok()?;
    let mut start = 0usize;
    for (index, segment) in source.split_inclusive('\n').enumerate() {
        if index == target {
            let line_text = segment.strip_suffix('\n').unwrap_or(segment);
            let line_text = line_text.strip_suffix('\r').unwrap_or(line_text);
            let char_index = usize::try_from(location.column().checked_sub(1)?).ok()?;
            let byte = line_text
                .char_indices()
                .nth(char_index)
                .map_or(line_text.len(), |(index, _)| index);
            return start.checked_add(byte);
        }
        start = start.checked_add(segment.len())?;
    }
    None
}

/// The raw value span of a YAML scalar node in the file text.
///
/// Block scalars and aliases return `None`: the first is not byte-addressable
/// (its position is only approximate), the second edits a shared anchor.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one scanner handles plain, single-quoted and double-quoted YAML scalars in one auditable place"
)]
pub(crate) fn scalar_raw(
    source: &str,
    base: usize,
    node: &Spanned<YamlNode>,
    loc: ScalarLoc,
) -> Option<RawSpan> {
    if loc.block || node.defined.line() == 0 {
        return None;
    }
    let offset = location_offset(source, node.defined)?;
    let rest = source.get(offset..)?;
    let first = rest.chars().next()?;
    let (style, content_start, content_end) = match first {
        '\'' => {
            let mut index = offset.checked_add(1)?;
            let bytes = source.as_bytes();
            loop {
                let byte = *bytes.get(index)?;
                if byte == b'\'' {
                    if bytes.get(index.checked_add(1)?) == Some(&b'\'') {
                        index = index.checked_add(2)?;
                        continue;
                    }
                    break;
                }
                index = index.checked_add(1)?;
            }
            (QuoteStyle::Single, offset.checked_add(1)?, index)
        }
        '"' => {
            let mut index = offset.checked_add(1)?;
            let bytes = source.as_bytes();
            loop {
                let byte = *bytes.get(index)?;
                if byte == b'\\' {
                    index = index.checked_add(2)?;
                    continue;
                }
                if byte == b'"' {
                    break;
                }
                index = index.checked_add(1)?;
            }
            (QuoteStyle::Double, offset.checked_add(1)?, index)
        }
        _ => {
            let bytes = rest.as_bytes();
            let mut end = 0usize;
            while end < bytes.len() {
                let byte = bytes[end];
                if byte == b'\n' {
                    break;
                }
                if byte == b'#'
                    && end > 0
                    && matches!(bytes.get(end.saturating_sub(1)), Some(b' ' | b'\t'))
                {
                    break;
                }
                end = end.saturating_add(1);
            }
            while end > 0 && matches!(bytes.get(end.saturating_sub(1)), Some(b' ' | b'\t' | b'\r'))
            {
                end = end.saturating_sub(1);
            }
            (QuoteStyle::Plain, offset, offset.checked_add(end)?)
        }
    };
    Some(RawSpan {
        start: base.checked_add(content_start)?,
        end: base.checked_add(content_end)?,
        style,
        fields: Vec::new(),
    })
}

/// Find the first `{{` and return its one-based line and UTF-16 column.
pub(crate) fn first_template_position(text: &str) -> Option<(u32, u32)> {
    let index = text.find("{{")?;
    let before = text.get(..index).unwrap_or("");
    let line = u32::try_from(before.matches('\n').count().saturating_add(1)).unwrap_or(1);
    let line_start = before
        .rfind('\n')
        .map_or(0, |position| position.saturating_add(1));
    let column_text = before.get(line_start..).unwrap_or("");
    let col =
        u32::try_from(column_text.encode_utf16().count().saturating_add(1)).unwrap_or(u32::MAX);
    Some((line, col))
}

/// The UTF-16 width of a string.
pub(crate) fn utf16_width(text: &str) -> u32 {
    u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX)
}

/// Map a serde-saphyr location to a line and UTF-16 column, adding a doc offset.
pub(crate) fn position_from_location(
    source: &str,
    location: Location,
    line_offset: u32,
) -> (u32, u32) {
    position_at(source, location, line_offset)
}

/// Detect the line-ending style of a file.
pub(crate) fn detect_line_ending(text: &str) -> crate::meta::LineEnding {
    let has_crlf = text.contains("\r\n");
    let has_lf = text.match_indices('\n').any(|(index, _)| {
        !text
            .get(..index)
            .is_some_and(|prefix| prefix.ends_with('\r'))
    });
    match (has_crlf, has_lf) {
        (true, true) => crate::meta::LineEnding::Mixed,
        (true, false) => crate::meta::LineEnding::Crlf,
        (false, true) => crate::meta::LineEnding::Lf,
        (false, false) => crate::meta::LineEnding::None,
    }
}

/// Extract the base file name from a root-relative path.
pub(crate) fn file_name(rel: &str) -> Option<String> {
    rel.rsplit('/').next().map(str::to_string)
}

/// Build the default metadata for a YAML source file.
pub(crate) fn yaml_meta(kind: SourceKind, rel: &str, text: &str) -> SourceMeta {
    let mut meta = SourceMeta {
        kind,
        file_name: file_name(rel),
        ..SourceMeta::default()
    };
    meta.line_ending = detect_line_ending(text);
    meta.final_newline = text.ends_with('\n');
    meta
}
