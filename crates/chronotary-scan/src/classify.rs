//! Path-first file classification with a whole-file content sniff.

use std::path::Path;

use crate::extract::crontab::has_five_field_entry;
use crate::meta::SourceKind;

/// Classification details used by the walker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Classified {
    /// The source kind.
    pub kind: SourceKind,
    /// Whether a crontab has a user field.
    pub system_tab: bool,
    /// Whether the file matched because of its content.
    pub sniffed: bool,
}

/// Classify one file by its match path and entire content.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "INVARIANT: the public classification entry point is exercised by unit tests"
    )
)]
pub(crate) fn classify(rel_path: &str, head: &[u8]) -> Option<SourceKind> {
    classify_detail(rel_path, head).map(|classified| classified.kind)
}

/// Classify one file and keep the system-tab and sniff details.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the ordered path/content rules of MOD-15 18.2 are one match table"
)]
pub(crate) fn classify_detail(rel_path: &str, head: &[u8]) -> Option<Classified> {
    let path = rel_path.replace('\\', "/");
    let file_name = path.rsplit('/').next().unwrap_or(path.as_str());
    let text = std::str::from_utf8(head).ok();
    if let Some(classified) = classify_github(&path, file_name) {
        return Some(classified);
    }
    if file_name == "crontab" {
        return Some(Classified {
            kind: SourceKind::Crontab,
            system_tab: is_etc_crontab(&path),
            sniffed: false,
        });
    }
    if parent_name(&path) == Some("cron.d") {
        return Some(Classified {
            kind: SourceKind::CronD,
            system_tab: true,
            sniffed: false,
        });
    }
    if has_extension(file_name, "crontab") || has_extension(file_name, "cron") {
        // EC-SCAN-044: a directory named `cron` proves nothing; `src/cron/mod.rs` is
        // source code and falls through to the extension-less content rule.
        return Some(Classified {
            kind: SourceKind::Crontab,
            system_tab: false,
            sniffed: false,
        });
    }
    if (has_extension(file_name, "yml") || has_extension(file_name, "yaml"))
        && text.is_some_and(|body| body.contains("kind: CronJob"))
    {
        return Some(Classified {
            kind: SourceKind::K8sCronJob,
            system_tab: false,
            sniffed: false,
        });
    }
    if has_extension(file_name, "timer") {
        return Some(Classified {
            kind: SourceKind::Timer,
            system_tab: false,
            sniffed: false,
        });
    }
    if has_extension(file_name, "tf") {
        return Some(Classified {
            kind: SourceKind::Terraform,
            system_tab: false,
            sniffed: false,
        });
    }
    let lowered = file_name.to_ascii_lowercase();
    if matches!(lowered.as_str(), "template.yaml" | "template.yml") {
        return Some(Classified {
            kind: SourceKind::Sam,
            system_tab: false,
            sniffed: false,
        });
    }
    if matches!(lowered.as_str(), "serverless.yml" | "serverless.yaml") {
        return Some(Classified {
            kind: SourceKind::Serverless,
            system_tab: false,
            sniffed: false,
        });
    }
    if (has_extension(file_name, "yml")
        || has_extension(file_name, "yaml")
        || has_extension(file_name, "json"))
        && text.is_some_and(|body| {
            body.contains("AWS::Events::Rule") || body.contains("AWS::Scheduler::Schedule")
        })
    {
        return Some(Classified {
            kind: SourceKind::Sam,
            system_tab: false,
            sniffed: false,
        });
    }
    if !file_name.contains('.') && text.is_some_and(has_five_field_entry) {
        // EC-SCAN-035: only an extension-less file is sniffed, so Markdown that quotes
        // a crontab line is never a source.
        return Some(Classified {
            kind: SourceKind::Crontab,
            system_tab: false,
            sniffed: true,
        });
    }
    None
}

fn classify_github(path: &str, file_name: &str) -> Option<Classified> {
    let rest = path.strip_prefix(".github/workflows/")?;
    if rest.contains('/') {
        return None;
    }
    if has_extension(file_name, "yml") || has_extension(file_name, "yaml") {
        Some(Classified {
            kind: SourceKind::GhaWorkflow,
            system_tab: false,
            sniffed: false,
        })
    } else {
        None
    }
}

fn has_extension(file_name: &str, extension: &str) -> bool {
    Path::new(file_name)
        .extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

fn is_etc_crontab(path: &str) -> bool {
    path == "etc/crontab" || path.ends_with("/etc/crontab")
}

fn parent_name(path: &str) -> Option<&str> {
    path.rsplit_once('/')
        .map(|(parent, _)| parent.rsplit('/').next().unwrap_or(parent))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test ids covered here: T-15-050.

    #[test]
    /// A cron directory in source code is not a crontab; no extension and no content makes it one.
    fn t_15_050_source_files_named_cron_are_not_classified() {
        assert!(classify("src/cron/mod.rs", b"pub fn x() {}\n").is_none());
        assert!(classify("cron/README.md", b"# cron\n0 7 * * * /bin/job\n").is_none());
    }

    #[test]
    /// Only the repository-root `.github/workflows` is recognised, not a vendored nested copy.
    fn nested_workflow_directory_is_not_classified() {
        assert_eq!(
            classify(".github/workflows/a.yml", b"on: push\n"),
            Some(SourceKind::GhaWorkflow)
        );
        assert_eq!(
            classify("vendor/x/.github/workflows/a.yml", b"on: push\n"),
            None
        );
    }

    #[test]
    /// A YAML file is a Kubernetes source only when the whole file names a `CronJob` kind.
    fn yaml_classification_uses_the_whole_content() {
        assert_eq!(
            classify("render.yaml", b"kind: CronJob\n"),
            Some(SourceKind::K8sCronJob)
        );
        assert_eq!(classify("other.yaml", b"kind: ConfigMap\n"), None);
    }

    #[test]
    /// An extension-less file with a real crontab line is sniffed; a Markdown file never is.
    fn extensionless_crontab_sniff_requires_content() {
        let classified = classify_detail("jobs", b"0 7 * * * /bin/job\n").expect("sniffed");
        assert_eq!(classified.kind, SourceKind::Crontab);
        assert!(classified.sniffed);
        assert!(classify("README.md", b"0 7 * * * /bin/job\n").is_none());
    }

    #[test]
    /// System crontabs keep their user field, while a user crontab does not.
    fn system_crontab_paths_are_marked_as_system_tabs() {
        assert!(classify_detail("etc/crontab", b"").is_some_and(|c| c.system_tab));
        assert!(classify_detail("etc/cron.d/backup", b"").is_some_and(|c| c.system_tab));
        assert!(!classify_detail("ops/cron/user.crontab", b"").is_some_and(|c| c.system_tab));
    }

    #[test]
    /// AWS sources and `.timer` files are both classified.
    fn aws_sources_are_classified_and_timer_is_classified() {
        assert_eq!(
            classify("main.tf", b"resource x {}\n"),
            Some(SourceKind::Terraform)
        );
        assert_eq!(
            classify("template.yaml", b"Resources: {}\n"),
            Some(SourceKind::Sam)
        );
        assert_eq!(
            classify("serverless.yml", b"functions: {}\n"),
            Some(SourceKind::Serverless)
        );
        assert_eq!(
            classify("demo.timer", b"[Timer]\n"),
            Some(SourceKind::Timer)
        );
    }
}
