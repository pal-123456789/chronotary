# Error and warning codes

Generated from the `codes!` table in `crates/chronotary-core/src/error.rs`
(MOD-00 §7.2 and §7.3). The table is the source of truth; T-01-064 checks every
code is present here and carries a name, an exit class and a template.

## Error codes (74)

| Code | Name | Exit | Template |
|---|---|---|---|
| E001 | EMPTY_INPUT | Parse | expected {n} fields: {fields} |
| E002 | INPUT_TOO_LONG | InputLimit | input is {len} bytes; limit is {limit} bytes |
| E003 | CONTROL_CHAR | Parse | control character {char} at byte {byte} |
| E004 | NON_ASCII | Parse | only ASCII digits, letters and spaces are allowed; found {char} {name} |
| E005 | WRONG_FIELD_COUNT | Parse | expected {n} fields, found {found} |
| E006 | TRAILING_GARBAGE | Parse | unexpected trailing text: {text} |
| E007 | EMPTY_ELEMENT | Parse | empty list element |
| E008 | NUMBER_OVERFLOW | Parse | number too large for field {field} |
| E009 | TOO_MANY_ITEMS | InputLimit | limit is {limit} items per field |
| E010 | OUT_OF_RANGE | Parse | {field} {value} is out of range {lo}-{hi} |
| E011 | RANGE_REVERSED | Parse | range is reversed |
| E012 | STEP_ZERO | Parse | step must be at least 1 |
| E013 | STEP_ON_SINGLE | Parse | step on a single value; use a range |
| E014 | MALFORMED_RANGE | Parse | malformed range |
| E015 | BAD_NAME | Parse | unknown name {name} in {field} |
| E016 | NAME_AS_STEP | Parse | a name cannot be used as a step |
| E020 | FOREIGN_TOKEN | Parse | this looks like Quartz syntax; try --dialect quartz |
| E021 | NOT_IN_DIALECT | Parse | not allowed in this dialect |
| E022 | UNKNOWN_MACRO | Parse | unknown macro {name} |
| E023 | MACRO_NOT_IN_DIALECT | Parse | macro is not allowed in this dialect |
| E024 | DOLLAR_NOT_IN_RUNTIME | Parse | $ is only available in vixie4 |
| E025 | DAY_FIELDS_BOTH_SET | Parse | day-of-month and day-of-week cannot both be restricted |
| E026 | DAY_FIELDS_BOTH_QMARK | Parse | both day fields cannot be ? |
| E027 | WEEKDAY_ZERO | Parse | Quartz/AWS weekdays run 1-7 with SUN=1; 0 is Vixie/Spring numbering |
| E028 | SPECIAL_NOT_SOLE | Parse | # and L must be the only day-of-week item |
| E029 | NTH_OUT_OF_RANGE | Parse | nth weekday must be 1-5 |
| E030 | LAST_OFFSET_OUT_OF_RANGE | Parse | last offset must be 0-30 |
| E031 | W_BASE_OUT_OF_RANGE | Parse | nearest weekday base is out of range |
| E032 | YEAR_OUT_OF_RANGE | Parse | years 1970-2199 |
| E033 | TZ_PREFIX_MALFORMED | Parse | TZ=/CRON_TZ= prefix needs a space |
| E034 | DIALECT_NOT_ENABLED | Parse | this dialect is not shipped in this build |
| E035 | AWS_WRAPPER | Parse | EventBridge wrapper is missing |
| E036 | AWS_RATE | Parse | invalid EventBridge rate |
| E037 | AWS_AT_UNDER_RULE | Parse | at() is not allowed in an EventBridge rule |
| E038 | AWS_UNDOCUMENTED | Parse | EventBridge syntax is undocumented |
| E039 | SYSTEMD_UNSUPPORTED | Parse | systemd syntax is not supported |
| E040 | JENKINS_H | Parse | Jenkins H hashing is not supported |
| E041 | WRONG_DIALECT_GUESS | Parse | dialect guess is ambiguous |
| E042 | STEP_EXCEEDS_SPAN | Parse | step exceeds the field span |
| E043 | QUESTION_POSITION | Parse | ? must be the whole day field |
| E044 | SPECIAL_POSITION | Parse | special position is not allowed |
| E045 | QUARTZ_NAME_FORM | Parse | Quartz ignores a step after a name |
| E050 | AWS_RULE_UTC_ONLY | Usage | EventBridge rules run in UTC |
| E051 | SD_SYNTAX | Parse | systemd syntax outside the subset |
| E052 | SD_STAR_REPEAT | Parse | systemd writes */n as 0/n |
| E053 | SD_REPEAT_BOUND | Parse | repeat bound is invalid |
| E054 | SD_WEEKDAY_RANGE | Parse | weekday ranges go forward |
| E055 | SD_EOM | Parse | end-of-month offset is invalid |
| E056 | SD_SPECIFIER | Parse | unit specifiers are not analysable |
| E100 | BAD_ZONE | BadZone | unknown zone {zone} |
| E101 | ZONE_FORM_UNSUPPORTED | BadZone | zone form is not supported |
| E110 | BAD_INSTANT | BadInstant | invalid instant |
| E111 | INSTANT_OUT_OF_RANGE | BadInstant | instant is outside the supported range |
| E112 | AMBIGUOUS_LOCAL_INSTANT | BadInstant | ambiguous local instant |
| E113 | WINDOW_REVERSED | BadInstant | window is reversed |
| E120 | SEARCH_BUDGET | InputLimit | search budget spent |
| E200 | NONDETERMINISTIC_FIELD | Refused | nondeterministic field |
| E201 | NOT_TIME_BASED | Refused | schedule is not time-based |
| E202 | ANCHOR_REQUIRED | Refused | an anchor is required |
| E203 | DIALECT_PAIR_UNSUPPORTED | Refused | dialect pair is not supported |
| E204 | RUNTIME_NOT_ALLOWED | Parse | runtime is not allowed for this dialect |
| E205 | QUESTION_RUNTIME_DEPENDENT | Refused | question is runtime-dependent |
| E206 | ALGEBRA_ZONED_UNSUPPORTED | Refused | diff does not support zoned sides |
| E207 | CERT_UNSUPPORTED_ZONED | Refused | certificates do not support zoned questions |
| E300 | NO_INPUT | NoInput | input path not found |
| E301 | CONFIG_INVALID | Usage | invalid config |
| E302 | BAD_REQUEST_JSON | Usage | bad request JSON |
| E303 | OUTPUT_FAILED | OutputFailed | could not write output |
| E305 | SCAN_PATH_OUTSIDE | Usage | scan path is outside the current folder |

| E304 | FIX_SOURCE_CHANGED | OutputFailed | `{file}` changed while chronotary was fixing it; nothing was written to it |
| E900 | INTERNAL_MODEL_MISMATCH | InternalMismatch | internal model mismatch |
| E901 | INTERNAL_INVARIANT | InternalMismatch | internal invariant: {why} |
| E902 | PARSE_MODEL_MISMATCH | InternalMismatch | parse model mismatch |
| E903 | AUDIT_MISMATCH | InternalMismatch | audit mismatch |

## Warning codes (12)

| Code | Name | Exit | Template |
|---|---|---|---|
| W001 | PRE_1970_RETIRED | Ok | retired; instants before 1970 are E111 |
| W002 | GHA_LOWERCASE_NAMES_UNVERIFIED | Ok | lowercase month/day names in gha are unverified |
| W003 | QUARTZ_MAX_YEAR | Ok | Quartz stops at load year + 100 |
| W004 | ZONE_IS_LINK | Ok | backward-compat link name used |
| W005 | ROBFIG_HORIZON | Ok | next run is more than 5 years away |
| W006 | AWS_SYNTAX_UNDOCUMENTED | Ok | AWS */n syntax is undocumented |
| W007 | NO_ZONE_ASSUMED_UTC | Ok | no zone supplied; UTC is assumed |
| W008 | AUDIT_NOT_APPLICABLE | Ok | audit not applicable |
| W009 | NO_TRANSITION_IN_RANGE | Ok | no transition in range |
| W010 | ORACLE_TEXT_UNPARSED | Ok | the text oracle did not parse this input |
| W011 | ENGINE_CHANGEOVER_BUG | Ok | the engine is known to miss or move runs on this changeover |
| W012 | CRONIE_REPEATED_START | Ok | cronie starts the same job several times |

## STRETCH codes (A-16)

E024 (`$` outside vixie4), E035-E038 and E050 (Tier B = ST-3), and E039 and
E051-E056 (Tier C = ST-7) are documented; E035-E038/E050 ship with EventBridge and
E039/E051-E056 with the systemd subset. ST-4 ships the Debian and vixie4 runtimes:
`$` is accepted under vixie4 (EC-VIX-028) and refused as E024 under cronie and
Debian (EC-VIX-029); an invalid dialect/runtime pair is still E204.

## Reserved warning ranges

W013-W019 are reserved for later modules by MOD-00 §13; only W001-W012 are
shipped and listed above.

