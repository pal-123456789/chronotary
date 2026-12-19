#!/usr/bin/env python3
"""Python foreign-oracle harness: cronsim 2.9 and croniter 7.0.0.

Reads query JSONL (MOD-00 section 8.3) from stdin or the given files and writes one
manifest line per selected oracle followed by answer JSONL.  The harness never writes
files, never downloads anything and never calls the clock for an answer: the only clock
use is the manifest's generated_utc stamp.  A bad query becomes a status record; it never
aborts the run.  Run it with ``python -I`` so that the pinned venv is the only import root.

Oracle versions are checked exactly; a wrong installed version is refused instead of
silently producing answers under the wrong pin.  See oracles/README.md for provenance,
licences and the reproduction commands.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import importlib.metadata
import json
import sys
import time
from pathlib import Path
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

EXPECTED_VERSIONS = {
    "cronsim": "2.9",
    "croniter": "7.0.0",
    "python-dateutil": "4.0.0",
    "tzdata": "2026.6",
}
CRONSIM_ID = "cronsim-2.9"
CRONITER_ID = "croniter-7.0.0"
CRONSIM_PROFILE = "cronsim"
CRONITER_PROFILES = (
    "croniter:day_or=1,cron_bug=1",
    "croniter:day_or=1,cron_bug=0",
)
DEFAULT_ANCHOR = "2026-12-18T18:00:00Z"


def fail(message: str) -> "NoReturn":  # type: ignore[name-defined]
    sys.stderr.write(message.rstrip("\n") + "\n")
    raise SystemExit(2)


try:
    from cronsim import CronSim, CronSimError
    from croniter import CroniterBadCronError, CroniterBadDateError, CroniterError
    from croniter import croniter as Croniter
    import tzdata
except ImportError as exc:  # pragma: no cover - only on a broken environment
    fail(
        f"missing Python oracle dependency: {exc}. Install the pinned environment with "
        r"D:\co26\venvs\oracles\Scripts\python.exe -m pip install "
        r"--cache-dir D:\co26\cache\pip --require-hashes -r oracles\python\requirements.txt"
    )


def check_versions() -> str:
    """Refuse a wrong package version and return the IANA tzdata version."""
    for distribution, wanted in EXPECTED_VERSIONS.items():
        try:
            have = importlib.metadata.version(distribution)
        except importlib.metadata.PackageNotFoundError:
            fail(
                f"missing Python oracle package {distribution}=={wanted}; install "
                r"oracles\python\requirements.txt with --require-hashes"
            )
        if have != wanted:
            fail(
                f"oracle version mismatch: {distribution}=={have}, need =={wanted}. "
                "Do not install a different version; install "
                r"oracles\python\requirements.txt with --require-hashes"
            )
    version = tzdata.IANA_VERSION
    if version != "2026f":
        fail(f"tzdata package reports IANA_VERSION {version}, need 2026f")
    return version


def utc_z(value: dt.datetime) -> str:
    """Render an instant as whole-second UTC with a trailing Z."""
    return value.astimezone(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def local_iso(value: dt.datetime, zone: ZoneInfo) -> str:
    """Render the local wall time with its UTC offset, seconds always present."""
    return value.astimezone(zone).isoformat(timespec="seconds")


def parse_instant(text: str) -> dt.datetime:
    """Parse a whole-second UTC RFC 3339 anchor."""
    normalised = text[:-1] + "+00:00" if text.endswith("Z") else text
    value = dt.datetime.fromisoformat(normalised)
    if value.tzinfo is None:
        value = value.replace(tzinfo=dt.timezone.utc)
    return value.astimezone(dt.timezone.utc)


def error_text(exc: BaseException) -> str:
    """Truncate an exception to 200 ASCII-escaped characters."""
    text = f"{type(exc).__name__}: {exc}"
    return text.encode("ascii", "backslashreplace").decode("ascii")[:200]


def answer(
    qid: str,
    oracle: str,
    profile: str,
    status: str,
    result: list,
    local: list,
    err: str | None,
    tz_version: str,
) -> dict:
    """Build one answer record in the binding field order."""
    return {
        "qid": qid,
        "oracle": oracle,
        "profile": profile,
        "status": status,
        "result": result,
        "local": local,
        "err": err,
        "oracle_tzdata": tz_version,
    }


def reference_time(zone: ZoneInfo) -> dt.datetime:
    """The fixed parse-mode anchor; no answer depends on the wall clock."""
    return parse_instant(DEFAULT_ANCHOR).astimezone(zone)


def cronsim_answer(query: dict, tz_version: str) -> dict:
    """Answer one query with cronsim 2.9, which is the Debian/cronie model."""
    qid = str(query.get("qid", ""))
    zone_name = str(query.get("zone", ""))
    try:
        zone = ZoneInfo(zone_name)
    except (ZoneInfoNotFoundError, ValueError, OSError) as exc:
        return answer(
            qid, CRONSIM_ID, CRONSIM_PROFILE, "crashed", [], [], error_text(exc), tz_version
        )
    result: list = []
    local: list = []
    err: str | None = None
    status = "ok"
    try:
        expr = str(query.get("expr", ""))
        op = query.get("op")
        if op == "parse":
            CronSim(expr, reference_time(zone))
        elif op in ("next", "prev"):
            start = parse_instant(str(query.get("from", DEFAULT_ANCHOR))).astimezone(zone)
            count = int(query.get("n", 0))
            iterator = CronSim(expr, start, reverse=(op == "prev"))
            for _ in range(count):
                try:
                    value = next(iterator)
                except StopIteration:
                    status = "no_result"
                    break
                result.append(utc_z(value))
                local.append(local_iso(value, zone))
        elif op == "match":
            for probe in query.get("probes", []):
                instant = int(parse_instant(str(probe)).timestamp())
                previous = dt.datetime.fromtimestamp(instant - 1, zone)
                try:
                    value = next(CronSim(expr, previous))
                except StopIteration:
                    result.append(False)
                    continue
                result.append(int(value.timestamp()) == instant)
        else:
            status = "parse_error"
            err = f"unknown op {op!r}"
    except CronSimError as exc:
        status = "parse_error"
        err = error_text(exc)
    except Exception as exc:  # noqa: BLE001 - every exception becomes a status record
        status = "crashed"
        err = error_text(exc)
    if status in ("parse_error", "crashed"):
        result.clear()
        local.clear()
    return answer(qid, CRONSIM_ID, CRONSIM_PROFILE, status, result, local, err, tz_version)


def croniter_answer(query: dict, profile: str, tz_version: str) -> dict:
    """Answer one query with croniter 7.0.0 under one of its two star-rule profiles."""
    qid = str(query.get("qid", ""))
    zone_name = str(query.get("zone", ""))
    try:
        zone = ZoneInfo(zone_name)
    except (ZoneInfoNotFoundError, ValueError, OSError) as exc:
        return answer(qid, CRONITER_ID, profile, "crashed", [], [], error_text(exc), tz_version)
    result: list = []
    local: list = []
    err: str | None = None
    status = "ok"
    try:
        expr = str(query.get("expr", ""))
        op = query.get("op")
        bug = profile.endswith("cron_bug=1")
        seconds_first = len(expr.split()) >= 6
        if op == "parse":
            Croniter(
                expr,
                reference_time(zone),
                day_or=True,
                implement_cron_bug=bug,
                second_at_beginning=seconds_first,
            )
        elif op in ("next", "prev"):
            start = parse_instant(str(query.get("from", DEFAULT_ANCHOR))).astimezone(zone)
            count = int(query.get("n", 0))
            iterator = Croniter(
                expr,
                start,
                day_or=True,
                implement_cron_bug=bug,
                second_at_beginning=seconds_first,
            )
            for _ in range(count):
                value = (
                    iterator.get_next(dt.datetime)
                    if op == "next"
                    else iterator.get_prev(dt.datetime)
                )
                result.append(utc_z(value))
                local.append(local_iso(value, zone))
        elif op == "match":
            for probe in query.get("probes", []):
                instant = int(parse_instant(str(probe)).timestamp())
                value = dt.datetime.fromtimestamp(instant, zone)
                matched = Croniter.match(
                    expr,
                    value,
                    day_or=True,
                    second_at_beginning=seconds_first,
                    precision_in_seconds=1 if seconds_first else None,
                )
                result.append(bool(matched))
        else:
            status = "parse_error"
            err = f"unknown op {op!r}"
    except CroniterBadCronError as exc:
        status = "parse_error"
        err = error_text(exc)
    except CroniterBadDateError:
        status = "no_result"
    except CroniterError as exc:
        status = "parse_error"
        err = error_text(exc)
    except Exception as exc:  # noqa: BLE001 - every exception becomes a status record
        status = "crashed"
        err = error_text(exc)
    if status in ("parse_error", "crashed"):
        result.clear()
        local.clear()
    return answer(qid, CRONITER_ID, profile, status, result, local, err, tz_version)


def read_input(paths: list[str]) -> bytes:
    """Read the concatenated query file bytes, or stdin when no file is named."""
    if not paths:
        return sys.stdin.buffer.read()
    chunks = []
    for name in paths:
        chunks.append(Path(name).read_bytes())
    return b"".join(chunks)


def parse_queries(raw: bytes, limit: int | None) -> list[dict]:
    """Decode JSONL queries; one malformed line is reported and skipped."""
    queries = []
    for number, line in enumerate(raw.decode("utf-8").splitlines(), start=1):
        if not line.strip():
            continue
        if limit is not None and len(queries) >= limit:
            break
        try:
            value = json.loads(line)
        except json.JSONDecodeError as exc:
            sys.stderr.write(f"query line {number}: skipped malformed JSON: {exc}\n")
            continue
        if not isinstance(value, dict):
            sys.stderr.write(f"query line {number}: skipped non-object JSON\n")
            continue
        queries.append(value)
    return queries


def selected_sets(queries: list[dict]) -> list[str]:
    """Return the sorted set names encoded in the qids."""
    names = set()
    for query in queries:
        qid = str(query.get("qid", ""))
        parts = qid.split("-")
        if len(parts) >= 3 and parts[0] == "Q":
            names.add(parts[1])
    return sorted(names)


def manifest_record(
    oracle: str,
    version: str,
    profiles: list[str],
    raw: bytes,
    sets: list[str],
    tz_version: str,
    elapsed_ms: int,
    script_bytes: bytes,
    requirements_bytes: bytes,
) -> dict:
    """Build the first-line manifest for one answer stream."""
    return {
        "kind": "manifest",
        "oracle": oracle,
        "version": version,
        "runtime": f"CPython {sys.version.split()[0]}",
        "oracle_tzdata": tz_version,
        "script": "oracles/python/run.py",
        "script_sha256": hashlib.sha256(script_bytes).hexdigest(),
        "requirements_sha256": hashlib.sha256(requirements_bytes).hexdigest(),
        "queries_sha256": hashlib.sha256(raw).hexdigest(),
        "sets": sets,
        "profiles": profiles,
        "generated_utc": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "elapsed_ms": elapsed_ms,
    }


def run_answers(oracle: str, queries: list[dict], tz_version: str) -> list[str]:
    """Return one oracle's serialized answer lines in query order."""
    lines = []
    for query in queries:
        if oracle == CRONSIM_ID:
            records = [cronsim_answer(query, tz_version)]
        else:
            records = [
                croniter_answer(query, profile, tz_version) for profile in CRONITER_PROFILES
            ]
        for record in records:
            lines.append(json.dumps(record, ensure_ascii=True, separators=(",", ":")))
    return lines


def self_test(tz_version: str) -> int:
    """Check the pinned oracle behaviours the harness relies on; return the check count."""
    checks = 0

    def check(condition: bool, label: str) -> None:
        nonlocal checks
        checks += 1
        if not condition:
            fail(f"oracle self-test failed: {label}")

    def query(**fields: object) -> dict:
        base = {
            "qid": "Q-vixie-000001",
            "dialect": "vixie",
            "runtime": "cronie",
            "expr": "0 0 * * *",
            "zone": "UTC",
            "op": "next",
        }
        base.update(fields)
        return base

    demo = "2026-12-18T18:00:00Z"
    both = query(expr="0 0 */2 * 1", **{"from": demo}, n=1)
    check(
        cronsim_answer(both, tz_version)["result"] == ["2026-12-21T00:00:00Z"],
        "cronsim reads a leading-star DOM as AND",
    )
    check(
        croniter_answer(both, CRONITER_PROFILES[0], tz_version)["result"]
        == ["2026-12-21T00:00:00Z"],
        "croniter cron_bug=1 reads a leading-star DOM as AND",
    )
    check(
        croniter_answer(both, CRONITER_PROFILES[1], tz_version)["result"]
        == ["2026-12-19T00:00:00Z"],
        "croniter cron_bug=0 reads the DOM/DOW pair as OR",
    )
    gap = query(
        expr="30 2 * * *",
        zone="America/New_York",
        **{"from": "2027-03-13T00:00:00Z"},
        n=3,
    )
    check(
        cronsim_answer(gap, tz_version)["result"]
        == [
            "2027-03-13T07:30:00Z",
            "2027-03-14T07:00:00Z",
            "2027-03-15T06:30:00Z",
        ],
        "cronsim moves the fixed 02:30 gap job to 03:00 EDT",
    )
    fold = query(
        expr="0 0-23 * * *",
        zone="America/New_York",
        **{"from": "2027-11-07T03:00:00Z"},
        n=5,
    )
    check(
        cronsim_answer(fold, tz_version)["result"]
        == [
            "2027-11-07T04:00:00Z",
            "2027-11-07T05:00:00Z",
            "2027-11-07T07:00:00Z",
            "2027-11-07T08:00:00Z",
            "2027-11-07T09:00:00Z",
        ],
        "cronsim runs a fixed job once in the repeated hour",
    )
    quartz = query(
        expr="30 0 0 * * *",
        dialect="quartz",
        runtime="quartz",
        **{"from": demo},
        n=1,
    )
    check(
        croniter_answer(quartz, CRONITER_PROFILES[1], tz_version)["result"]
        == ["2026-12-19T00:00:30Z"],
        "croniter reads a 6-field Quartz expression seconds-first",
    )
    checked = query(
        expr="0 18 * * *",
        op="match",
        probes=["2026-12-18T18:00:00Z", "2026-12-18T18:00:30Z"],
    )
    check(
        cronsim_answer(checked, tz_version)["result"] == [True, False],
        "cronsim match emulation demands the exact whole second",
    )
    check(
        croniter_answer(checked, CRONITER_PROFILES[0], tz_version)["result"] == [True, True],
        "croniter match uses 60-second precision for 5 fields",
    )
    bad = query(expr="60 * * * *", op="parse")
    check(cronsim_answer(bad, tz_version)["status"] == "parse_error", "cronsim refuses minute 60")
    check(
        croniter_answer(bad, CRONITER_PROFILES[0], tz_version)["status"] == "parse_error",
        "croniter refuses minute 60",
    )
    unknown = query(zone="Nowhere/Nope")
    check(
        cronsim_answer(unknown, tz_version)["status"] == "crashed",
        "cronsim reports an unknown zone as crashed",
    )
    check(
        croniter_answer(unknown, CRONITER_PROFILES[0], tz_version)["status"] == "crashed",
        "croniter reports an unknown zone as crashed",
    )
    print(f"oracle self-test: OK ({checks} checks)")
    return checks


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run the pinned Python cron oracles over MOD-00 query JSONL.",
    )
    parser.add_argument(
        "queries",
        nargs="*",
        help="query JSONL files in canonical order; stdin when omitted",
    )
    parser.add_argument(
        "--oracle",
        action="append",
        choices=[CRONSIM_ID, CRONITER_ID, "cronsim", "croniter"],
        help="oracle id to run (repeatable; default both)",
    )
    parser.add_argument(
        "--limit",
        type=int,
        default=None,
        help="process only the first N queries (the manifest hash still covers all input)",
    )
    parser.add_argument("--stats", action="store_true", help="print per-oracle timings to stderr")
    parser.add_argument("--self-test", action="store_true", help="run the built-in harness checks")
    return parser.parse_args(argv)


def main(argv: list[str]) -> int:
    options = parse_args(argv)
    tz_version = check_versions()
    if options.self_test:
        self_test(tz_version)
        return 0
    raw = read_input(options.queries)
    queries = parse_queries(raw, options.limit)
    oracles = []
    for name in options.oracle or [CRONSIM_ID, CRONITER_ID]:
        mapped = CRONSIM_ID if name in ("cronsim", CRONSIM_ID) else CRONITER_ID
        if mapped not in oracles:
            oracles.append(mapped)
    requirements = Path(__file__).with_name("requirements.txt").read_bytes()
    script = Path(__file__).read_bytes()
    answers = []
    manifests = []
    total_ms = 0
    for oracle in oracles:
        started = time.perf_counter()
        lines = run_answers(oracle, queries, tz_version)
        elapsed_ms = int((time.perf_counter() - started) * 1000)
        total_ms += elapsed_ms
        profiles = (
            [CRONSIM_PROFILE] if oracle == CRONSIM_ID else list(CRONITER_PROFILES)
        )
        version = EXPECTED_VERSIONS["cronsim" if oracle == CRONSIM_ID else "croniter"]
        manifests.append(
            manifest_record(
                oracle,
                version,
                profiles,
                raw,
                selected_sets(queries),
                tz_version,
                elapsed_ms,
                script,
                requirements,
            )
        )
        answers.extend(lines)
        if options.stats:
            sys.stderr.write(
                f"{oracle}: {len(queries)} queries -> {len(lines)} answers in {elapsed_ms} ms\n"
            )
    output = []
    for record in manifests:
        output.append(json.dumps(record, ensure_ascii=True, separators=(",", ":")))
    output.extend(answers)
    # Write bytes so Windows text mode cannot turn the answer file's LF into CRLF.
    sys.stdout.buffer.write(("\n".join(output) + "\n").encode("ascii"))
    sys.stdout.buffer.flush()
    if options.stats:
        sys.stderr.write(
            f"oracle harness: {len(queries)} queries, {len(answers)} answer lines, "
            f"{total_ms} ms total\n"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
