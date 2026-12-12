import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { ensureWebTooling, npmCli } from "./ensure-web-tooling.mjs";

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

function nodeLayout(kind) {
  const root = mkdtempSync(join(tmpdir(), "molfar-npm-cli-"));
  const node = join(root, kind === "windows" ? "node.exe" : "bin/node");
  const cli =
    kind === "windows"
      ? join(root, "node_modules/npm/bin/npm-cli.js")
      : join(root, "lib/node_modules/npm/bin/npm-cli.js");
  mkdirSync(join(node, ".."), { recursive: true });
  mkdirSync(join(cli, ".."), { recursive: true });
  writeFileSync(node, "");
  writeFileSync(cli, "");
  return { root, node, cli };
}

describe("npmCli", () => {
  it("finds the Windows npm entry beside node.exe", () => {
    const layout = nodeLayout("windows");
    try {
      expect(npmCli(layout.node)).toBe(layout.cli);
    } finally {
      rmSync(layout.root, { recursive: true, force: true });
    }
  });

  it("finds the unix npm entry under lib/node_modules", () => {
    const layout = nodeLayout("unix");
    try {
      expect(npmCli(layout.node)).toBe(layout.cli);
    } finally {
      rmSync(layout.root, { recursive: true, force: true });
    }
  });
});

describe("ensureWebTooling", () => {
  it("installs devDependencies by spawning node with npm-cli.js", () => {
    const root = rootWith([VITEST]);
    const layout = nodeLayout("windows");
    const calls = [];
    try {
      const status = ensureWebTooling(
        root,
        { NODE_ENV: "production", npm_lifecycle_event: "check:web", PATH: "/usr/bin" },
        (command, args, options) => {
          calls.push({ command, args, cwd: options.cwd, env: options.env });
          return { status: 0 };
        },
        layout.node,
      );

      expect(status).toBe(0);
      expect(calls).toEqual([
        {
          command: layout.node,
          args: [layout.cli, "ci", "--include=dev", "--no-audit", "--no-fund"],
          cwd: root,
          env: { PATH: "/usr/bin" },
        },
      ]);
    } finally {
      rmSync(root, { recursive: true, force: true });
      rmSync(layout.root, { recursive: true, force: true });
    }
  });

  it("uses npm_execpath when npm lives under a separate prefix", () => {
    const root = rootWith([]);
    const prefix = mkdtempSync(join(tmpdir(), "molfar-npm-prefix-"));
    const cli = join(prefix, "npm-cli.js");
    const node = join(root, "node");
    writeFileSync(cli, "");
    writeFileSync(node, "");
    const calls = [];
    try {
      const status = ensureWebTooling(
        root,
        { npm_execpath: cli },
        (command, args) => {
          calls.push({ command, args });
          return { status: 0 };
        },
        node,
      );
      expect(status).toBe(0);
      expect(calls).toEqual([
        { command: node, args: [cli, "ci", "--include=dev", "--no-audit", "--no-fund"] },
      ]);
    } finally {
      rmSync(root, { recursive: true, force: true });
      rmSync(prefix, { recursive: true, force: true });
    }
  });

  it("fails before spawn when npm-cli.js is missing", () => {
    const root = rootWith([]);
    const node = join(root, "node.exe");
    writeFileSync(node, "");
    const calls = [];
    try {
      const status = ensureWebTooling(
        root,
        {},
        (command, args) => {
          calls.push({ command, args });
          return { status: 0 };
        },
        node,
      );
      expect(status).toBe(1);
      expect(calls).toEqual([]);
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
    const layout = nodeLayout("unix");
    try {
      expect(ensureWebTooling(root, {}, () => ({ status: 3 }), layout.node)).toBe(3);
      expect(
        ensureWebTooling(
          root,
          {},
          () => ({ status: null, error: new Error("spawn npm ENOENT") }),
          layout.node,
        ),
      ).toBe(1);
    } finally {
      rmSync(root, { recursive: true, force: true });
      rmSync(layout.root, { recursive: true, force: true });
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
