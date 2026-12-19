# Trap repository

Seeded schedules for the Chronotary scanner demo.  The file is Markdown, so
the crontab line below is not classified or scanned:

```
0 7 * * * /bin/job
```

| Retired tier | Findings | Errors | Warnings | Notes |
|---|---:|---:|---:|---:|
| P0 rules only | 16 | 6 | 7 | 3 |
| P0 + P1 rules | 22 | 6 | 10 | 6 |
| P0 + P1 rules, CP029 cut | 21 | 6 | 10 | 5 |
