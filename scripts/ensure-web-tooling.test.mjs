import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { ensureWebTooling } from "./ensure-web-tooling.mjs";

const VITEST = "node_modules/vitest/vitest.mjs";
const TSC = "node_modules/typescript/bin/tsc";

function rootWith(files) {
  const root = mkdtempSync(join(tmpdir(), "molfar-web-tooling-"));
  for (const file of files) {
    const path = join(root, file);
    mkdirSync(join(path, ".."), { recursive: true });
    writeFileSync(path, "");
  }
  return root;
}

describe("ensureWebTooling", () => {
  it("installs devDependencies from the lockfile when a launcher is missing", () => {
    const root = rootWith([VITEST]);
    const calls = [];
    try {
      const status = ensureWebTooling(
        root,
        { NODE_ENV: "production", npm_lifecycle_event: "check:web", PATH: "/usr/bin" },
        (command, args, options) => {
          calls.push({ command, args, cwd: options.cwd, env: options.env });
          return { status: 0 };
        },
      );

      expect(status).toBe(0);
      expect(calls).toEqual([
        {
          command: "npm",
          args: ["ci", "--include=dev", "--no-audit", "--no-fund"],
          cwd: root,
          env: { PATH: "/usr/bin" },
        },
      ]);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("does not install when vitest and tsc are already on disk", () => {
    const root = rootWith([VITEST, TSC]);
    try {
      const status = ensureWebTooling(root, { NODE_ENV: "production" }, () => {
        throw new Error("npm ci must not run");
      });
      expect(status).toBe(0);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("returns the installer's exit status when the lockfile install fails", () => {
    const root = rootWith([]);
    try {
      expect(ensureWebTooling(root, {}, () => ({ status: 3 }))).toBe(3);
      expect(
        ensureWebTooling(root, {}, () => ({ status: null, error: new Error("spawn npm ENOENT") })),
      ).toBe(1);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
});

describe("check:web", () => {
  it("launches vitest and tsc with node so a missing shell link cannot skip them", () => {
    const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
    const script = pkg.scripts["check:web"];

    expect(script.startsWith("node scripts/ensure-web-tooling.mjs && ")).toBe(true);
    expect(script).toContain("node node_modules/vitest/vitest.mjs run");
    expect(script).toContain("node node_modules/typescript/bin/tsc --noEmit");
    expect(script).not.toMatch(/(^|&& )vitest(?: |$)/);
    expect(script).not.toMatch(/(^|&& )tsc(?: |$)/);
  });
});
