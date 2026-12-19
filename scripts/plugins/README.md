# Menu bar plugins

Publish a clock or a short status by placing one JSON file per plugin in
`%APPDATA%\Muelle\plugins`. Enable plugins in **Settings → Menu bar**.
Muelle reads local data only. It never runs plugin scripts or loads code.
Treat each label and value as public text visible on screen and in recordings.

## Try the examples

Run these commands in PowerShell from the repository root. The first example
installs a UTC clock. Copying fails if `clock.json` already exists.

```powershell
$plugins = Join-Path $env:APPDATA 'Muelle\plugins'
New-Item -ItemType Directory -Force -Path $plugins | Out-Null
[IO.File]::Copy((Resolve-Path .\scripts\plugins\clock.json).Path, (Join-Path $plugins 'clock.json'))
```

The second example uses Node.js 24 or later with no packages. It publishes
free space on the volume holding the plugin directory, then exits. Each run
replaces `free-space.json`. The reading disappears after two minutes.

```powershell
node .\scripts\plugins\free-space.mjs
```

Set `"enabled": false` in a file to hide it, or move it out of the directory.
For a generated file, stop its publisher first. Run the tests without writing
to your real plugin directory with `node --test scripts/plugins/free-space.test.mjs`.

## Local Codex meter

DockTempo can display Codex usage inside the native notch. Select the
interactive notch, Full or Compact style, and enable menu bar plugins.
The meter is off by default. To opt in on this PC, run in PowerShell:

```powershell
$catalog = Join-Path $env:APPDATA 'Muelle\plugins\.catalog'
New-Item -ItemType Directory -Force -Path $catalog | Out-Null
$marker = Join-Path $catalog 'codex-local.on'
Set-Content -LiteralPath $marker -Encoding ascii -Value 'enabled'
```

Set the same file to `disabled` to revoke access. The worker checks this
flag every five seconds while the bar is active. The Minimal style and
turning off plugins also stop the reader.

Every 30 seconds the worker scans the last 192 KiB of up to 16 recent
local session logs under `$CODEX_HOME/sessions` or `~/.codex/sessions`.
It only uses numeric counters and timestamps from `token_count` events.
It ignores stale events older than 24 hours and expired quota windows.
The local meter makes no requests, saves no session content, and does
not use `auth.json`. Its display is visible to anyone sharing your screen.

The ring and percentage show consumption of the first valid quota window.
Hover for its length, time until reset and any secondary window. If only
session counters are available, the label shows tokens with a `tok` suffix.
Without recent data the meter disappears. An active Codex indicator in
the separate AI usage feature takes precedence to avoid duplicates.

## Write a publisher

Use the [v1 schema](plugin.schema.json) in your editor. Keep the schema link
out of the payload because the reader rejects unknown fields. For example,
a CI client can write a status after a build.

```json
{ "version": 1, "label": "Build", "value": "Passed" }
```

- Every file needs version `1` and a label of 1–16 characters. The optional
  boolean `enabled` defaults to true.
- A status needs a `value` of 1–32 characters. Optional `expiresAt` is the
  first Unix second when the reading is stale. Use it for live metrics.
- A clock takes only `utcOffsetMinutes` alongside the common fields. Use an
  integer from −720 through 840. The clock displays 24-hour time at a fixed
  offset with no automatic daylight-saving adjustment.
- Write integers in decimal without fractions or exponents. String limits
  count Unicode scalar values before trimming. Keep text on one line, with
  visible content and no control or directional formatting characters.
- Use a local UTF-8 file of at most 4,096 bytes. Name it with 1–64 ASCII
  letters, digits, underscores or hyphens, beginning with a letter or digit,
  followed by `.json`. Avoid Windows device names and filesystem links.
- Stage updates in a temporary file with a different extension in the same
  folder and rename it over the target as in [free-space.mjs](free-space.mjs).
  The visible bar checks about every five seconds. It considers the first
  64 directory entries. Up to three valid, enabled, unexpired labels can
  appear. The optional [FastLLM plugin](fastllm/README.md) gets the first
  slot when its data is available. The rest follow ASCII filename order.
  Available space can limit what fits on screen.

Open **Appearance → Muelle Ultimate → Plugin catalog** to pause a label or
add a clock. A pause is stored in the separate `.catalog` directory and
survives a producer replacing its JSON file. The menu bar's master switch
can pause all labels. A producer's own `enabled: false` remains in effect
even after a user turns the label back on in the catalog.
