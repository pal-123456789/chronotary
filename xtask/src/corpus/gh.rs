//! A small `gh` wrapper: argument lists only, response headers parsed.
//!
//! The token never reaches this process: `gh` reads it from its own keyring
//! and this module only sees stdout. Every call is a list, never a shell
//! string, so a query cannot turn into a command.

use anyhow::{Context, Result, anyhow};
use std::process::Command;

/// Parsed response headers that decide rate-limit waits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Headers {
    /// `retry-after`, in seconds.
    pub retry_after: Option<u64>,
    /// `x-ratelimit-remaining`.
    pub remaining: Option<u64>,
    /// `x-ratelimit-reset`, Unix seconds.
    pub reset: Option<i64>,
    /// `x-ratelimit-limit`.
    pub limit: Option<u64>,
}

/// One `gh api -i` answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    /// HTTP status code.
    pub status: u16,
    /// Parsed headers.
    pub headers: Headers,
    /// Response body, without the header block.
    pub body: String,
}

/// Parse the `-i` output: status line, headers, blank line, body.
pub fn parse_response(text: &str) -> Result<Response> {
    let (head, body) = split_head_body(text);
    let mut lines = head.lines();
    let status_line = lines.next().ok_or_else(|| anyhow!("empty gh response"))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| anyhow!("no HTTP status in `{}`", status_line.trim()))?;
    let mut headers = Headers::default();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "retry-after" => headers.retry_after = value.parse().ok(),
            "x-ratelimit-remaining" => headers.remaining = value.parse().ok(),
            "x-ratelimit-reset" => headers.reset = value.parse().ok(),
            "x-ratelimit-limit" => headers.limit = value.parse().ok(),
            _ => {}
        }
    }
    Ok(Response {
        status,
        headers,
        body: body.to_string(),
    })
}

fn split_head_body(text: &str) -> (&str, &str) {
    if let Some(index) = text.find("\r\n\r\n") {
        return (&text[..index], &text[index + 4..]);
    }
    if let Some(index) = text.find("\n\n") {
        return (&text[..index], &text[index + 2..]);
    }
    (text, "")
}

impl Headers {
    /// How long to sleep before retrying, or `None` when the answer is final.
    ///
    /// `retry-after` wins; otherwise a zero remaining count waits until the
    /// reset instant. The result is never negative.
    pub fn wait_seconds(&self, now_epoch: i64) -> Option<u64> {
        if let Some(seconds) = self.retry_after {
            return Some(seconds);
        }
        if self.remaining == Some(0) {
            let reset = self.reset?;
            return Some(u64::try_from(reset.saturating_sub(now_epoch)).unwrap_or(0));
        }
        None
    }
}

/// Split a shard whose hit count reached the 1,000-result cap.
///
/// Returns `None` when the shard cannot be split any further.
pub fn split_shard(low: u64, high: u64, total: u64) -> Option<[(u64, u64); 2]> {
    if total < 1_000 || high <= low {
        return None;
    }
    let middle = low + (high - low) / 2;
    if middle >= high {
        return None;
    }
    Some([(low, middle), (middle + 1, high)])
}

/// Run `gh` with an argument list and return stdout, stderr and the code.
fn run_gh(arguments: &[String]) -> Result<(String, String, i32)> {
    let output = Command::new("gh")
        .args(arguments)
        .output()
        .context("run `gh`; install the GitHub CLI and run `gh auth login`")?;
    let code = output.status.code().unwrap_or(1);
    Ok((
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        code,
    ))
}

/// Whether `gh auth status` exits zero.
pub fn auth_status() -> bool {
    Command::new("gh")
        .args(["auth", "status"])
        .output()
        .is_ok_and(|output| output.status.success())
}

/// The installed `gh --version` first line.
pub fn version() -> Result<String> {
    let (stdout, stderr, code) = run_gh(&["--version".to_string()])?;
    if code != 0 {
        return Err(anyhow!("gh --version failed: {}", stderr.trim()));
    }
    Ok(stdout.lines().next().unwrap_or("gh").trim().to_string())
}

/// `GET search/code` with headers (`-i`).
pub fn code_search(query: &str, page: u32, per_page: u32) -> Result<Response> {
    let arguments = vec![
        "api".to_string(),
        "-X".to_string(),
        "GET".to_string(),
        "search/code".to_string(),
        "-f".to_string(),
        format!("q={query}"),
        "-f".to_string(),
        format!("per_page={per_page}"),
        "-f".to_string(),
        format!("page={page}"),
        "-i".to_string(),
    ];
    let (stdout, stderr, code) = run_gh(&arguments)?;
    if stdout.trim().is_empty() {
        return Err(anyhow!(
            "gh api search/code failed (exit {code}): {}",
            stderr.trim()
        ));
    }
    parse_response(&stdout)
}

/// `gh api graphql -f query=...`.
pub fn graphql(query: &str) -> Result<Response> {
    let arguments = vec![
        "api".to_string(),
        "graphql".to_string(),
        "-f".to_string(),
        format!("query={query}"),
        "-i".to_string(),
    ];
    let (stdout, stderr, code) = run_gh(&arguments)?;
    if stdout.trim().is_empty() {
        return Err(anyhow!(
            "gh api graphql failed (exit {code}): {}",
            stderr.trim()
        ));
    }
    parse_response(&stdout)
}

#[cfg(test)]
mod tests {
    use super::{parse_response, split_shard};

    #[test]
    fn headers_are_parsed_from_a_recorded_answer() {
        let text = "HTTP/2.0 200 OK\r\nX-RateLimit-Remaining: 7\r\nX-RateLimit-Reset: 100\r\n\r\n{\"total_count\":1}";
        let response = parse_response(text).unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.headers.remaining, Some(7));
        assert_eq!(response.headers.reset, Some(100));
        assert_eq!(response.body, "{\"total_count\":1}");
    }

    #[test]
    fn a_full_shard_splits_and_a_small_one_does_not() {
        let halves = split_shard(0, 9, 1_000).unwrap();
        assert_eq!(halves, [(0, 4), (5, 9)]);
        assert!(split_shard(0, 9, 999).is_none());
        assert!(split_shard(4, 4, 5_000).is_none());
    }
}
