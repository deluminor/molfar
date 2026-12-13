import { describe, expect, it } from "vitest";
import { rmSync } from "node:fs";
import { join } from "node:path";
import { createTestRepo } from "../upstream/test-repo.mjs";
import { brandingViolations, checkNativeBranding } from "./native-branding.mjs";

describe("native branding guard", () => {
  it("reports runtime identifiers, endpoints and text with line numbers", () => {
    expect(brandingViolations("crates/molfar-core/src/main.rs", 'MOLFAR\nMONOCODE_TOKEN\nhttps://usemono.dev\n"Monocode Native"')).toEqual([
      "crates/molfar-core/src/main.rs:2", "crates/molfar-core/src/main.rs:3", "crates/molfar-core/src/main.rs:4",
    ]);
  });
  it("preserves license files, legal lines, vendor code and upstream issue links", () => {
    for (const file of ["NOTICE", "x/native-editor.LICENSE.txt", "x/LICENSE-MIT", "vendor/gpui-pre/src/lib.rs"]) {
      expect(brandingViolations(file, "MonoCode")).toEqual([]);
    }
    expect(brandingViolations("x.rs", 'Copyright MonoCode\nMOLFAR is derived from MonoCode\nhttps://github.com/hardbeat920/monocode/pull/1142\ngithub.com/hardbeat920/monocode/commit/abc')).toEqual([]);
  });
  it("still rejects brand regressions on a line containing an allowed link", () => {
    expect(brandingViolations("x.rs", 'monocode_core https://github.com/hardbeat920/monocode/issues/1')).toEqual(["x.rs:1"]);
  });
});

it("scans tracked native surfaces and reports original package script line numbers", () => {
  const repo = createTestRepo();
  try {
    repo.setUp({
      "package.json": '{\n  "name": "monocode-unrelated",\n  "scripts": {\n    "dev": "MONOCODE_NATIVE_TRACE=1 run",\n    "native:dev": "npm run dev"\n  }\n}\n',
      "crates/molfar-core/src/lib.rs": 'const NAME: &str = "MonoCode";\n',
      "docs/NOTICE": "MonoCode attribution\n",
      "docs/automations/upstream-sync.md": "MonoCode upstream\n",
      "src/unrelated.ts": "monocode-unrelated\n",
    });
    expect(checkNativeBranding(repo.root).sort()).toEqual([
      "crates/molfar-core/src/lib.rs:1", "package.json:4",
    ]);
  } finally {
    repo.dispose();
  }
});

it("scans a moved native module before staging and excludes ignored build output", () => {
  const repo = createTestRepo();
  try {
    repo.setUp({
      ".gitignore": "crates/molfar-core/target/\n",
      "crates/molfar-core/src/store/task_board.rs": "MOLFAR\n",
    });
    rmSync(join(repo.root, "crates/molfar-core/src/store/task_board.rs"));
    repo.write("crates/molfar-core/src/store/task_board/mod.rs", "MonoCode\n");
    repo.write("crates/molfar-core/target/output.txt", "MonoCode\n");

    expect(checkNativeBranding(repo.root)).toEqual([
      "crates/molfar-core/src/store/task_board/mod.rs:1",
    ]);
  } finally {
    repo.dispose();
  }
});

it("rejects named external client defaults and copy only in external MCP sources", () => {
  for (const file of [
    "crates/molfar-core/src/external_mcp/grants/naming.rs",
    "crates/molfar-gpui/src/shell/external_mcp/lifecycle.rs",
    "crates/molfar-gpui/src/settings/pages/external_mcp/mod.rs",
  ]) {
    expect(brandingViolations(file, '"OpenBot"')).toEqual([`${file}:1`]);
  }
  for (const file of [
    "crates/molfar-core/src/external_mcp/transport/tests.rs",
    "crates/molfar-gpui/src/shell/external_mcp/recovery_tests.rs",
    "crates/molfar-gpui/src/other.rs",
  ]) {
    expect(brandingViolations(file, '"OpenBot"')).toEqual([]);
  }
});
