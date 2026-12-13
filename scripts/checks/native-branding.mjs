import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { listSourceFiles } from "./source-files.mjs";

const LEGAL_FILE = /(?:^|\/)(?:LICENSE|NOTICE|COPYING)[^/]*$|\.LICENSE[^/]*$/i;
const LEGAL_LINE = /Copyright|SPDX-License-Identifier|derived from|adapted from/i;
const UPSTREAM_LINK = /(?:https?:\/\/)?github\.com\/hardbeat920\/monocode\b[^\s"')]*/gi;
const NATIVE_PATH = /^(?:crates\/molfar-[^/]+\/|scripts\/[^/]*native[^/]*$|scripts\/native-(?:editor|settings)\/|docs\/(?!automations\/|companion\.md$|releasing\.md$)|\.github\/workflows\/native\.yml$)/;
const NAME_ONLY_PATH = /^(?:README|CONTRIBUTING)\.md$/;

const RETIRED_NAME = /M(?:OLFAR|olfar) Native/;
// Installed paths, registry keys and CI check names keep the old name so updates over
// existing installs and required checks keep working.
const KEPT_NAME = /MOLFAR Native(?=\.app\b|\.lnk\b| Preview(?:\*\*|$)| \(macOS\))|(?<=Logs\/|Programs\\|Software\\)MOLFAR Native/g;
const NAME_HISTORY = /^docs\/(?:verification|status|(?:preview-)?release-notes)\.md$/;

const KEPT_IDENTIFIERS = {
  "crates/molfar-core/src/app_update/mod.rs": ['pub const APP_ID: &str = "com.molfar.native";'],
  "crates/molfar-core/src/app_update/install.rs": ['Component::Normal("MOLFAR Native.app".as_ref())', 'join("MOLFAR Native.app")'],
  "crates/molfar-core/src/store/desktop_import.rs": ['base.join("com.molfar.desktop/molfar.db")'],
  "crates/molfar-core/src/provider.rs": ['"name":"molfar_native"'],
  "crates/molfar-core/src/provider/rewind.rs": ['"name":"molfar_native"'],
  "crates/molfar-core/src/secrets/mod.rs": ['const SERVICE: &str = "com.molfar.secrets";'],
  "crates/molfar-gpui/Cargo.toml": ['name = "molfar-native"'],
  "crates/molfar-gpui/src/main.rs": ['base.join("com.molfar.native")', '"com.molfar.native.dev"', 'a == "app-mcp"', 'a == "visual-mcp"'],
  "crates/molfar-gpui/src/app_log.rs": ['join("Library/Logs/MOLFAR Native")'],
  "scripts/bundle-native-macos.sh": ['native_app_id="com.molfar.native"', 'native_app_id="com.molfar.native.dev"', 'native_bundle="$native_target/MOLFAR Native.app"', 'native_executable="molfar-native"'],
  "scripts/package-native-macos.mjs": ['join(dirname(binary), "MOLFAR Native.app")'],
  "scripts/package-native-support.mjs": ["Exec=molfar-native", "StartupWMClass=com.molfar.native"],
  "scripts/package-native.mjs": ["Package: molfar-native", "Name: molfar-native", "/usr/share/applications/molfar-native.desktop"],
  "scripts/native-installer.nsi": [
    'InstallDir "$LOCALAPPDATA\\Programs\\MOLFAR Native"',
    'InstallDirRegKey HKCU "Software\\MOLFAR Native" "InstallDir"',
    "CurrentVersion\\Uninstall\\MolfarNative",
    'CreateShortcut "$SMPROGRAMS\\MOLFAR Native.lnk"',
  ],
};

const EXTERNAL_MCP_PATH = /^crates\/molfar-[^/]+\/src\/(?:[^/]+\/)*external_mcp(?:\/|\.rs$)/;
const TEST_FILE = /(?:^|\/)[^/]*tests[^/]*\.rs$/;

export function brandingViolations(file, content) {
  if (LEGAL_FILE.test(file) || file.startsWith("vendor/") || content.includes("\0")) return [];

  const externalMcpSource = EXTERNAL_MCP_PATH.test(file) && !TEST_FILE.test(file);

  return content.split(/\r?\n/).flatMap((line, index) => {
    if (LEGAL_LINE.test(line)) return [];

    const upstreamBrand = !NAME_ONLY_PATH.test(file) && /monocode|usemono/i.test(line.replace(UPSTREAM_LINK, ""));
    const namedExternalClient = externalMcpSource && /openbot/i.test(line);
    const retiredName = !NAME_HISTORY.test(file) && RETIRED_NAME.test(line.replace(KEPT_NAME, ""));
    return upstreamBrand || namedExternalClient || retiredName ? [`${file}:${index + 1}`] : [];
  });
}

export function checkNativeBranding(root) {
  const files = listSourceFiles(root, ["crates", "scripts", "docs", ".github/workflows/native.yml", "package.json", "README.md", "CONTRIBUTING.md"]);
  const violations = [];

  for (const file of files) {
    if (!NATIVE_PATH.test(file) && !NAME_ONLY_PATH.test(file) && file !== "package.json") continue;

    const content = readFileSync(resolve(root, file), "utf8");
    if (file === "package.json") {
      const { scripts } = JSON.parse(content);

      for (const [name, value] of Object.entries(scripts)) {
        if (!brandingViolations(file, value).length) continue;

        const offset = content.indexOf(JSON.stringify(name));
        const line = content.slice(0, offset).split("\n").length;
        violations.push(`${file}:${line}`);
      }

      continue;
    }

    violations.push(...brandingViolations(file, content));
  }

  return violations;
}

export function changedIdentifiers(root, identifiers = KEPT_IDENTIFIERS) {
  return Object.entries(identifiers).flatMap(([file, expected]) => {
    let content = "";
    try {
      content = readFileSync(resolve(root, file), "utf8");
    } catch {}
    return expected.filter((identifier) => !content.includes(identifier)).map((identifier) => `${file}: ${identifier}`);
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const root = fileURLToPath(new URL("../../", import.meta.url));
  const violations = [...checkNativeBranding(root), ...changedIdentifiers(root)];

  for (const violation of violations) console.error(violation);
  if (violations.length) {
    console.error("Use MOLFAR as the visible name. Installed paths and persisted identifiers keep their old values; update KEPT_IDENTIFIERS only for an intentional change.");
  }

  process.exitCode = violations.length ? 1 : 0;
}
