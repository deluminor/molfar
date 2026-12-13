import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { listSourceFiles } from "./source-files.mjs";

const ROOTS = [
  "README.md",
  "CONTRIBUTING.md",
  "SECURITY.md",
  "Cargo.toml",
  "biome.json",
  "vitest.config.ts",
  ".githooks",
  ".github/workflows",
  ".github/pull_request_template.md",
  "crates",
  "docs",
  "scripts",
];

// Change audits, the migration record and recorded verification runs describe
// the retired app as it was. Upstream sync documents MonoCode, which still ships it.
const HISTORY = /^docs\/(?:specs\/|automations\/|showcase\/|(?:verification|status|feature-transfer)\.md$|preview-1[34]-change-audit\.md$)/;
const GENERATED = /^crates\/[^/]+\/(?:assets\/|Cargo\.lock$)|^scripts\/upstream\//;
const LEGAL_FILE = /(?:^|\/)(?:LICENSE|NOTICE|COPYING)[^/]*$|\.LICENSE[^/]*$/i;
const BINARY = /\.(?:png|jpe?g|gif|ico|icns|car|ttf|otf|woff2?|wasm)$/i;

// The release signer, its workflow and its offline verifier keep the Tauri CLI
// and key names until the updater moves to its own signing tool. The guard and
// its test name what they look for.
const ALLOWED_FILES = new Set([
  ".github/workflows/native-release.yml",
  "crates/molfar-core/examples/verify_native_update.rs",
  "scripts/native-release.mjs",
  "scripts/checks/desktop-stack.mjs",
  "scripts/checks/desktop-stack.test.mjs",
]);

// Lowercase `tauri` stays legal: it is the URL scheme and host of the retired
// app's WebKit and WebView2 storage, which the one-time preferences import reads.
const STACK = /\b(?:Tauri|Vite)\b|\bReact\b(?! Native)|ReactDOM|react-dom|src-tauri|@tauri-apps\/|\btauri::|tauri\.conf|\btauri[ -](?:dev|build|signer|plugin)|data-tauri|\bTAURI_|vite\.config|\bvite\s+(?:dev|build)/;

export function stackViolations(file, content) {
  if (HISTORY.test(file) || GENERATED.test(file) || LEGAL_FILE.test(file) || BINARY.test(file)) return [];
  if (ALLOWED_FILES.has(file) || content.includes("\0")) return [];

  return content.split("\n").flatMap((line, index) => (STACK.test(line) ? [`${file}:${index + 1}`] : []));
}

export function checkDesktopStack(root) {
  return listSourceFiles(root, ROOTS).flatMap((file) =>
    stackViolations(file, readFileSync(resolve(root, file), "utf8")),
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const root = fileURLToPath(new URL("../../", import.meta.url));
  const violations = checkDesktopStack(root);

  for (const violation of violations) console.error(violation);
  if (violations.length) console.error("MOLFAR is GPUI-only: describe the native app instead of Tauri, React or Vite.");

  process.exitCode = violations.length ? 1 : 0;
}
