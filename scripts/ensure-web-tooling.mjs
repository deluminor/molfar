import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";

// npm puts node_modules/.bin on PATH only while it runs a script. A worktree
// with no install, or a shell that never sees those links, exits 127 with
// "vitest: command not found" before any test runs.
const LAUNCHERS = [
  "node_modules/vitest/vitest.mjs",
  "node_modules/typescript/bin/tsc",
];

function toolingPresent(root) {
  return LAUNCHERS.every((file) => existsSync(join(root, file)));
}

function installEnv(env) {
  const next = { ...env };
  delete next.NODE_ENV;
  delete next.npm_config_omit;
  delete next.npm_config_production;
  for (const key of Object.keys(next)) {
    if (key.startsWith("npm_lifecycle_") || key.startsWith("npm_package_")) {
      delete next[key];
    }
  }
  return next;
}

// Windows npm is npm.cmd. Spawn node with the JavaScript entry instead.
export function npmCli(nodePath, env = {}, exists = existsSync) {
  if (typeof env === "function") {
    exists = env;
    env = {};
  }
  const invoked = env.npm_execpath;
  if (
    invoked?.endsWith(`${sep}npm-cli.js`) &&
    exists(invoked)
  ) {
    return invoked;
  }
  const bin = dirname(nodePath);
  const candidates = [
    join(bin, "node_modules", "npm", "bin", "npm-cli.js"),
    join(bin, "..", "lib", "node_modules", "npm", "bin", "npm-cli.js"),
    join(bin, "..", "node_modules", "npm", "bin", "npm-cli.js"),
  ];
  return candidates.find((file) => exists(file)) ?? null;
}

export function ensureWebTooling(
  root,
  env,
  spawnProcess = spawnSync,
  nodePath = process.execPath,
) {
  if (toolingPresent(root)) return 0;

  const cli = npmCli(nodePath, env);
  if (!cli) {
    console.error("npm-cli.js was not found next to node");
    return 1;
  }
  const result = spawnProcess(nodePath, [cli, "ci", "--include=dev", "--no-audit", "--no-fund"], {
    cwd: root,
    env: installEnv(env),
    stdio: "inherit",
  });
  if (result.error) console.error(result.error.message);
  return result.status ?? 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  process.exit(ensureWebTooling(process.cwd(), process.env));
}
