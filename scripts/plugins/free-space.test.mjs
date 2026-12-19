import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("./free-space.mjs", import.meta.url));

function fixture(t) {
  const appData = mkdtempSync(join(tmpdir(), "muelle-plugin-"));
  t.after(() => rmSync(appData, { recursive: true, force: true }));
  const directory = join(appData, "Muelle", "plugins");
  return { appData, directory, file: join(directory, "free-space.json") };
}

function run(appData, cwd = appData) {
  return spawnSync(process.execPath, [script], {
    cwd,
    env: { ...process.env, APPDATA: appData },
    encoding: "utf8",
  });
}

test("publishes a short-lived status without the user's path and replaces it on rerun", (t) => {
  const { appData, directory, file } = fixture(t);
  const started = Math.floor(Date.now() / 1000);
  const first = run(appData);
  assert.equal(first.status, 0, first.stderr);
  const status = JSON.parse(readFileSync(file, "utf8"));
  assert.deepEqual(status, { version: 1, label: "Free", value: status.value, expiresAt: status.expiresAt });
  assert.match(status.value, /^\d+\.\d GiB$/);
  assert.ok(Number.isSafeInteger(status.expiresAt));
  assert.ok(status.expiresAt >= started + 120);
  assert.ok(status.expiresAt <= Math.floor(Date.now() / 1000) + 120);
  writeFileSync(file, "old");
  const second = run(appData);
  assert.equal(second.status, 0, second.stderr);
  assert.equal(JSON.parse(readFileSync(file, "utf8")).version, 1);
  assert.deepEqual(readdirSync(directory), ["free-space.json"]);
});

test("rejects an empty or relative APPDATA instead of writing to the working directory", (t) => {
  const { appData: cwd } = fixture(t);
  for (const appData of ["", "not-absolute"]) {
    const result = run(appData, cwd);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /APPDATA/);
  }
  assert.deepEqual(readdirSync(cwd), []);
});

test("does not publish through a linked plugins directory", (t) => {
  const { appData, directory } = fixture(t);
  const other = join(appData, "other");
  mkdirSync(other);
  mkdirSync(join(appData, "Muelle"));
  symlinkSync(other, directory, process.platform === "win32" ? "junction" : "dir");
  const result = run(appData);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /regular directory/);
  assert.deepEqual(readdirSync(other), []);
});

test("a failed replacement cleans up its own temporary file only", (t) => {
  const { appData, directory, file } = fixture(t);
  mkdirSync(file, { recursive: true });
  writeFileSync(join(directory, "other.json"), "preserve");
  const result = run(appData);
  assert.equal(result.status, 1);
  assert.match(result.stderr, /Cannot publish/);
  assert.deepEqual(readdirSync(directory).sort(), ["free-space.json", "other.json"]);
  assert.equal(readFileSync(join(directory, "other.json"), "utf8"), "preserve");
});
