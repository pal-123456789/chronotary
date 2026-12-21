//! Error and warning codes, diagnostics and exit classes.

use crate::escape::escape_for_display;
use crate::span::Span;
use std::fmt;

/// The lane and command exit classes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum ExitClass {
    /// Success.
    Ok = 0,
    /// A finding was produced.
    Finding = 1,
    /// Input is not valid in the selected dialect or runtime.
    Parse = 2,
    /// The schedule provably never fires.
    NeverFires = 3,
    /// A zone is invalid or unsupported.
    BadZone = 4,
    /// An instant or window is invalid.
    BadInstant = 5,
    /// An input budget was exceeded.
    InputLimit = 6,
    /// An internal invariant or model mismatch was detected.
    InternalMismatch = 7,
    /// The question cannot be answered exactly.
    Refused = 8,
    /// The answer depends on uncited runtime behaviour.
    Undecided = 9,
    /// Bad command-line usage.
    Usage = 64,
    /// An input path is missing or unreadable.
    NoInput = 66,
    /// An output could not be written.
    OutputFailed = 74,
}

/// A stable diagnostic code.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Code {
    /// An error code.
    E(ErrorCode),
    /// A warning code.
    W(WarningCode),
}

impl Code {
    /// The numeric code string, such as `E010`.
    pub fn as_str(self) -> &'static str {
        self.info().code
    }

    /// The stable upper-case name, such as `OUT_OF_RANGE`.
    pub fn name(self) -> &'static str {
        self.info().name
    }

    /// The process exit class.
    pub fn exit_class(self) -> ExitClass {
        self.info().exit
    }

    /// The message template.
    pub fn template(self) -> &'static str {
        self.info().template
    }

    /// The shared code info.
    pub fn info(self) -> &'static CodeInfo {
        match self {
            Self::E(code) => code.info(),
            Self::W(code) => code.info(),
        }
    }
}

/// The metadata behind one code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CodeInfo {
    /// Numeric code, such as `E010`.
    pub code: &'static str,
    /// Stable upper-case name.
    pub name: &'static str,
    /// Process exit class.
    pub exit: ExitClass,
    /// Message template.
    pub template: &'static str,
}

/// The severity of a diagnostic.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Severity {
    /// An error.
    Error,
    /// A warning.
    Warning,
    /// A note.
    Note,
}

/// Which operand of a two-schedule question a diagnostic is about.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Side {
    /// The left-hand expression.
    Left,
    /// The right-hand expression.
    Right,
}

/// The single table of every error code in MOD-00 §7.2.
macro_rules! codes {
    ($enum:ident { $( $code:ident $variant:ident $name:literal $exit:ident $tpl:literal; )+ }) => {
        /// A generated code enum.
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
        pub enum $enum {
            $(
                /// One generated code variant.
                $variant,
            )+
        }

        impl $enum {
            /// Every code in numeric order.
            pub const ALL: &[Self] = &[ $( Self::$variant, )+ ];

            /// The metadata for this code.
            pub const fn info(self) -> &'static CodeInfo {
                match self {
                    $(
                        Self::$variant => &CodeInfo {
                            code: stringify!($code),
                            name: $name,
                            exit: ExitClass::$exit,
                            template: $tpl,
                        },
                    )+
                }
            }
        }
    };
}

codes!(ErrorCode {
    E001 EmptyInput "EMPTY_INPUT" Parse "expected {n} fields: {fields}";
    E002 InputTooLong "INPUT_TOO_LONG" InputLimit "input is {len} bytes; limit is {limit} bytes";
    E003 ControlChar "CONTROL_CHAR" Parse "control character {char} at byte {byte}";
    E004 NonAscii "NON_ASCII" Parse "only ASCII digits, letters and spaces are allowed; found {char} {name}";
    E005 WrongFieldCount "WRONG_FIELD_COUNT" Parse "expected {n} fields, found {found}";
    E006 TrailingGarbage "TRAILING_GARBAGE" Parse "unexpected trailing text: {text}";
    E007 EmptyElement "EMPTY_ELEMENT" Parse "empty list element";
    E008 NumberOverflow "NUMBER_OVERFLOW" Parse "number too large for field {field}";
    E009 TooManyItems "TOO_MANY_ITEMS" InputLimit "limit is {limit} items per field";
    E010 OutOfRange "OUT_OF_RANGE" Parse "{field} {value} is out of range {lo}-{hi}";
    E011 RangeReversed "RANGE_REVERSED" Parse "range is reversed";
    E012 StepZero "STEP_ZERO" Parse "step must be at least 1";
    E013 StepOnSingle "STEP_ON_SINGLE" Parse "step on a single value; use a range";
    E014 MalformedRange "MALFORMED_RANGE" Parse "malformed range";
    E015 BadName "BAD_NAME" Parse "unknown name {name} in {field}";
    E016 NameAsStep "NAME_AS_STEP" Parse "a name cannot be used as a step";
    E020 ForeignToken "FOREIGN_TOKEN" Parse "this looks like Quartz syntax; try --dialect quartz";
    E021 NotInDialect "NOT_IN_DIALECT" Parse "not allowed in this dialect";
    E022 UnknownMacro "UNKNOWN_MACRO" Parse "unknown macro {name}";
    E023 MacroNotInDialect "MACRO_NOT_IN_DIALECT" Parse "macro is not allowed in this dialect";
    E024 DollarNotInRuntime "DOLLAR_NOT_IN_RUNTIME" Parse "$ is only available in vixie4";
    E025 DayFieldsBothSet "DAY_FIELDS_BOTH_SET" Parse "day-of-month and day-of-week cannot both be restricted";
    E026 DayFieldsBothQmark "DAY_FIELDS_BOTH_QMARK" Parse "both day fields cannot be ?";
    E027 WeekdayZero "WEEKDAY_ZERO" Parse "Quartz/AWS weekdays run 1-7 with SUN=1; 0 is Vixie/Spring numbering";
    E028 SpecialNotSole "SPECIAL_NOT_SOLE" Parse "# and L must be the only day-of-week item";
    E029 NthOutOfRange "NTH_OUT_OF_RANGE" Parse "nth weekday must be 1-5";
    E030 LastOffsetOutOfRange "LAST_OFFSET_OUT_OF_RANGE" Parse "last offset must be 0-30";
    E031 WBaseOutOfRange "W_BASE_OUT_OF_RANGE" Parse "nearest weekday base is out of range";
    E032 YearOutOfRange "YEAR_OUT_OF_RANGE" Parse "years 1970-2199";
    E033 TzPrefixMalformed "TZ_PREFIX_MALFORMED" Parse "TZ=/CRON_TZ= prefix needs a space";
    E034 DialectNotEnabled "DIALECT_NOT_ENABLED" Parse "this dialect is not shipped in this build";
    E035 AwsWrapper "AWS_WRAPPER" Parse "EventBridge wrapper is missing";
    E036 AwsRate "AWS_RATE" Parse "invalid EventBridge rate";
    E037 AwsAtUnderRule "AWS_AT_UNDER_RULE" Parse "at() is not allowed in an EventBridge rule";
    E038 AwsUndocumented "AWS_UNDOCUMENTED" Parse "EventBridge syntax is undocumented";
    E039 SystemdUnsupported "SYSTEMD_UNSUPPORTED" Parse "systemd syntax is not supported";
    E040 JenkinsH "JENKINS_H" Parse "Jenkins H hashing is not supported";
    E041 WrongDialectGuess "WRONG_DIALECT_GUESS" Parse "dialect guess is ambiguous";
    E042 StepExceedsSpan "STEP_EXCEEDS_SPAN" Parse "step exceeds the field span";
    E043 QuestionPosition "QUESTION_POSITION" Parse "? must be the whole day field";
    E044 SpecialPosition "SPECIAL_POSITION" Parse "special position is not allowed";
    E045 QuartzNameForm "QUARTZ_NAME_FORM" Parse "Quartz ignores a step after a name";
    E050 AwsRuleUtcOnly "AWS_RULE_UTC_ONLY" Usage "EventBridge rules run in UTC";
    E051 SdSyntax "SD_SYNTAX" Parse "systemd syntax outside the subset";
    E052 SdStarRepeat "SD_STAR_REPEAT" Parse "systemd writes */n as 0/n";
    E053 SdRepeatBound "SD_REPEAT_BOUND" Parse "repeat bound is invalid";
    E054 SdWeekdayRange "SD_WEEKDAY_RANGE" Parse "weekday ranges go forward";
    E055 SdEom "SD_EOM" Parse "end-of-month offset is invalid";
    E056 SdSpecifier "SD_SPECIFIER" Parse "unit specifiers are not analysable";
    E100 BadZone "BAD_ZONE" BadZone "unknown zone {zone}";
    E101 ZoneFormUnsupported "ZONE_FORM_UNSUPPORTED" BadZone "zone form is not supported";
    E110 BadInstant "BAD_INSTANT" BadInstant "invalid instant";
    E111 InstantOutOfRange "INSTANT_OUT_OF_RANGE" BadInstant "instant is outside the supported range";
    E112 AmbiguousLocalInstant "AMBIGUOUS_LOCAL_INSTANT" BadInstant "ambiguous local instant";
    E113 WindowReversed "WINDOW_REVERSED" BadInstant "window is reversed";
    E120 SearchBudget "SEARCH_BUDGET" InputLimit "search budget spent";
    E200 NondeterministicField "NONDETERMINISTIC_FIELD" Refused "nondeterministic field";
    E201 NotTimeBased "NOT_TIME_BASED" Refused "schedule is not time-based";
    E202 AnchorRequired "ANCHOR_REQUIRED" Refused "an anchor is required";
    E203 DialectPairUnsupported "DIALECT_PAIR_UNSUPPORTED" Refused "dialect pair is not supported";
    E204 RuntimeNotAllowed "RUNTIME_NOT_ALLOWED" Parse "runtime is not allowed for this dialect";
    E205 QuestionRuntimeDependent "QUESTION_RUNTIME_DEPENDENT" Refused "question is runtime-dependent";
    E206 AlgebraZonedUnsupported "ALGEBRA_ZONED_UNSUPPORTED" Refused "diff does not support zoned sides";
    E207 CertUnsupportedZoned "CERT_UNSUPPORTED_ZONED" Refused "certificates do not support zoned questions";
    E300 NoInput "NO_INPUT" NoInput "input path not found";
    E301 ConfigInvalid "CONFIG_INVALID" Usage "invalid config";
    E302 BadRequestJson "BAD_REQUEST_JSON" Usage "bad request JSON";
    E303 OutputFailed "OUTPUT_FAILED" OutputFailed "could not write output";
    E304 FixSourceChanged "FIX_SOURCE_CHANGED" OutputFailed "`{file}` changed while chronotary was fixing it; nothing was written to it";
    E305 ScanPathOutside "SCAN_PATH_OUTSIDE" Usage "scan path is outside the current folder";
    E900 InternalModelMismatch "INTERNAL_MODEL_MISMATCH" InternalMismatch "internal model mismatch";
    E901 InternalInvariant "INTERNAL_INVARIANT" InternalMismatch "internal invariant: {why}";
    E902 ParseModelMismatch "PARSE_MODEL_MISMATCH" InternalMismatch "parse model mismatch";
    E903 AuditMismatch "AUDIT_MISMATCH" InternalMismatch "audit mismatch";
});

codes!(WarningCode {
    W001 Pre1970Retired "PRE_1970_RETIRED" Ok "retired; instants before 1970 are E111";
    W002 GhaLowercaseNamesUnverified "GHA_LOWERCASE_NAMES_UNVERIFIED" Ok "lowercase month/day names in gha are unverified";
    W003 QuartzMaxYear "QUARTZ_MAX_YEAR" Ok "Quartz stops at load year + 100";
    W004 ZoneIsLink "ZONE_IS_LINK" Ok "backward-compat link name used";
    W005 RobfigHorizon "ROBFIG_HORIZON" Ok "next run is more than 5 years away";
    W006 AwsSyntaxUndocumented "AWS_SYNTAX_UNDOCUMENTED" Ok "AWS */n syntax is undocumented";
    W007 NoZoneAssumedUtc "NO_ZONE_ASSUMED_UTC" Ok "no zone supplied; UTC is assumed";
    W008 AuditNotApplicable "AUDIT_NOT_APPLICABLE" Ok "audit not applicable";
    W009 NoTransitionInRange "NO_TRANSITION_IN_RANGE" Ok "no transition in range";
    W010 OracleTextUnparsed "ORACLE_TEXT_UNPARSED" Ok "the text oracle did not parse this input";
    W011 EngineChangeoverBug "ENGINE_CHANGEOVER_BUG" Ok "the engine is known to miss or move runs on this changeover";
    W012 CronieRepeatedStart "CRONIE_REPEATED_START" Ok "cronie starts the same job several times";
});

impl ErrorCode {
    /// The code as a string.
    pub fn as_str(self) -> &'static str {
        self.info().code
    }

    /// The stable upper-case name.
    pub fn name(self) -> &'static str {
        self.info().name
    }

    /// The process exit class.
    pub fn exit_class(self) -> ExitClass {
        self.info().exit
    }

    /// The message template.
    pub fn template(self) -> &'static str {
        self.info().template
    }
}

impl WarningCode {
    /// The code as a string.
    pub fn as_str(self) -> &'static str {
        self.info().code
    }

    /// The stable upper-case name.
    pub fn name(self) -> &'static str {
        self.info().name
    }

    /// The process exit class.
    pub fn exit_class(self) -> ExitClass {
        self.info().exit
    }

    /// The message template.
    pub fn template(self) -> &'static str {
        self.info().template
    }
}

impl From<ErrorCode> for Code {
    fn from(value: ErrorCode) -> Self {
        Self::E(value)
    }
}

impl From<WarningCode> for Code {
    fn from(value: WarningCode) -> Self {
        Self::W(value)
    }
}

/// A diagnostic: code, location, escaped message, optional hint and echo.
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The stable code.
    pub code: Code,
    /// The severity.
    pub severity: Severity,
    /// The byte span in the original input.
    pub span: Option<Span>,
    /// Already escaped by `escape_for_display`; renderers must not escape it again.
    pub message: String,
    /// Already escaped; renderers must not escape it again.
    pub hint: Option<String>,
    /// Escaped input line the caret points into; `None` when there is no input line.
    pub echo: Option<String>,
    /// Which operand of a two-schedule question the diagnostic is about.
    pub side: Option<Side>,
}

impl Diagnostic {
    /// Start a diagnostic from a code and its message template.
    pub fn new(code: impl Into<Code>) -> Self {
        let code = code.into();
        let info = code.info();
        let severity = match code {
            Code::E(_) => Severity::Error,
            Code::W(_) => Severity::Warning,
        };
        Self {
            code,
            severity,
            span: None,
            message: info.template.to_string(),
            hint: None,
            echo: None,
            side: None,
        }
    }

    /// Attach a byte span.
    pub fn span(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    /// Substitute a `{key}` placeholder, escaping the value.
    pub fn arg(mut self, key: &str, value: impl AsRef<str>) -> Self {
        let value = escape_for_display(value.as_ref());
        self.message = self.message.replace(&format!("{{{key}}}"), value.as_ref());
        self
    }

    /// Attach an escaped hint.
    pub fn hint(mut self, hint: impl AsRef<str>) -> Self {
        self.hint = Some(escape_for_display(hint.as_ref()).into_owned());
        self
    }

    /// Attach an escaped input echo.
    pub fn echo(mut self, echo: impl AsRef<str>) -> Self {
        self.echo = Some(escape_for_display(echo.as_ref()).into_owned());
        self
    }

    /// Attach an operand side.
    pub fn side(mut self, side: Side) -> Self {
        self.side = Some(side);
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {}: {}",
            self.code.as_str(),
            self.code.name(),
            self.message
        )
    }
}

/// A non-empty list of diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostics(pub Vec<Diagnostic>);

impl Diagnostics {
    /// Build a diagnostics list from one diagnostic.
    pub fn one(diagnostic: Diagnostic) -> Self {
        Self(vec![diagnostic])
    }

    /// The process exit class of the first diagnostic.
    pub fn exit_class(&self) -> ExitClass {
        self.0
            .first()
            .map_or(ExitClass::Ok, |diagnostic| diagnostic.code.exit_class())
    }
}

impl fmt::Display for Diagnostics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.first() {
            Some(first) => first.fmt(f),
            None => Ok(()),
        }
    }
}

impl From<Diagnostic> for Diagnostics {
    fn from(value: Diagnostic) -> Self {
        Self(vec![value])
    }
}

impl From<Vec<Diagnostic>> for Diagnostics {
    fn from(value: Vec<Diagnostic>) -> Self {
        Self(value)
    }
}

/// Internal failures that become diagnostics.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CoreError {
    /// A value was outside its invariant range.
    #[error("value {v} outside {lo}..={hi}")]
    Range {
        /// The offending value.
        v: u32,
        /// Lower bound.
        lo: u32,
        /// Upper bound.
        hi: u32,
    },
    /// A bounded search spent its budget.
    #[error("search budget spent")]
    Budget,
    /// A broken invariant was caught.
    #[error("invariant broken: {0}")]
    Invariant(&'static str),
}

impl From<CoreError> for Diagnostic {
    fn from(value: CoreError) -> Self {
        match value {
            CoreError::Range { v, lo, hi } => Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", format!("value {v} outside {lo}..={hi}")),
            CoreError::Budget => Diagnostic::new(ErrorCode::SearchBudget),
            CoreError::Invariant(message) => {
                Diagnostic::new(ErrorCode::InternalInvariant).arg("why", message)
            }
        }
    }
}

// Test ids covered here: T-01-064.
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn error_codes_are_complete_sorted_and_unique() {
        assert_eq!(ErrorCode::ALL.len(), 74);
        assert_eq!(WarningCode::ALL.len(), 12);
        assert!(
            ErrorCode::ALL
                .iter()
                .all(|code| !code.template().is_empty())
        );
        assert!(
            WarningCode::ALL
                .iter()
                .all(|code| !code.template().is_empty())
        );
        let mut previous = "";
        for code in ErrorCode::ALL {
            assert!(previous < code.as_str());
            previous = code.as_str();
        }
        let mut previous = "";
        for code in WarningCode::ALL {
            assert!(previous < code.as_str());
            previous = code.as_str();
        }
        let errors: BTreeSet<&str> = ErrorCode::ALL.iter().map(|code| code.as_str()).collect();
        assert_eq!(errors.len(), 74);
        let warnings: BTreeSet<&str> = WarningCode::ALL.iter().map(|code| code.as_str()).collect();
        assert_eq!(warnings.len(), 12);
        let docs = include_str!("../../../docs/ERROR_CODES.md");
        for code in ErrorCode::ALL {
            assert!(docs.contains(code.as_str()), "missing {}", code.as_str());
        }
        for code in WarningCode::ALL {
            assert!(docs.contains(code.as_str()), "missing {}", code.as_str());
        }
    }

    #[test]
    fn diagnostic_is_ascii_and_stable() {
        let diagnostic = Diagnostic::new(ErrorCode::OutOfRange)
            .arg("field", "minute")
            .arg("value", "60")
            .arg("lo", "0")
            .arg("hi", "59");
        assert_eq!(
            diagnostic.to_string(),
            "E010 OUT_OF_RANGE: minute 60 is out of range 0-59"
        );
    }
}
