use chronotary_oracle::matcher::matches;
use chronotary_oracle::text::{ODialect, parse_text};
use chronotary_oracle::{OCombine, ODom, ODow, OracleSchedule};

#[derive(Clone, Copy)]
enum Check {
    Combine(OCombine),
    Wildcard(bool),
    Seconds(&'static [u8]),
    Minutes(&'static [u8]),
    Hours(&'static [u8]),
    Months(&'static [u8]),
    Dom(&'static [u8]),
    DomRules(&'static [ODom]),
    DomFull,
    Dow(&'static [u8]),
    DowRules(&'static [ODow]),
    DowFull,
    Years(&'static [u16]),
    AnyYears,
}

impl Check {
    fn apply(self, schedule: &OracleSchedule, why: &str) {
        match self {
            Self::Combine(value) => assert_eq!(schedule.combine, value, "{why}"),
            Self::Wildcard(value) => assert_eq!(schedule.wildcard_class, value, "{why}"),
            Self::Seconds(values) => assert_eq!(schedule.seconds.as_slice(), values, "{why}"),
            Self::Minutes(values) => assert_eq!(schedule.minutes.as_slice(), values, "{why}"),
            Self::Hours(values) => assert_eq!(schedule.hours.as_slice(), values, "{why}"),
            Self::Months(values) => assert_eq!(schedule.months.as_slice(), values, "{why}"),
            Self::Dom(days) => {
                let expected: Vec<ODom> = days.iter().map(|day| ODom::Day(*day)).collect();
                assert_eq!(schedule.dom, expected, "{why}");
            }
            Self::DomRules(rules) => assert_eq!(schedule.dom, rules, "{why}"),
            Self::DomFull => {
                let expected: Vec<ODom> = (1..=31).map(ODom::Day).collect();
                assert_eq!(schedule.dom, expected, "{why}");
            }
            Self::Dow(days) => {
                let expected: Vec<ODow> = days.iter().map(|day| ODow::Day(*day)).collect();
                assert_eq!(schedule.dow, expected, "{why}");
            }
            Self::DowRules(rules) => assert_eq!(schedule.dow, rules, "{why}"),
            Self::DowFull => {
                let expected: Vec<ODow> = (1..=7).map(ODow::Day).collect();
                assert_eq!(schedule.dow, expected, "{why}");
            }
            Self::Years(values) => assert_eq!(schedule.years.as_deref(), Some(values), "{why}"),
            Self::AnyYears => assert_eq!(schedule.years, None, "{why}"),
        }
    }
}

struct Row {
    dialect: ODialect,
    expr: &'static str,
    checks: &'static [Check],
    why: &'static str,
}

const ODD_DAYS: &[u8] = &[1, 3, 5, 7, 9, 11, 13, 15, 17, 19, 21, 23, 25, 27, 29, 31];
const WORKDAYS: &[u8] = &[1, 2, 3, 4, 5];

const ROWS: &[Row] = &[
    Row {
        dialect: ODialect::Cronie,
        expr: "* * * * *",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::Wildcard(true),
            Check::DomFull,
            Check::DowFull,
        ],
        why: "R-01 2.4: both day fields start with *; the oracle keeps the full DOM side",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "*/15 9-17 * * 1-5",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::Wildcard(true),
            Check::Minutes(&[0, 15, 30, 45]),
            Check::Dow(WORKDAYS),
        ],
        why: "R-01 2.3/2.4/2.7: the minute starts with * so the job is wildcard class and the DOW side restricts the day",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 */2 * 1",
        checks: &[
            Check::Combine(OCombine::And),
            Check::Dom(ODD_DAYS),
            Check::Dow(&[1]),
        ],
        why: "R-01 2.4: */2 sets DOM_STAR but still fixes odd days, so AND applies",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 1,15 * 5",
        checks: &[
            Check::Combine(OCombine::Or),
            Check::Dom(&[1, 15]),
            Check::Dow(&[5]),
        ],
        why: "R-01 2.4: neither day field starts with * so the two sides OR",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 5,* * 1",
        checks: &[
            Check::Combine(OCombine::Or),
            Check::DomFull,
            Check::Dow(&[1]),
        ],
        why: "R-01 2.4: only the first character sets the star flag, so 5,* is OR",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 *,5 * 1",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::DomFull,
            Check::Dow(&[1]),
        ],
        why: "R-01 2.4: a first-character * makes the DOM side a full star side",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 13 * */5",
        checks: &[
            Check::Combine(OCombine::And),
            Check::Dom(&[13]),
            Check::Dow(&[5, 7]),
        ],
        why: "R-01 2.4: DOW starts with * and */5 keeps Sunday and Friday",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 29 2 */7",
        checks: &[
            Check::Combine(OCombine::And),
            Check::Months(&[2]),
            Check::Dom(&[29]),
            Check::Dow(&[7]),
        ],
        why: "R-01 3 Q22: 0 and 7 are both Sunday, so */7 keeps Sunday",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 * * 7",
        checks: &[Check::Combine(OCombine::DowOnly), Check::Dow(&[7])],
        why: "R-01 2.2/3 Q10: DOW 7 is Sunday",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 * * fri-sun",
        checks: &[Check::Combine(OCombine::DowOnly), Check::Dow(&[5, 6, 7])],
        why: "R-01 2.3/3 Q05: cronie wraps x-0 to x-7",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 * jan-mar *",
        checks: &[Check::Combine(OCombine::DomOnly), Check::Months(&[1, 2, 3])],
        why: "R-01 2.2/3 Q06: three-letter month names work in ranges",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "@hourly",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::Wildcard(true),
            Check::Minutes(&[0]),
            Check::Hours(&[
                0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22,
                23,
            ]),
        ],
        why: "R-01 2.5: @hourly expands to 0 * * * *",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "@weekly",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::Wildcard(false),
            Check::Dow(&[7]),
        ],
        why: "R-01 2.5: @weekly expands to 0 0 * * 0",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "@yearly",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::Wildcard(false),
            Check::Months(&[1]),
            Check::Dom(&[1]),
        ],
        why: "R-01 2.5: @yearly expands to 0 0 1 1 *",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "@reboot",
        checks: &[],
        why: "R-01 2.5: @reboot is not a calendar schedule and is not modelled",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "5/15 * * * *",
        checks: &[],
        why: "R-01 2.3: a step on a single value is rejected",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "*/0 * * * *",
        checks: &[],
        why: "R-01 2.3: step 0 is rejected",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "10-5 * * * *",
        checks: &[],
        why: "R-01 2.3: a reversed range is rejected",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "* * * * 8",
        checks: &[],
        why: "R-01 2.2: DOW above 7 is rejected",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "0 0 * january *",
        checks: &[],
        why: "R-01 3 Q07: names are exactly three letters",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "@every 5m",
        checks: &[],
        why: "R-01 3 Q23: @every is not a vixie macro",
    },
    Row {
        dialect: ODialect::Cronie,
        expr: "TZ=UTC 0 * * * *",
        checks: &[],
        why: "R-01 2.1: a zone prefix is not modelled",
    },
    Row {
        dialect: ODialect::Vixie,
        expr: "0 0 */2 * sun",
        checks: &[
            Check::Combine(OCombine::And),
            Check::Dom(ODD_DAYS),
            Check::Dow(&[7]),
        ],
        why: "R-01 2.4: the first * character sets DOM_STAR",
    },
    Row {
        dialect: ODialect::Vixie,
        expr: "0 0 1,15 * 5",
        checks: &[
            Check::Combine(OCombine::Or),
            Check::Dom(&[1, 15]),
            Check::Dow(&[5]),
        ],
        why: "R-01 2.4: neither side is a star side, so OR",
    },
    Row {
        dialect: ODialect::Vixie,
        expr: "@yearly",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::Months(&[1]),
            Check::Dom(&[1]),
        ],
        why: "R-01 2.5: the macro expands the same way in the vixie family",
    },
    Row {
        dialect: ODialect::Vixie,
        expr: "0 0 * * fri-sun",
        checks: &[],
        why: "R-01 2.3: only cronie wraps x-0 to x-7",
    },
    Row {
        dialect: ODialect::Posix,
        expr: "0 0 1,15 * 1",
        checks: &[
            Check::Combine(OCombine::Or),
            Check::Dom(&[1, 15]),
            Check::Dow(&[1]),
        ],
        why: "R-01 3 Q53: plain numbers, ranges and lists are the POSIX subset",
    },
    Row {
        dialect: ODialect::Posix,
        expr: "0 0 * * 0",
        checks: &[Check::Combine(OCombine::DowOnly), Check::Dow(&[7])],
        why: "R-01 2.2: 0 is Sunday",
    },
    Row {
        dialect: ODialect::Posix,
        expr: "*/5 * * * *",
        checks: &[],
        why: "R-01 3 Q53: POSIX has no steps",
    },
    Row {
        dialect: ODialect::Posix,
        expr: "0 0 * * mon",
        checks: &[],
        why: "R-01 3 Q53: POSIX has no names",
    },
    Row {
        dialect: ODialect::Posix,
        expr: "0 0 * * 7",
        checks: &[],
        why: "R-01 3 Q53: POSIX does not accept DOW 7",
    },
    Row {
        dialect: ODialect::Posix,
        expr: "@daily",
        checks: &[],
        why: "R-01 3 Q53: POSIX has no macros",
    },
    Row {
        dialect: ODialect::Gha,
        expr: "30 5 * * 1-5",
        checks: &[
            Check::Combine(OCombine::And),
            Check::Minutes(&[30]),
            Check::Hours(&[5]),
            Check::Dow(WORKDAYS),
        ],
        why: "R-02 G7/G9 + DIV-GHA-01: five fields, DOW 0-6; `*` is the first-character star",
    },
    Row {
        dialect: ODialect::Gha,
        expr: "20/15 * * * *",
        checks: &[
            Check::Combine(OCombine::And),
            Check::Wildcard(true),
            Check::Minutes(&[20, 35, 50]),
        ],
        why: "R-02 G9: 20/15 means minutes 20, 35, 50; the hour field * is wildcard class",
    },
    Row {
        dialect: ODialect::Gha,
        expr: "0 0 13 * 5",
        checks: &[
            Check::Combine(OCombine::Or),
            Check::Dom(&[13]),
            Check::Dow(&[5]),
        ],
        why: "R-02 G19: the documented POSIX reading is OR",
    },
    Row {
        dialect: ODialect::Gha,
        expr: "0 0 */2 * 1",
        checks: &[
            Check::Combine(OCombine::And),
            Check::Dom(ODD_DAYS),
            Check::Dow(&[1]),
        ],
        why: "DIV-GHA-01: GHA's first-character-star reading makes */2 a starred side",
    },
    Row {
        dialect: ODialect::Gha,
        expr: "0 0 * jan-mar mon-fri",
        checks: &[
            Check::Combine(OCombine::And),
            Check::Months(&[1, 2, 3]),
            Check::Dow(WORKDAYS),
        ],
        why: "R-02 G7/EC-GHA-16 + DIV-GHA-01: names are accepted; `*` is the star side",
    },
    Row {
        dialect: ODialect::Gha,
        expr: "0 0 * * 7",
        checks: &[],
        why: "R-02 G7: GHA DOW is 0-6 only",
    },
    Row {
        dialect: ODialect::Gha,
        expr: "0 0 ? * 1",
        checks: &[],
        why: "R-02 4.1: GHA does not document ?",
    },
    Row {
        dialect: ODialect::Gha,
        expr: "@daily",
        checks: &[],
        why: "R-02 G10: GHA has no macros",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "0 0 */2 * 1",
        checks: &[
            Check::Combine(OCombine::Or),
            Check::Dom(ODD_DAYS),
            Check::Dow(&[1]),
        ],
        why: "R-02 R15/R21: a step above 1 clears the robfig star bit",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "0 0 */1 * 1",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::DomFull,
            Check::Dow(&[1]),
        ],
        why: "R-02 R15: step 1 keeps the star bit",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "0 0 * * ?",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::DomFull,
            Check::DowFull,
        ],
        why: "R-02 R13: ? is * and sets the star bit",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "? * * * *",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::Wildcard(true),
            Check::Seconds(&[0]),
        ],
        why: "R-02 R13: ? in the minute field means *; the hour field * is wildcard class",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "5/15 * * * *",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::Minutes(&[5, 20, 35, 50]),
        ],
        why: "R-02 R15: N/s means N to the field maximum",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "0 0 1,,2 * *",
        checks: &[Check::Combine(OCombine::DomOnly), Check::Dom(&[1, 2])],
        why: "R-02 R12: empty list items are dropped",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "*-5 * * * *",
        checks: &[Check::Combine(OCombine::DomOnly), Check::Wildcard(true)],
        why: "R-02 R13: the rest of a star-headed range is ignored",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "+5 * * * *",
        checks: &[Check::Combine(OCombine::DomOnly), Check::Minutes(&[5])],
        why: "R-02 R17: robfig integers accept a leading plus",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "0 0 * * 7",
        checks: &[],
        why: "R-02 R19: robfig DOW is 0-6",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "0 0 L * *",
        checks: &[],
        why: "R-02 R19: Quartz specials are rejected in K8s",
    },
    Row {
        dialect: ODialect::K8s,
        expr: "CRON_TZ=UTC 0 * * * *",
        checks: &[],
        why: "A zone prefix is left to the core and reported as unparsed",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 9 ? * 2-6",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::Wildcard(false),
            Check::Dom(&[]),
            Check::Dow(WORKDAYS),
            Check::AnyYears,
        ],
        why: "R-03 2.1/2.4: Quartz 2-6 is Monday to Friday",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 9 ? * 1",
        checks: &[Check::Combine(OCombine::DowOnly), Check::Dow(&[7])],
        why: "R-03 2.1: Quartz 1 is Sunday",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 12 * * ?",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::DomFull,
            Check::Dow(&[]),
        ],
        why: "R-03 2.4: DOW ? means the DOM side decides",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 12 ? * *",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::Dom(&[]),
            Check::DowFull,
        ],
        why: "R-03 2.4: DOM ? means the DOW side decides",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 12 ? * MON-FRI",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::Dom(&[]),
            Check::Dow(WORKDAYS),
        ],
        why: "R-03 2.1: Quartz names run SUN=1 through SAT=7",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "30 0 12 ? * 2-6 2027",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::Seconds(&[30]),
            Check::Dow(WORKDAYS),
            Check::Years(&[2027]),
        ],
        why: "R-03 2.1/2.6: the seventh field is a year",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 28-3 * ?",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::Dom(&[1, 2, 3, 28, 29, 30, 31]),
        ],
        why: "R-03 2.3/2.5: Quartz wraps a reversed DOM range mod 31",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 6-2",
        checks: &[Check::Combine(OCombine::DowOnly), Check::Dow(&[1, 5, 6, 7])],
        why: "R-03 2.5: Quartz wraps a DOW range and 0 maps to 7",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 12 * * MON",
        checks: &[],
        why: "R-03 2.4: both day fields restricted is refused",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 12 ? * ?",
        checks: &[],
        why: "R-03 2.4: both day fields ? is refused",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 L * ?",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::DomRules(&[ODom::Last(0)]),
        ],
        why: "R-03 2.3: L in day-of-month is the last day of the month",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 L-3 * ?",
        checks: &[Check::DomRules(&[ODom::Last(3)])],
        why: "R-03 2.3: L-n is n days before the last day",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 LW * ?",
        checks: &[Check::DomRules(&[ODom::NearestWeekdayLastMinus(0)])],
        why: "R-03 2.3: LW is the nearest weekday to the last day",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 L-3W * ?",
        checks: &[Check::DomRules(&[ODom::NearestWeekdayLastMinus(3)])],
        why: "R-03 2.3: L-nW is the nearest weekday to the last day minus n",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 15W * ?",
        checks: &[
            Check::Combine(OCombine::DomOnly),
            Check::DomRules(&[ODom::NearestWeekday(15)]),
        ],
        why: "R-03 2.3: nW is the weekday nearest to day n in the same month",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 1W,L,15 * ?",
        checks: &[Check::DomRules(&[
            ODom::NearestWeekday(1),
            ODom::Last(0),
            ODom::Day(15),
        ])],
        why: "R-03 4.1: a DOM list mixes nW, L and plain days",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 L,15 * ?",
        checks: &[Check::DomRules(&[ODom::Last(0), ODom::Day(15)])],
        why: "R-03 4.1: special items keep their place before the plain-day group",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 2#1",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::DowRules(&[ODow::Nth(1, 1)]),
        ],
        why: "R-03 2.3: d#k is the k-th occurrence of weekday d; Quartz 2 is ISO Monday",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 6L",
        checks: &[Check::DowRules(&[ODow::Last(5)])],
        why: "R-03 2.3: dL is the last weekday d; Quartz 6 is ISO Friday",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * L",
        checks: &[Check::DowRules(&[ODow::Day(6)])],
        why: "R-03 2.3: L alone in day-of-week is Saturday (Quartz 7)",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * FRIL",
        checks: &[Check::DowRules(&[ODow::Last(5)])],
        why: "R-03 2.3: dL accepts the weekday name too",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * MON#1",
        checks: &[Check::DowRules(&[ODow::Nth(1, 1)])],
        why: "R-03 2.3: d#k accepts the weekday name too",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 l-3w * ?",
        checks: &[Check::DomRules(&[ODom::NearestWeekdayLastMinus(3)])],
        why: "R-03 2.1: Quartz specials are case-insensitive",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 L-31 * ?",
        checks: &[],
        why: "R-03 4.2: L-n has n at most 30",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 L-W * ?",
        checks: &[],
        why: "R-03 4.2: L-W is refused; LW is the accepted form",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 0W * ?",
        checks: &[],
        why: "R-03 4.2: nW needs a day in 1..31",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 6#6",
        checks: &[],
        why: "R-03 4.2: d#k has k in 1..5",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 6#3,2",
        checks: &[],
        why: "R-03 4.2: # cannot be combined with another day-of-week item",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 1-5L",
        checks: &[],
        why: "R-03 4.2: L cannot follow a day-of-week range",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 L * 1",
        checks: &[],
        why: "R-03 4.2: L in the month field is refused",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 0",
        checks: &[],
        why: "R-03 2.1: Quartz DOW starts at 1",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 1 1900",
        checks: &[],
        why: "R-03 2.6: years outside 1970-2199 are refused",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 1 2030-2020",
        checks: &[],
        why: "R-03 2.6: a reversed year range is refused",
    },
    Row {
        dialect: ODialect::Quartz,
        expr: "0 0 0 ? * 1 2027",
        checks: &[
            Check::Combine(OCombine::DowOnly),
            Check::Dow(&[7]),
            Check::Years(&[2027]),
        ],
        why: "R-03 2.1: Quartz 1 is Sunday in the year field form",
    },
];

fn verify(row: &Row) {
    match parse_text(row.dialect, row.expr) {
        Ok(schedule) => {
            assert!(
                !row.checks.is_empty(),
                "{} should be rejected: {}",
                row.expr,
                row.why
            );
            for check in row.checks {
                check.apply(&schedule, row.why);
            }
        }
        Err(error) => assert!(
            row.checks.is_empty(),
            "{} should parse ({error:?}): {}",
            row.expr,
            row.why
        ),
    }
}

/// The clean-room parser must match the hand-derived dialect table for its
/// accepted and rejected forms, not just say yes or no.
/// T-11-033
#[test]
fn t_11_033_text_parser_hand_table_matches_the_research_tables() {
    assert!(ROWS.len() >= 40, "the hand table is too small");
    for row in ROWS {
        verify(row);
    }
}

/// EC-ORA-031
/// Cronie keeps a first-character star side even when its step leaves fixed
/// days, so the two day sides must combine with AND.
/// T-11-046
#[test]
fn t_11_046_cronie_star_step_keeps_odd_dom_days() {
    let schedule = parse_text(ODialect::Cronie, "0 0 */2 * 1").expect("cronie parse");
    assert_eq!(schedule.combine, OCombine::And);
    let expected: Vec<ODom> = ODD_DAYS.iter().map(|day| ODom::Day(*day)).collect();
    assert_eq!(schedule.dom, expected);
    assert_eq!(schedule.dow, vec![ODow::Day(1)]);
}

/// EC-ORA-032
/// robfig clears the star bit when a step is above one, so the same text
/// combines the two day sides with OR.
/// T-11-047
#[test]
fn t_11_047_k8s_star_step_clears_the_star_side() {
    let schedule = parse_text(ODialect::K8s, "0 0 */2 * 1").expect("k8s parse");
    assert_eq!(schedule.combine, OCombine::Or);
    let expected: Vec<ODom> = ODD_DAYS.iter().map(|day| ODom::Day(*day)).collect();
    assert_eq!(schedule.dom, expected);
    assert_eq!(schedule.dow, vec![ODow::Day(1)]);
}

/// EC-ORA-033
/// Quartz numbers Sunday as one, which the oracle stores as ISO day seven.
/// T-11-048
#[test]
fn t_11_048_quartz_weekday_one_is_iso_sunday() {
    let schedule = parse_text(ODialect::Quartz, "0 0 9 ? * 1").expect("quartz parse");
    assert_eq!(schedule.combine, OCombine::DowOnly);
    assert_eq!(schedule.dow, vec![ODow::Day(7)]);
}

fn quartz(expr: &str) -> OracleSchedule {
    parse_text(ODialect::Quartz, expr).expect("Quartz expression parses")
}

fn quartz_dom(expr: &str, year: i64, month: u8, day: u8) -> bool {
    matches(&quartz(expr), year, month, day, 0, 0, 0)
}

/// Quartz day-of-month specials read into the oracle model and evaluate by
/// scanning the month's calendar days.
/// T-11-058 / EC-ORA-043
#[test]
fn t_11_058_quartz_dom_specials_parse_and_match_hand_dates() {
    assert_eq!(quartz("0 0 0 L * ?").dom, vec![ODom::Last(0)]);
    assert_eq!(quartz("0 0 0 L-3 * ?").dom, vec![ODom::Last(3)]);
    assert_eq!(
        quartz("0 0 0 LW * ?").dom,
        vec![ODom::NearestWeekdayLastMinus(0)]
    );
    assert_eq!(
        quartz("0 0 0 L-3W * ?").dom,
        vec![ODom::NearestWeekdayLastMinus(3)]
    );
    assert_eq!(quartz("0 0 0 15W * ?").dom, vec![ODom::NearestWeekday(15)]);
    assert!(quartz_dom("0 0 0 L * ?", 2027, 2, 28));
    assert!(!quartz_dom("0 0 0 L * ?", 2027, 2, 27));
    assert!(quartz_dom("0 0 0 L-3 * ?", 2027, 2, 25));
    assert!(quartz_dom("0 0 0 LW * ?", 2027, 2, 26));
    assert!(!quartz_dom("0 0 0 LW * ?", 2027, 2, 28));
    // 15 Feb 2025 is a Saturday, so 15W lands on Friday the 14th.
    assert!(quartz_dom("0 0 0 15W * ?", 2025, 2, 14));
    assert!(!quartz_dom("0 0 0 15W * ?", 2025, 2, 15));
    assert!(quartz_dom("0 0 0 L-3W * ?", 2027, 2, 25));
}

/// Quartz day-of-week specials read into the oracle model: `L` alone is
/// Saturday, `dL` is the last weekday d and `d#k` is its k-th occurrence.
/// T-11-059 / EC-ORA-044
#[test]
fn t_11_059_quartz_dow_specials_parse_and_match_hand_dates() {
    assert_eq!(quartz("0 0 0 ? * 6#3").dow, vec![ODow::Nth(5, 3)]);
    assert_eq!(quartz("0 0 0 ? * MON#1").dow, vec![ODow::Nth(1, 1)]);
    assert_eq!(quartz("0 0 0 ? * 6L").dow, vec![ODow::Last(5)]);
    assert_eq!(quartz("0 0 0 ? * FRIL").dow, vec![ODow::Last(5)]);
    assert_eq!(quartz("0 0 0 ? * L").dow, vec![ODow::Day(6)]);
    // December 2026: Fridays are 4, 11, 18 and 25; the third is the 18th,
    // the last is the 25th, and L alone is every Saturday.
    assert!(quartz_dom("0 0 0 ? * 6#3", 2026, 12, 18));
    assert!(!quartz_dom("0 0 0 ? * 6#3", 2026, 12, 25));
    assert!(quartz_dom("0 0 0 ? * 6L", 2026, 12, 25));
    assert!(!quartz_dom("0 0 0 ? * 6L", 2026, 12, 18));
    assert!(quartz_dom("0 0 0 ? * L", 2026, 12, 5));
    assert!(!quartz_dom("0 0 0 ? * L", 2026, 12, 4));
    assert!(quartz_dom("0 0 0 ? * MON#1", 2026, 12, 7));
    assert!(quartz_dom("0 0 0 ? * FRIL", 2026, 12, 25));
}

/// Misplaced or out-of-range Quartz special forms stay parse rejections.
/// T-11-060 / EC-ORA-045
#[test]
fn t_11_060_quartz_special_rejections_stay_rejected() {
    for expr in [
        "0 0 0 L-31 * ?",
        "0 0 0 L-W * ?",
        "0 0 0 0W * ?",
        "0 0 0 ? * 6#6",
        "0 0 0 ? * 6#3,2",
        "0 0 0 ? * 1-5L",
        "0 0 0 1 L ?",
        "0 0 L * * ?",
    ] {
        assert!(
            parse_text(ODialect::Quartz, expr).is_err(),
            "{expr} must stay rejected"
        );
    }
}

/// No identifier, comment or string in text.rs may use a forbidden parser word
/// from the clean-room rule, so the source itself is the evidence.
/// T-11-039
#[test]
fn t_11_039_text_parser_source_has_no_forbidden_words() {
    let source = include_str!("../../src/text.rs");
    for word in ["Span", "Token", "lex"] {
        assert!(!source.contains(word), "text.rs contains {word}");
    }
}
