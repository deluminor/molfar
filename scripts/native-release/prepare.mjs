import { appendFileSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { nativeVersion } from "../package-native-support.mjs";
import { nativeEndpoint, nativeTag } from "../native-release.mjs";

export function workspaceVersion(cargoToml) {
  const section = cargoToml
    .replaceAll("\r\n", "\n")
    .split(/^\[/m)
    .find((part) => part.startsWith("workspace.package]"));
  const version = section && /^version\s*=\s*"([^"]+)"/m.exec(section)?.[1];
  if (!version) throw new Error("The Cargo workspace has no package version");
  return version;
}

export function prepareRelease({ version, channel, publish, ref, pubkey, cargoVersion, packageVersion }) {
  if (publish && ref !== "refs/heads/main")
    throw new Error("Native publication must run from main");
  if (!["preview", "stable"].includes(channel))
    throw new Error("Expected the preview or stable channel");
  if (channel === "stable" && ref !== "refs/heads/main")
    throw new Error("Stable builds must run from main");
  if (nativeVersion(version).channel !== channel)
    throw new Error(channel === "stable"
      ? `Stable releases need a plain X.Y.Z version, not ${version}`
      : `Preview releases need an X.Y.Z-preview.N version, not ${version}`);
  if (channel === "stable") {
    if (version !== cargoVersion || version !== packageVersion)
      throw new Error(`Stable version ${version} must equal the Cargo workspace version (${cargoVersion}) and the package.json version (${packageVersion})`);
    if (!pubkey?.trim())
      throw new Error("Stable builds need the repository variable MOLFAR_NATIVE_UPDATER_PUBKEY");
  }
  return {
    version,
    channel,
    tag: nativeTag(version),
    distribution: publish ? "public" : "validation",
    endpoint: channel === "stable" ? nativeEndpoint(channel) : "",
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const env = process.env;
  const release = prepareRelease({
    version: env.VERSION,
    channel: env.CHANNEL,
    publish: env.PUBLISH === "true",
    ref: env.GITHUB_REF,
    pubkey: env.MOLFAR_NATIVE_UPDATER_PUBKEY,
    cargoVersion: workspaceVersion(readFileSync("crates/molfar-gpui/Cargo.toml", "utf8")),
    packageVersion: JSON.parse(readFileSync("package.json", "utf8")).version,
  });
  appendFileSync(env.GITHUB_OUTPUT, Object.entries(release).map(([key, value]) => `${key}=${value}\n`).join(""));
}
