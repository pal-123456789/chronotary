//! One module per shipped lint rule.

pub(crate) mod cp001_dst_gap;
pub(crate) mod cp002_dst_fold;
pub(crate) mod cp003_dom_dow_or_trap;
pub(crate) mod cp004_star_step_quirk;
pub(crate) mod cp005_never_fires;
pub(crate) mod cp006_rare_fires;
pub(crate) mod cp007_gha_min_interval;
pub(crate) mod cp008_gha_top_of_hour;
pub(crate) mod cp009_k8s_no_timezone;
pub(crate) mod cp010_k8s_tz_in_schedule;
pub(crate) mod cp011_month_end_skip;
pub(crate) mod cp012_weekday_numbering_paste;
pub(crate) mod cp013_collision;
pub(crate) mod cp016_robfig_quirk_accepted;
pub(crate) mod cp017_quartz_year_horizon;
pub(crate) mod cp018_nondeterministic_field;
pub(crate) mod cp019_systemd_timer_jitter;
pub(crate) mod cp020_anchor_dependent;
pub(crate) mod cp021_dst_runtime_dependent;
pub(crate) mod cp022_crontab_format;
pub(crate) mod cp023_percent_in_command;
pub(crate) mod cp024_k8s_starting_deadline;
pub(crate) mod cp026_hours_not_minutes;
pub(crate) mod cp027_uneven_step;
pub(crate) mod cp028_either_day_trap;
pub(crate) mod cp029_k8s_concurrency_allow;
