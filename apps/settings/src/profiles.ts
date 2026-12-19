import type { Config } from "./config";

export type DesktopProfile = "clean" | "work";

// Only scalar preferences. A patch must never replace application lists,
// per-display overrides, shortcuts, privacy grants or a user's search setup.
const shared = {
  appearance: "liquidGlass", menuBarAppearance: null, menuBarWindowTint: false,
  dockPosition: "bottom", dockEdgeGap: 5, dockWindowGap: 0,
  autoHide: false, smartHide: false, dockDensity: "normal", dockShimmer: false,
  iconTiles: true, iconTileStyle: "light", iconTileScale: 100,
  magnification: true, bounceOnOpen: true, showIndicators: true,
  showStart: false, showTrash: true, showDownloads: true, separatePinned: false,
  genie: true, genieSpeed: "normal", clickShowsWindows: false, minimizeOnClick: false,
  menuBar: true, menuBarAutoHide: false, menuBarSmartHide: false,
  menuBarCircle: true, menuBarCircleMenu: true, menuBarIcon: "macos",
  menuBarDimInactive: true, menuBarClockFormat: "full",
  ultimate: true, menuBarIsland: true, menuBarIslandStyle: "notch",
  menuBarIslandPosition: "center", menuBarNotifications: true,
  menuBarMusic: false, menuBarLocalMusic: false,
  aiUsage: false, mascot: false, dockClock: false, weather: false,
} as const satisfies Partial<Config>;

const profiles = {
  clean: {
    ...shared, iconSize: 52, magnifiedSize: 92, windowPreviews: "never",
    showMinimized: true, showRecents: true, jumpLists: false, menuBarSystemMonitor: false,
  },
  work: {
    ...shared, iconSize: 44, magnifiedSize: 80, windowPreviews: "multiple", clickShowsWindows: true,
    showMinimized: false, showRecents: false, jumpLists: true, menuBarSystemMonitor: true,
  },
} as const satisfies Record<DesktopProfile, Partial<Config>>;

type Key = keyof typeof profiles.clean;
const keys = Object.keys(profiles.clean) as Key[];

export const profilePatch = (name: DesktopProfile) => ({ ...profiles[name] });

export function activeProfile(config: Config): DesktopProfile | "" {
  return (["clean", "work"] as const).find((name) =>
    keys.every((key) => config[key] === profiles[name][key])) ?? "";
}

export interface ProfileSnapshot {
  original: Partial<Pick<Config, Key>>;
  applied: DesktopProfile;
}

// Keep only the affected fields. Switching between presets during the same
// visit should still offer a way back to the original custom setup.
export function captureProfile(config: Config, applied: DesktopProfile): ProfileSnapshot {
  const original = Object.fromEntries(keys
    .filter((key) => config[key] !== undefined)
    .map((key) => [key, config[key]]));
  return { original, applied };
}

export function undoProfile(config: Config, snapshot: ProfileSnapshot): Partial<Config> {
  const applied = profiles[snapshot.applied];
  const unchanged = (key: Key) => config[key] === applied[key];
  // Each pair represents one control in Settings. Restoring one flag
  // alone can activate two mutually exclusive hiding modes at once.
  const pairs: Key[][] = [
    ["iconSize", "magnifiedSize"], ["autoHide", "smartHide"],
    ["menuBarAutoHide", "menuBarSmartHide"],
  ];
  const edited = new Set(pairs.filter((pair) => !pair.every(unchanged)).flat());
  return Object.fromEntries(keys
    .filter((key) => unchanged(key) && snapshot.original[key] !== undefined)
    .filter((key) => !edited.has(key))
    .map((key) => [key, snapshot.original[key]]));
}
