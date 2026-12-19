import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { runInThisContext } from "node:vm";
import * as React from "react";
import { transformWithEsbuild } from "vite";

// Exercise the real panel's handlers without activating any desktop windows.
const filename = fileURLToPath(new URL("../src/Spaces.tsx", import.meta.url));
const { code } = await transformWithEsbuild(readFileSync(filename, "utf8"), filename, {
  format: "cjs", jsx: "automatic",
});
const load = runInThisContext("(function(require,module,exports){" + code + "\n})", { filename });
const require = createRequire(import.meta.url);
const windows = [
  { key: "one", app: "Editor", title: "Budget", minimized: false },
  { key: "two", app: "Browser", title: "Notebook", minimized: true },
  { key: "three", app: "Terminal", title: "Logs", minimized: false },
];

function* elements(node) {
  if (Array.isArray(node)) {
    for (const child of node) yield* elements(child);
  } else if (React.isValidElement(node)) {
    yield node;
    if (typeof node.type === "function") yield* elements(node.type(node.props));
    else yield* elements(node.props.children);
  }
}

async function fixture(mode, { ru = false, overrides = {} } = {}) {
  const calls = [], states = [], refs = [], effects = [];
  let closed = 0, stateIndex = 0, refIndex = 0, tree = [];
  const handlers = {
    list_windows: () => windows,
    list_spaces: () => [],
    save_space: ({ name, keys }) => [{ name, count: keys.length }],
    restore_space: () => ({ restored: 1, total: 2 }),
    remove_space: () => [],
    switch_window: () => {},
    open_mission_control: () => {},
    center_action: () => {},
    ...overrides,
  };
  async function invoke(command, args) {
    calls.push([command, args]);
    return handlers[command](args);
  }
  const hooks = {
    ...React,
    useState(initial) {
      const i = stateIndex++;
      if (!(i in states)) states[i] = initial;
      return [states[i], next => { states[i] = typeof next === "function" ? next(states[i]) : next; }];
    },
    useRef(initial) { return refs[refIndex++] ??= { current: initial }; },
    useEffect(callback) { effects.push(callback); },
  };
  const module = { exports: {} };
  const mocks = { react: hooks, "@tauri-apps/api/core": { invoke } };
  load(id => mocks[id] ?? require(id), module, module.exports);

  function render() {
    stateIndex = refIndex = effects.length = 0;
    let root = module.exports.Spaces({ mode, ru, close: () => { closed++; } });
    while (typeof root.type === "function") root = root.type(root.props);
    tree = [...elements(root)];
  }
  function find(predicate) {
    const element = tree.find(predicate);
    assert.ok(element, "Missing element for " + predicate);
    return element.props;
  }
  async function flush() {
    await new Promise(resolve => setImmediate(resolve));
    render();
  }

  // The effects under test load the initial snapshot and scroll the active row.
  render();
  for (const effect of effects) effect();
  await flush();

  return {
    calls, find, closed: () => closed,
    status: () => find(node => node.props.role === "status").children,
    selected: () => find(node => node.props["aria-selected"] === true).title,
    monograms: () => tree.filter(node => node.props.className === "sp-monogram")
      .map(node => node.props.children),
    enter(value) {
      find(node => node.type === "input" && node.props.type !== "checkbox").onChange({ target: { value } });
      render();
    },
    async key(key, isComposing = false) {
      find(node => node.props.role === "combobox").onKeyDown({
        key, nativeEvent: { isComposing }, preventDefault() {},
      });
      await flush();
    },
    async click(title) {
      const button = find(node => node.type === "button" && node.props.title === title);
      assert.ok(!button.disabled);
      button.onClick();
      await flush();
    },
    async submit() {
      find(node => node.type === "form").onSubmit({ preventDefault() {} });
      await flush();
    },
    uncheck(index) {
      const controls = tree.filter(node => node.props.type === "checkbox");
      assert.equal(controls.length, 2);
      controls[index].props.onChange({ target: { checked: false } });
      render();
    },
  };
}

test("arrows wrap in both directions and Enter activates a minimized window", async () => {
  const panel = await fixture("windows");
  assert.deepEqual(panel.monograms(), ["E", "B", "T"]);
  assert.equal(panel.selected(), "Budget");
  await panel.key("ArrowUp");
  assert.equal(panel.selected(), "Logs");
  await panel.key("ArrowDown");
  assert.equal(panel.selected(), "Budget");
  await panel.key("ArrowDown");
  await panel.key("Enter");
  assert.deepEqual(panel.calls.at(-1), ["switch_window", { key: "two" }]);
  assert.equal(panel.closed(), 1);
});

test("filter matches title and application; empty results and IME input cannot switch", async () => {
  const panel = await fixture("windows");
  panel.enter(" noteBOOK  ");
  assert.equal(panel.selected(), "Notebook");
  await panel.key("Enter", true);
  panel.enter("missing");
  await panel.key("Enter");
  assert.equal(panel.calls.length, 1);
  panel.enter("  eDItOR ");
  await panel.key("Enter");
  assert.deepEqual(panel.calls.at(-1), ["switch_window", { key: "one" }]);
});

test("stale activation keeps the panel open with a localized hint", async () => {
  const panel = await fixture("windows", {
    ru: true, overrides: { switch_window: () => Promise.reject("stale") },
  });
  await panel.click("Budget");
  assert.equal(panel.closed(), 0);
  assert.match(panel.status(), /Обновите/);
});

test("save only visible windows, report partial restoration and confirm removal", async () => {
  const panel = await fixture("spaces");
  panel.enter("  Work ");
  await panel.submit();
  assert.deepEqual(panel.calls.at(-1), ["save_space", { name: "Work", keys: ["one", "three"] }]);
  await panel.click("Restore Work");
  assert.deepEqual(panel.calls.at(-1), ["restore_space", { name: "Work" }]);
  assert.match(panel.status(), /1 of 2/);
  await panel.click("Delete Work");
  assert.ok(!panel.calls.some(([cmd]) => cmd === "remove_space"));
  await panel.click("Confirm deletion");
  assert.deepEqual(panel.calls.at(-1), ["remove_space", { name: "Work" }]);
  assert.equal(panel.closed(), 0);
});

test("manual selection excludes unchecked windows and disables saving with no selection", async () => {
  const panel = await fixture("spaces");
  panel.enter("Code");
  panel.uncheck(0);
  await panel.submit();
  assert.deepEqual(panel.calls.at(-1), ["save_space", { name: "Code", keys: ["three"] }]);
  panel.enter("Other");
  panel.uncheck(1);
  assert.equal(panel.find(node => node.props.type === "submit").disabled, true);
});

test("duplicate name preserves the typed value for correction", async () => {
  const panel = await fixture("spaces", {
    overrides: { save_space: () => Promise.reject("duplicate") },
  });
  panel.enter("Focus");
  await panel.submit();
  assert.match(panel.status(), /already in use/);
  assert.equal(panel.find(node => node.type === "input" && node.props.type !== "checkbox").value, "Focus");
});

test("Task View requests the native action and closes the panel", async () => {
  const panel = await fixture("spaces");
  await panel.click("Task View");
  assert.deepEqual(panel.calls.at(-1), ["center_action", { action: "task-view" }]);
  assert.equal(panel.closed(), 1);
});

for (const mode of ["windows", "spaces"]) {
  test(mode + " opens Mission Control without a path or arguments from the UI", async () => {
    const panel = await fixture(mode);
    await panel.click("Mission Control");
    assert.deepEqual(panel.calls.at(-1), ["open_mission_control", undefined]);
    assert.equal(panel.closed(), 1);
  });
}

test("pending Mission Control keeps the panel until the dispatch finishes and disables duplicates", async () => {
  let release;
  const pending = new Promise(resolve => { release = resolve; });
  const panel = await fixture("windows", { overrides: { open_mission_control: () => pending } });
  await panel.click("Mission Control");
  assert.equal(panel.closed(), 0);
  for (const title of ["Mission Control", "Task View", "Refresh list"]) {
    assert.equal(panel.find(node => node.props.title === title).disabled, true);
  }
  release();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(panel.closed(), 1);
});

test("Mission Control launch errors keep Task View usable", async () => {
  const panel = await fixture("spaces", {
    ru: true, overrides: { open_mission_control: () => Promise.reject("mission") },
  });
  await panel.click("Mission Control");
  assert.equal(panel.closed(), 0);
  assert.match(panel.status(), /Mission Control/);
  await panel.click("Представление задач");
  assert.deepEqual(panel.calls.at(-1), ["center_action", { action: "task-view" }]);
  assert.equal(panel.closed(), 1);
});
