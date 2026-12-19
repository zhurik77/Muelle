# FastLLM for Muelle

Open the plugin catalog in Settings, turn on menu bar plugins and install
**FastLLM**. Disable it in the same catalog to stop reads. The module ships
with Muelle. Its manifest opts in to this provider only. It never loads an
external executable, starts a service, calls the endpoint or opens a sign-in
profile.

## Publish a usage snapshot

Write a UTF-8 JSON object to `%APPDATA%\FastLLM_CDEK\usage.json`. To use
another location, set `FASTLLM_CDEK_CONFIG` to an absolute local path ending
in `usage.json` before launching Muelle. An explicit path takes precedence,
even if the file is absent. Replace the file atomically when possible.

```json
{
  "endpoint": "https://api.example.test/v1",
  "tokens_used": 4200,
  "tokens_limit": 9000
}
```

The menu bar shows **FastLLM api.example.test 4.2k/9k**. Add
`sso_token_expiry_ms` as a Unix timestamp in milliseconds for a remaining
time such as **SSO 45m**. The exporter should publish only the expiry time.
Keep credentials, tokens used for authentication and request content out of
this file.

- Provide at least one of the endpoint, used token count or SSO expiry.
  A limit requires a used count and must be positive. Counts are integers
  from 0 to 999,999,999,999. Compact values round down.
- The endpoint accepts HTTP or HTTPS with an ASCII hostname, localhost
  or IPv4 address. The host appears on screen. Ports, paths, query strings
  and fragments stay hidden. Credentials in the URL are rejected.
  When space runs out, the counts and SSO time take priority.
- The expiry must be within 366 days. Muelle hides an expired session
  and reports it in the catalog.

## Use an existing aggregate counter

When the default usage snapshot is missing and no explicit usage path was
chosen, the plugin can read a gateway's `stats.json`. It uses only the
top-level `total_tokens` integer, for example `{"total_tokens":4200}`.
The result **FastLLM 4.2k tok** is the gateway's cumulative total.
Muelle cannot infer a quota, endpoint or sign-in status from that number.

Specify the absolute local path to `stats.json` in one of these places.

1. The `MUELLE_FASTLLM_STATS` environment variable, read at process launch.
2. A single UTF-8 line in
   `%APPDATA%\Muelle\plugins\.catalog\fastllm-stats-path.txt`.
   Keep this machine-specific file out of source control.

The environment variable takes precedence. A stale, invalid or expired
primary snapshot blocks fallback so that the displayed metric cannot
silently change.

## Troubleshooting and tests

The plugin accepts regular local files up to 64 KiB. Windows junctions,
symbolic links, UNC paths and relative paths are refused. The catalog
reports missing data, invalid input, a snapshot over 24 hours old or an
expired session. Check the producer and the system clock if a new file
appears stale. An absent value never becomes a synthetic zero.

Run `cargo test -p muelle-config plugins::fastllm::` from the repository
root. The file tests create temporary snapshots and a private path file
under the system temporary directory. They leave the installed plugin and
your own data untouched.
