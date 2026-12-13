import { describe, expect, it } from "vitest";
import { fileURLToPath } from "node:url";
import { createTestRepo } from "../upstream/test-repo.mjs";
import { checkDesktopStack, stackViolations } from "./desktop-stack.mjs";

describe("desktop stack guard", () => {
  it("reports retired stack names and paths with line numbers", () => {
    const content = [
      "MOLFAR",
      "Tauri window",
      "as React does",
      "Vite server",
      "src-tauri/src/fs.rs",
      "@tauri-apps/api",
      "use tauri::Manager;",
      "vite.config.ts",
      "npx tauri build",
      "tauri-plugin-dialog",
      "data-tauri-drag-region",
      "TAURI_SIGNING_PRIVATE_KEY",
      "vite build",
      "react-dom",
      "ReactDOM.createRoot",
    ].join("\n");
    expect(stackViolations("crates/molfar-gpui/src/shell.rs", content)).toEqual(
      [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].map((line) => `crates/molfar-gpui/src/shell.rs:${line}`),
    );
  });

  it("keeps legacy storage identifiers and unrelated words", () => {
    const content = 'tauri://localhost\nhttps://tauri.localhost\n"production-tauri"\ncom.molfar.desktop\nReact Native client\ninvite\nnode vite.js';
    expect(stackViolations("crates/molfar-core/src/desktop_preferences/webview.rs", content)).toEqual([]);
  });

  it("skips history, license, generated and upstream files", () => {
    for (const file of [
      "docs/specs/secrets/spec.md",
      "docs/verification.md",
      "docs/preview-14-change-audit.md",
      "docs/automations/upstream-sync.md",
      "NOTICE",
      "crates/molfar-gpui/assets/native-editor.LICENSE.txt",
      "crates/molfar-gpui/Cargo.lock",
      "scripts/upstream/rename-map.mjs",
      "scripts/native-release.mjs",
      ".github/workflows/native-release.yml",
    ]) {
      expect(stackViolations(file, "Tauri")).toEqual([]);
    }
  });
});

it("scans only the tracked desktop surfaces", () => {
  const repo = createTestRepo();
  try {
    repo.setUp({
      "README.md": "MOLFAR\nBuilt with Tauri\n",
      "crates/molfar-core/src/lib.rs": "// as in React\n",
      "docs/specs/old/spec.md": "Tauri\n",
      "host/lib/platform/tauri/fs.ts": "Tauri\n",
      "mobile/App.tsx": "React\n",
    });
    expect(checkDesktopStack(repo.root).sort()).toEqual(["README.md:2", "crates/molfar-core/src/lib.rs:1"]);
  } finally {
    repo.dispose();
  }
});

it("finds no retired stack in this repository", () => {
  expect(checkDesktopStack(fileURLToPath(new URL("../../", import.meta.url)))).toEqual([]);
});
