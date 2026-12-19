import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { transformWithEsbuild } from "vite";

const filename = fileURLToPath(new URL("../src/NotificationCenter.tsx", import.meta.url));
const { code } = await transformWithEsbuild(readFileSync(filename, "utf8"), filename, {
  format: "cjs", jsx: "automatic",
});
const module = { exports: {} };
new Function("require", "module", "exports", code)(createRequire(filename), module, module.exports);
const { monthGrid, widgetSettings, alertEvents, NotificationCenter } = module.exports;

test("calendar dates start on Monday and cover leap months and year changes", () => {
  const leap = monthGrid(new Date(2024, 1, 21));
  assert.deepEqual(leap.slice(0, 5), [null, null, null, 1, 2]);
  assert.equal(leap.filter(Boolean).length, 29);
  assert.equal(monthGrid(new Date(2024, 0, 1))[0], 1);
  assert.equal(monthGrid(new Date(2024, -1, 1))[34], 31);
  assert.equal(monthGrid(new Date(2026, 2, 1))[36], 31);
});

test("only known widget switches are restored, never notification content", () => {
  const defaults = { calendar: true, clock: true, system: true, utc: false };
  for (const raw of [null, "null", "{}", "bad", "[]", '{"clock":"false"}']) {
    assert.deepEqual(widgetSettings(raw), defaults);
  }
  assert.deepEqual(widgetSettings('{"system":false,"utc":true,"title":"private"}'),
    { ...defaults, system: false, utc: true });
});

const quiet = { cpu: 2, ram: 42, battery: 84, plugins: [], down: "0", up: "0" };
test("live alerts reflect only real active conditions and preserve their start time", () => {
  const unknown = { ...quiet, cpu: null, ram: null, battery: null };
  assert.deepEqual(alertEvents(unknown, [], 1), []);
  const hot = { ...quiet, cpu: 95, ram: 91, battery: 10 };
  const raised = alertEvents(hot, [], 2);
  assert.deepEqual(raised.map(event => event.id).sort(), ["battery", "cpu", "ram"]);
  const sustained = alertEvents({ ...hot, cpu: 96, battery: 30 }, raised, 3);
  assert.equal(sustained.length, 2);
  assert.ok(sustained.every(event => event.at === 2));
  assert.equal(sustained.find(event => event.id === "cpu").value, 96);
  assert.deepEqual(alertEvents(quiet, sustained, 4), []);
  assert.ok(alertEvents(hot, [], 5).every(event => event.at === 5));
});

test("plugin alerts track count changes without treating ticking UTC as a new event", () => {
  const active = { ...quiet, plugins: ["UTC 22:41"] };
  assert.deepEqual(alertEvents(active, [], 10), []);
  const first = alertEvents(active, [], 11, 0);
  assert.deepEqual(first, [{ id: "plugins", at: 11, value: 1 }]);
  const tick = { ...active, plugins: ["UTC 22:42"] };
  assert.deepEqual(alertEvents(tick, first, 12, 1), first);
  assert.deepEqual(alertEvents(quiet, first, 13, 1), [{ id: "plugins", at: 13, value: 0 }]);
});

test("network alerts distinguish disconnected, local-only and airplane mode from online", () => {
  for (const network of ["offline", "local", "airplane"]) {
    const lost = alertEvents({ ...quiet, network }, [], 1);
    assert.deepEqual(lost.map(event => event.id), [network]);
    assert.deepEqual(alertEvents({ ...quiet, network: "Wi-Fi" }, lost, 2), []);
  }
});

test("notification center renders localized, operable widgets before native data arrives", () => {
  const html = ru => renderToStaticMarkup(createElement(NotificationCenter, { ru, close() {} }));
  const russian = html(true);
  for (const label of ["Уведомления Windows", "Предыдущий месяц", "Сегодня", "Следующий месяц", "UTC", "Изменить"]) {
    assert.ok(russian.includes(label), label);
  }
  assert.equal(russian.match(/aria-current="date"/g)?.length, 1);
  assert.match(html(false), /Windows notifications/);
  assert.match(html(false), /Next month/);
});
