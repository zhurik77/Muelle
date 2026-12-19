import assert from "node:assert/strict";
import test from "node:test";
import { profilePatch, activeProfile, captureProfile, undoProfile } from "../src/profiles.ts";

const original = Object.freeze({
  iconSize: 64, magnifiedSize: 116, menuBarSystemMonitor: false,
  dockPosition: "right", showStart: true, minimizeOnClick: true, weather: true,
  dockPositionByDisplay: { second: "left" }, search: { enabled: false }, pinned: ["App"],
  language: "ru", autoUpdate: false, shortcutsFolder: "keep", menuBarPlugins: true,
});

for (const name of ["clean", "work"]) {
  test(name + " is one reversible patch, keeping apps, displays and privacy choices", () => {
    const patch = profilePatch(name);
    for (const key of ["pinned", "recent", "groups", "language", "autoUpdate", "checkUpdates",
      "shortcutsFolder", "search", "dockMonitor", "dockPositionByDisplay", "menuBarPlugins",
      "menuBarIconFile", "iconTileColors"]) assert.ok(!(key in patch), key);
    assert.equal(patch.minimizeOnClick, false);
    assert.equal(patch.clickShowsWindows, name === "work");
    assert.equal(patch.ultimate, true);
    assert.equal(patch.menuBarIsland, true);
    assert.equal(patch.menuBarIslandStyle, "notch");
    assert.equal(patch.menuBarIslandPosition, "center");
    assert.equal(patch.menuBarNotifications, true);
    assert.equal(patch.menuBarSystemMonitor, name === "work");
    assert.equal(patch.windowPreviews, name === "work" ? "multiple" : "never");
    assert.equal(patch.menuBarIcon, "macos");
    assert.equal(patch.mascot, false);
    assert.equal(patch.aiUsage, false);
    assert.equal(patch.weather, false);
    assert.equal(patch.appearance, "liquidGlass");
    assert.equal(activeProfile(original), "");
    const applied = { ...original, ...patch };
    assert.equal(activeProfile(applied), name);
    assert.equal(activeProfile({ ...applied, showStart: true }), "");
    const restored = undoProfile(applied, captureProfile(original, name));
    for (const key of Object.keys(restored)) assert.equal(restored[key], original[key]);
    assert.equal(restored.iconSize, 64);
    assert.equal(restored.weather, true);
  });
}

test("undo leaves later customizations and dependent icon sizes intact", () => {
  const saved = captureProfile(original, "work");
  const edited = { ...original, ...profilePatch("work"), dockPosition: "left", magnifiedSize: 60 };
  const undo = undoProfile(edited, saved);
  assert.ok(!("dockPosition" in undo));
  assert.ok(!("magnifiedSize" in undo));
  assert.ok(!("iconSize" in undo));
  assert.equal(undo.minimizeOnClick, true);
  assert.equal(undo.menuBarSystemMonitor, false);
});

test("undo never combines intelligent hiding with a previous auto-hide choice", () => {
  const saved = captureProfile({ ...original, autoHide: true, smartHide: false,
    menuBarAutoHide: true, menuBarSmartHide: false }, "clean");
  const current = { ...original, ...profilePatch("clean"), smartHide: true, menuBarSmartHide: true };
  const restored = { ...current, ...undoProfile(current, saved) };
  assert.equal(restored.autoHide, false);
  assert.equal(restored.menuBarAutoHide, false);
  assert.ok(restored.smartHide && restored.menuBarSmartHide);
});
