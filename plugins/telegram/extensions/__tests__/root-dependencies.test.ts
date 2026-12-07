import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const ROOT = join(import.meta.dirname, "..", "..", "..", "..");
const SHARED = ["grammy", "@grammyjs/auto-retry"];

function rootDevDependencies(): Record<string, string> {
  const manifest = JSON.parse(
    readFileSync(join(ROOT, "package.json"), "utf8"),
  ) as { devDependencies: Record<string, string> };

  return manifest.devDependencies;
}

function pluginLockVersion(name: string): string | undefined {
  const lock = readFileSync(
    join(ROOT, "plugins", "telegram", "bun.lock"),
    "utf8",
  );
  const entry = new RegExp(`"${name}": \\["${name}@([^"]+)"`).exec(lock);

  return entry?.[1];
}

describe("root dev dependencies › the plugin packages the extensions import", () => {
  it.each(SHARED)(
    "pins %s at the root to the version of the plugin lock",
    (name): void => {
      const locked = pluginLockVersion(name);

      expect(locked).toBeDefined();
      expect(rootDevDependencies()[name]).toBe(locked);
    },
  );
});
