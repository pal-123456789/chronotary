#!/usr/bin/env node
// Node foreign-oracle harness: cron-parser 5.10.7 and croner 11.0.1.
//
// Reads MOD-00 section 8.3 query JSONL from stdin or from the file paths given
// as arguments and writes answer JSONL: one manifest line per selected oracle,
// then one answer line per query and oracle. It never writes files, never makes
// network calls and never reads the clock for an answer; the only clock use is
// the manifest's generated_utc stamp. A bad query becomes a status record and
// never aborts the run. The pinned package versions are checked exactly.

import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { CronExpressionParser } from 'cron-parser';
import { Cron } from 'croner';

const CRON_PARSER_ID = 'cron-parser-5.10.7';
const CRONER_ID = 'croner-11.0.1';
const CRON_PARSER_PROFILE = 'cronparser';
const CRONER_PROFILE = 'cronerjs:domAndDow=0';
const EXPECTED_VERSIONS = {
  'cron-parser': '5.10.7',
  'croner': '11.0.1',
};
const DEFAULT_ANCHOR = '2026-12-18T18:00:00Z';
const SCRIPT_RELATIVE = 'oracles/node/run.mjs';

function fail(message) {
  process.stderr.write(`${message.replace(/\n+$/, '')}\n`);
  process.exit(2);
}

function packageVersion(name) {
  try {
    const require = createRequire(import.meta.url);
    return require(`${name}/package.json`).version;
  } catch (error) {
    fail(`missing Node oracle package ${name}: ${error.message}`);
  }
}

function checkVersions() {
  for (const [name, wanted] of Object.entries(EXPECTED_VERSIONS)) {
    const have = packageVersion(name);
    if (have !== wanted) {
      fail(
        `oracle version mismatch: ${name}@${have}, need @${wanted}. ` +
          'Run `npm ci --ignore-scripts --cache D:\\co26\\cache\\npm` in oracles/node.',
      );
    }
  }
  return process.versions.tz ?? 'unknown';
}

function asciiTruncate(text) {
  let out = '';
  for (const character of text) {
    const code = character.codePointAt(0);
    if (code >= 0x20 && code <= 0x7e) {
      out += character;
    } else if (code <= 0xffff) {
      out += `\\u${code.toString(16).padStart(4, '0')}`;
    } else {
      const high = Math.floor((code - 0x10000) / 0x400) + 0xd800;
      const low = ((code - 0x10000) % 0x400) + 0xdc00;
      out += `\\u${high.toString(16).padStart(4, '0')}\\u${low.toString(16).padStart(4, '0')}`;
    }
  }
  return out.slice(0, 200);
}

function errorText(error) {
  const name = error?.name ?? 'Error';
  const message = error?.message ?? String(error);
  return asciiTruncate(`${name}: ${message}`);
}

function parseInstant(text) {
  const value = new Date(text);
  if (Number.isNaN(value.getTime())) {
    throw new RangeError(`invalid instant ${text}`);
  }
  return value;
}

function utcZ(date) {
  const seconds = Math.floor(date.getTime() / 1000) * 1000;
  return new Date(seconds).toISOString().replace(/\.\d{3}Z$/, 'Z');
}

function localParts(date, zone) {
  const format = new Intl.DateTimeFormat('en-CA', {
    timeZone: zone,
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hourCycle: 'h23',
  });
  const parts = {};
  for (const part of format.formatToParts(date)) {
    if (part.type !== 'literal') {
      parts[part.type] = part.value;
    }
  }
  return parts;
}

function offsetText(date, zone) {
  const format = new Intl.DateTimeFormat('en-US', {
    timeZone: zone,
    timeZoneName: 'longOffset',
  });
  const name =
    format.formatToParts(date).find((part) => part.type === 'timeZoneName')?.value ?? 'GMT';
  if (name === 'GMT' || name === 'UTC') {
    return '+00:00';
  }
  const match = /^GMT([+-])(\d{2}):(\d{2})(?::\d{2})?$/.exec(name);
  return match ? `${match[1]}${match[2]}:${match[3]}` : '+00:00';
}

function localIso(date, zone) {
  const parts = localParts(date, zone);
  return (
    `${parts.year}-${parts.month}-${parts.day}` +
    `T${parts.hour}:${parts.minute}:${parts.second}${offsetText(date, zone)}`
  );
}

function isValidZone(zone) {
  try {
    new Intl.DateTimeFormat('en-US', { timeZone: zone });
    return true;
  } catch {
    return false;
  }
}

function answerRecord(qid, oracle, profile, status, result, local, err, tzVersion) {
  return {
    qid,
    oracle,
    profile,
    status,
    result,
    local,
    err,
    oracle_tzdata: tzVersion,
  };
}

function parseErrorAnswer(qid, oracle, profile, error, tzVersion) {
  return answerRecord(qid, oracle, profile, 'parse_error', [], [], errorText(error), tzVersion);
}

function crashedAnswer(qid, oracle, profile, error, tzVersion) {
  return answerRecord(qid, oracle, profile, 'crashed', [], [], errorText(error), tzVersion);
}

function cronParserAnswer(query, tzVersion) {
  const qid = String(query.qid ?? '');
  const zone = String(query.zone ?? '');
  if (!isValidZone(zone)) {
    return crashedAnswer(
      qid,
      CRON_PARSER_ID,
      CRON_PARSER_PROFILE,
      new RangeError(`unknown time zone ${zone}`),
      tzVersion,
    );
  }
  let iterator;
  try {
    const expr = String(query.expr ?? '');
    const op = query.op;
    if (op === 'parse') {
      CronExpressionParser.parse(expr, {
        currentDate: parseInstant(DEFAULT_ANCHOR),
        tz: zone,
      });
      return answerRecord(qid, CRON_PARSER_ID, CRON_PARSER_PROFILE, 'ok', [], [], null, tzVersion);
    }
    if (op === 'next' || op === 'prev') {
      const from = parseInstant(String(query.from ?? DEFAULT_ANCHOR));
      iterator = CronExpressionParser.parse(expr, { currentDate: from, tz: zone });
      const count = Number(query.n ?? 0);
      const result = [];
      const local = [];
      let status = 'ok';
      for (let index = 0; index < count; index += 1) {
        let value;
        try {
          value = op === 'next' ? iterator.next() : iterator.prev();
        } catch (error) {
          const message = String(error?.message ?? error);
          if (message.includes('loop limit exceeded') || message.includes('time span')) {
            status = 'no_result';
            break;
          }
          return crashedAnswer(qid, CRON_PARSER_ID, CRON_PARSER_PROFILE, error, tzVersion);
        }
        if (value === null || value === undefined) {
          status = 'no_result';
          break;
        }
        const instant = new Date(value.getTime());
        result.push(utcZ(instant));
        local.push(localIso(instant, zone));
      }
      return answerRecord(
        qid,
        CRON_PARSER_ID,
        CRON_PARSER_PROFILE,
        status,
        result,
        local,
        null,
        tzVersion,
      );
    }
    if (op === 'match') {
      iterator = CronExpressionParser.parse(expr, {
        currentDate: parseInstant(DEFAULT_ANCHOR),
        tz: zone,
      });
      const result = (query.probes ?? []).map((probe) =>
        Boolean(iterator.includesDate(parseInstant(String(probe)))),
      );
      return answerRecord(qid, CRON_PARSER_ID, CRON_PARSER_PROFILE, 'ok', result, [], null, tzVersion);
    }
    return parseErrorAnswer(
      qid,
      CRON_PARSER_ID,
      CRON_PARSER_PROFILE,
      new RangeError(`unknown op ${op}`),
      tzVersion,
    );
  } catch (error) {
    return parseErrorAnswer(qid, CRON_PARSER_ID, CRON_PARSER_PROFILE, error, tzVersion);
  }
}

function cronerAnswer(query, tzVersion) {
  const qid = String(query.qid ?? '');
  const zone = String(query.zone ?? '');
  if (!isValidZone(zone)) {
    return crashedAnswer(
      qid,
      CRONER_ID,
      CRONER_PROFILE,
      new RangeError(`unknown time zone ${zone}`),
      tzVersion,
    );
  }
  const expr = String(query.expr ?? '');
  const options = {
    timezone: zone,
    paused: true,
    mode: 'auto',
    domAndDow: false,
    alternativeWeekdays: false,
    fixedTimeRule: 'single-value',
  };
  let cron;
  try {
    cron = new Cron(expr, options);
  } catch (error) {
    return parseErrorAnswer(qid, CRONER_ID, CRONER_PROFILE, error, tzVersion);
  }
  try {
    const op = query.op;
    if (op === 'parse') {
      return answerRecord(qid, CRONER_ID, CRONER_PROFILE, 'ok', [], [], null, tzVersion);
    }
    if (op === 'next' || op === 'prev') {
      const count = Number(query.n ?? 0);
      const from = parseInstant(String(query.from ?? DEFAULT_ANCHOR));
      const dates =
        op === 'next' ? cron.nextRuns(count, from) : cron.previousRuns(count, from);
      const result = dates.map((date) => utcZ(date));
      const local = dates.map((date) => localIso(date, zone));
      const status = dates.length < count ? 'no_result' : 'ok';
      return answerRecord(qid, CRONER_ID, CRONER_PROFILE, status, result, local, null, tzVersion);
    }
    if (op === 'match') {
      const result = (query.probes ?? []).map((probe) =>
        Boolean(cron.match(parseInstant(String(probe)))),
      );
      return answerRecord(qid, CRONER_ID, CRONER_PROFILE, 'ok', result, [], null, tzVersion);
    }
    return parseErrorAnswer(
      qid,
      CRONER_ID,
      CRONER_PROFILE,
      new RangeError(`unknown op ${op}`),
      tzVersion,
    );
  } catch (error) {
    return crashedAnswer(qid, CRONER_ID, CRONER_PROFILE, error, tzVersion);
  }
}

function sha256(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

function readInput(paths) {
  if (paths.length === 0) {
    return readFileSync(0);
  }
  return Buffer.concat(paths.map((name) => readFileSync(name)));
}

function parseQueries(raw, limit) {
  const queries = [];
  const lines = raw.toString('utf8').split(/\r?\n/);
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index];
    if (line.trim() === '') {
      continue;
    }
    if (limit !== null && queries.length >= limit) {
      break;
    }
    try {
      const value = JSON.parse(line);
      if (value === null || typeof value !== 'object' || Array.isArray(value)) {
        process.stderr.write(`query line ${index + 1}: skipped non-object JSON\n`);
        continue;
      }
      queries.push(value);
    } catch (error) {
      process.stderr.write(`query line ${index + 1}: skipped malformed JSON: ${error.message}\n`);
    }
  }
  return queries;
}

function selectedSets(queries) {
  const names = new Set();
  for (const query of queries) {
    const qid = String(query.qid ?? '');
    const parts = qid.split('-');
    if (parts.length >= 3 && parts[0] === 'Q') {
      names.add(parts[1]);
    }
  }
  return [...names].sort();
}

function manifestRecord(oracle, version, profiles, raw, sets, tzVersion, elapsedMs, script, lock) {
  const now = new Date();
  return {
    kind: 'manifest',
    oracle,
    version,
    runtime: `Node ${process.version} ICU ${process.versions.icu}`,
    oracle_tzdata: tzVersion,
    script: SCRIPT_RELATIVE,
    script_sha256: sha256(script),
    package_lock_sha256: sha256(lock),
    queries_sha256: sha256(raw),
    sets,
    profiles,
    generated_utc: now.toISOString().replace(/\.\d{3}Z$/, 'Z'),
    elapsed_ms: elapsedMs,
  };
}

function runAnswers(oracle, queries, tzVersion) {
  const lines = [];
  for (const query of queries) {
    const record =
      oracle === CRON_PARSER_ID ? cronParserAnswer(query, tzVersion) : cronerAnswer(query, tzVersion);
    lines.push(JSON.stringify(record));
  }
  return lines;
}

function parseArgs(argv) {
  const options = { queries: [], oracles: [], limit: null, stats: false, selfTest: false };
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === '--oracle') {
      const value = argv[index + 1];
      if (!value) {
        fail('missing value for --oracle');
      }
      options.oracles.push(value);
      index += 1;
    } else if (arg.startsWith('--oracle=')) {
      options.oracles.push(arg.slice('--oracle='.length));
    } else if (arg === '--limit') {
      const value = argv[index + 1];
      if (!value || Number.isNaN(Number.parseInt(value, 10))) {
        fail('missing or invalid value for --limit');
      }
      options.limit = Number.parseInt(value, 10);
      index += 1;
    } else if (arg.startsWith('--limit=')) {
      options.limit = Number.parseInt(arg.slice('--limit='.length), 10);
    } else if (arg === '--stats') {
      options.stats = true;
    } else if (arg === '--self-test') {
      options.selfTest = true;
    } else if (arg.startsWith('--')) {
      fail(`unknown argument ${arg}`);
    } else {
      options.queries.push(arg);
    }
  }
  return options;
}

function selfTest(tzVersion) {
  let checks = 0;
  const check = (condition, label) => {
    checks += 1;
    if (!condition) {
      fail(`oracle self-test failed: ${label}`);
    }
  };
  const query = (fields) => ({
    qid: 'Q-vixie-000001',
    dialect: 'vixie',
    runtime: 'cronie',
    expr: '0 0 * * *',
    zone: 'UTC',
    op: 'next',
    ...fields,
  });
  const resultOf = (answer) => answer.result;
  const demo = DEFAULT_ANCHOR;
  const oddMonday = query({ expr: '0 0 */2 * 1', from: demo, n: 1 });
  check(
    resultOf(cronParserAnswer(oddMonday, tzVersion))[0] === '2026-12-19T00:00:00Z',
    'cron-parser reads a leading-star DOM and DOW as OR',
  );
  check(
    resultOf(cronerAnswer(oddMonday, tzVersion))[0] === '2026-12-19T00:00:00Z',
    'croner domAndDow=false reads a leading-star DOM and DOW as OR',
  );
  const cronerStar = query({ expr: '0 0 */2 * 1', zone: 'America/New_York', from: demo, n: 1 });
  check(
    resultOf(cronParserAnswer(cronerStar, tzVersion))[0] === '2026-12-19T05:00:00Z',
    'cron-parser resolves a New York firing to its UTC instant',
  );
  const gap = query({ expr: '30 2 * * *', zone: 'America/New_York', from: '2027-03-13T00:00:00Z', n: 3 });
  check(
    resultOf(cronParserAnswer(gap, tzVersion))[1] === '2027-03-14T07:30:00Z',
    'cron-parser shifts a gap job by the gap length (02:30 to 03:30)',
  );
  check(
    resultOf(cronerAnswer(gap, tzVersion))[1] === '2027-03-14T07:00:00Z',
    'croner moves a gap job to the first valid second after the gap',
  );
  const fold = query({ expr: '0 * * * *', zone: 'America/New_York', from: '2027-11-07T03:00:00Z', n: 5 });
  check(
    resultOf(cronParserAnswer(fold, tzVersion)).includes('2027-11-07T06:00:00Z'),
    'cron-parser runs a wildcard job on both passes of the fold',
  );
  check(
    resultOf(cronerAnswer(fold, tzVersion)).includes('2027-11-07T06:00:00Z'),
    'croner runs a wildcard job on both passes of the fold',
  );
  const fixed = query({ expr: '0 0-23 * * *', zone: 'America/New_York', from: '2027-11-07T03:00:00Z', n: 5 });
  check(
    resultOf(cronParserAnswer(fixed, tzVersion)).includes('2027-11-07T06:00:00Z'),
    'cron-parser treats an all-24-hours list as a wildcard job in the fold',
  );
  check(
    resultOf(cronerAnswer(fixed, tzVersion)).includes('2027-11-07T06:00:00Z'),
    'croner treats an hour list as an interval job in the fold',
  );
  const midnight = query({ expr: '0 * * * *', from: '2026-01-01T00:00:00Z', n: 1 });
  check(
    resultOf(cronParserAnswer(midnight, tzVersion))[0] === '2026-01-01T01:00:00Z',
    'cron-parser next excludes the current instant',
  );
  check(
    resultOf(cronerAnswer(midnight, tzVersion))[0] === '2026-01-01T01:00:00Z',
    'croner nextRuns excludes the current instant',
  );
  const previous = query({ expr: '0 * * * *', op: 'prev', from: '2026-01-01T00:00:00Z', n: 1 });
  check(
    resultOf(cronParserAnswer(previous, tzVersion))[0] === '2025-12-31T23:00:00Z',
    'cron-parser prev excludes the current instant',
  );
  check(
    resultOf(cronerAnswer(previous, tzVersion))[0] === '2025-12-31T23:00:00Z',
    'croner previousRuns excludes the current instant',
  );
  const match = query({
    expr: '0 18 * * *',
    op: 'match',
    probes: ['2026-12-18T18:00:00Z', '2026-12-18T18:00:30Z'],
  });
  check(
    JSON.stringify(resultOf(cronParserAnswer(match, tzVersion))) === '[true,false]',
    'cron-parser includesDate checks the whole second',
  );
  check(
    JSON.stringify(resultOf(cronerAnswer(match, tzVersion))) === '[true,false]',
    'croner match checks the whole second',
  );
  const bad = query({ expr: '60 * * * *', op: 'parse' });
  check(
    cronParserAnswer(bad, tzVersion).status === 'parse_error',
    'cron-parser refuses minute 60',
  );
  check(cronerAnswer(bad, tzVersion).status === 'parse_error', 'croner refuses minute 60');
  const badZone = query({ zone: 'Nowhere/Nope' });
  check(
    cronParserAnswer(badZone, tzVersion).status === 'crashed',
    'cron-parser reports an unknown zone as crashed',
  );
  check(
    cronerAnswer(badZone, tzVersion).status === 'crashed',
    'croner reports an unknown zone as crashed',
  );
  const six = query({ expr: '30 0 0 * * *', from: demo, n: 1 });
  check(
    resultOf(cronParserAnswer(six, tzVersion))[0] === '2026-12-19T00:00:30Z',
    'cron-parser reads a six-field expression seconds-first',
  );
  check(
    resultOf(cronerAnswer(six, tzVersion))[0] === '2026-12-19T00:00:30Z',
    'croner reads a six-field expression seconds-first',
  );
  const minutely = query({ expr: '@minutely', op: 'parse' });
  check(
    cronParserAnswer(minutely, tzVersion).status === 'ok',
    'cron-parser accepts the non-standard @minutely macro',
  );
  check(
    cronerAnswer(minutely, tzVersion).status === 'parse_error',
    'croner refuses the non-standard @minutely macro',
  );
  const duplicate = query({ expr: '0 0 1 * *,1', from: demo, n: 1 });
  check(
    cronParserAnswer(duplicate, tzVersion).status === 'parse_error',
    'cron-parser refuses a duplicate DOW list value',
  );
  check(
    resultOf(cronerAnswer(duplicate, tzVersion))[0] === '2026-12-19T00:00:00Z',
    'croner reads a non-exact DOW star as OR',
  );
  const quartzYear = query({ expr: '0 0 12 L * ? 2027', from: demo, n: 1 });
  check(
    resultOf(cronerAnswer(quartzYear, tzVersion))[0] === '2027-01-31T12:00:00Z',
    'croner reads the seven-field year form',
  );
  check(
    cronParserAnswer(quartzYear, tzVersion).status === 'parse_error',
    'cron-parser refuses the seven-field year form',
  );
  const weekday = query({ expr: '0 0 12 15W * ?', op: 'parse' });
  check(
    cronParserAnswer(weekday, tzVersion).status === 'parse_error',
    'cron-parser refuses the W modifier',
  );
  check(cronerAnswer(weekday, tzVersion).status === 'ok', 'croner accepts the W modifier');
  console.log(`oracle self-test: OK (${checks} checks)`);
  return checks;
}

function main(argv) {
  const options = parseArgs(argv);
  const tzVersion = checkVersions();
  if (options.selfTest) {
    selfTest(tzVersion);
    return 0;
  }
  const raw = readInput(options.queries);
  const queries = parseQueries(raw, options.limit);
  const oracles = [];
  for (const name of options.oracles.length > 0
    ? options.oracles
    : [CRON_PARSER_ID, CRONER_ID]) {
    const mapped =
      name === 'cronparser' || name === CRON_PARSER_ID
        ? CRON_PARSER_ID
        : name === 'croner' || name === 'cronerjs' || name === CRONER_ID
          ? CRONER_ID
          : null;
    if (mapped === null) {
      fail(`unknown oracle ${name}; use ${CRON_PARSER_ID} or ${CRONER_ID}`);
    }
    if (!oracles.includes(mapped)) {
      oracles.push(mapped);
    }
  }
  const script = readFileSync(realpathSync(fileURLToPath(import.meta.url)));
  const lock = readFileSync(new URL('./package-lock.json', import.meta.url));
  const sets = selectedSets(queries);
  const output = [];
  const answers = [];
  const manifests = [];
  let totalMs = 0;
  for (const oracle of oracles) {
    const started = Date.now();
    const lines = runAnswers(oracle, queries, tzVersion);
    const elapsedMs = Date.now() - started;
    totalMs += elapsedMs;
    const profiles = [oracle === CRON_PARSER_ID ? CRON_PARSER_PROFILE : CRONER_PROFILE];
    const version = oracle === CRON_PARSER_ID ? EXPECTED_VERSIONS['cron-parser'] : EXPECTED_VERSIONS.croner;
    manifests.push(
      manifestRecord(oracle, version, profiles, raw, sets, tzVersion, elapsedMs, script, lock),
    );
    answers.push(...lines);
    if (options.stats) {
      process.stderr.write(
        `${oracle}: ${queries.length} queries -> ${lines.length} answers in ${elapsedMs} ms\n`,
      );
    }
  }
  for (const record of manifests) {
    output.push(JSON.stringify(record));
  }
  output.push(...answers);
  // Write the bytes directly so Windows cannot turn the answer file's LF into CRLF.
  process.stdout.write(`${output.join('\n')}\n`);
  if (options.stats) {
    process.stderr.write(
      `oracle harness: ${queries.length} queries, ${answers.length} answer lines, ${totalMs} ms total\n`,
    );
  }
  return 0;
}

process.exitCode = main(process.argv.slice(2));
