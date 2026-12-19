// Publish once. The Dock only reads the resulting JSON, never this script.
import { randomUUID } from "node:crypto";
import { closeSync, lstatSync, mkdirSync, openSync, renameSync, rmSync, statfsSync, writeFileSync } from "node:fs";
import { isAbsolute, join } from "node:path";

const lifetimeSeconds = 120;

function pluginDirectory(root) {
  if (!root || !isAbsolute(root) || (process.platform === "win32" && !/^[a-z]:[\\/]/i.test(root))) {
    throw new Error("Set APPDATA to an absolute local path.");
  }
  const parent = join(root, "Muelle");
  const directory = join(parent, "plugins");
  for (const path of [parent, directory]) {
    if (!lstatSync(path, { throwIfNoEntry: false })) mkdirSync(path);
    if (!lstatSync(path).isDirectory()) throw new Error("Expected a regular directory.");
  }
  return directory;
}

function publish(directory) {
  const { bavail, bsize } = statfsSync(directory);
  const status = {
    version: 1,
    label: "Free",
    value: `${(bavail * bsize / 1024 ** 3).toFixed(1)} GiB`,
    expiresAt: Math.floor(Date.now() / 1000) + lifetimeSeconds,
  };
  // Keep the staging file on the same volume and out of the *.json scan.
  const temporary = join(directory, `free-space-${randomUUID()}.tmp`);
  const fd = openSync(temporary, "wx");
  try {
    try {
      writeFileSync(fd, JSON.stringify(status));
    } finally {
      closeSync(fd);
    }
    renameSync(temporary, join(directory, "free-space.json"));
  } catch (error) {
    rmSync(temporary, { force: true });
    throw error;
  }
}

try {
  publish(pluginDirectory(process.env.APPDATA));
} catch (error) {
  console.error("Cannot publish free space.", error.code ?? error.message);
  process.exitCode = 1;
}
