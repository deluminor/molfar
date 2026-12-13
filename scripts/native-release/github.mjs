import { createHash } from "node:crypto";
import { lstat, readFile, readdir, writeFile } from "node:fs/promises";
import { basename, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { nativeVersion } from "../package-native-support.mjs";
import { nativeTag, nativeTargets } from "../native-release.mjs";

export { nativeTag };

export const hostTargets = [
  "darwin-arm64",
  "darwin-x64",
  "linux-arm64",
  "linux-x64",
  "win32-x64",
  "win32-arm64",
];

export function expectedHostAssets() {
  return hostTargets.flatMap((target) => {
    const archive = `molfar-host-${target}.${target.startsWith("win32-") ? "zip" : "tar.gz"}`;
    return [archive, `${archive}.sha256`];
  });
}

export function refuseLatestJson(files) {
  if (files.some((file) => basename(file) === "latest.json"))
    throw new Error("latest.json belongs to the previous desktop app's updater and is never published");
}

export function expectedPackages(version) {
  const { base, rpmRelease } = nativeVersion(version);
  return new Map([
    [`MolfarNative_${version}_aarch64.app.tar.gz`, "darwin-aarch64-app"],
    [`MolfarNative_${version}_x64.app.tar.gz`, "darwin-x86_64-app"],
    [`MolfarNative_${version}_aarch64.dmg`, null],
    [`MolfarNative_${version}_x64.dmg`, null],
    [`MolfarNative_${version}_x64-setup.exe`, "windows-x86_64-nsis"],
    [`MolfarNative_${version}_amd64.AppImage`, "linux-x86_64-appimage"],
    [`molfar-native_${version}_amd64.deb`, "linux-x86_64-deb"],
    [`molfar-native-${base}-${rpmRelease}.x86_64.rpm`, "linux-x86_64-rpm"],
  ]);
}

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

async function packageFile(directory, filename) {
  const file = join(directory, filename);
  const stat = await lstat(file);
  if (!stat.isFile() || !stat.size) throw new Error(`Invalid package file: ${filename}`);
  return readFile(file);
}

async function hostChecksums(directory, entries) {
  const expected = expectedHostAssets();
  const unexpected = entries.find((name) => name.startsWith("molfar-host-") && !expected.includes(name));
  if (unexpected) throw new Error(`Unexpected host package: ${unexpected}`);
  const sums = [];
  for (const archive of expected.filter((name) => !name.endsWith(".sha256"))) {
    const digest = sha256(await packageFile(directory, archive));
    const checksum = await packageFile(directory, `${archive}.sha256`);
    if (checksum.toString("utf8") !== `${digest}  ${archive}\n`)
      throw new Error(`Host package checksum mismatch: ${archive}`);
    sums.push(`${digest}  ${archive}`, `${sha256(checksum)}  ${archive}.sha256`);
  }
  return sums;
}

export async function collectNativePackages(directory, version, distribution, extra = []) {
  if (!["public", "validation"].includes(distribution))
    throw new Error("Expected public or validation distribution");
  const tag = nativeTag(version);
  const { channel } = nativeVersion(version);
  const expected = expectedPackages(version);
  const entries = await readdir(directory);
  refuseLatestJson(entries);
  const found = new Set();
  const targets = new Set();
  const sums = [];
  for (const name of entries.filter((file) => /^artifacts-.*\.json$/.test(file))) {
    const records = JSON.parse(await readFile(join(directory, name), "utf8"));
    if (!Array.isArray(records)) throw new Error(`Invalid metadata: ${name}`);
    for (const record of records) {
      const { filename, target } = record;
      if (!expected.has(filename) || expected.get(filename) !== target)
        throw new Error(`Unexpected native package: ${filename}`);
      if (record.distribution !== distribution)
        throw new Error(`Distribution mismatch: ${filename}`);
      if (found.has(filename)) throw new Error(`Duplicate native package: ${filename}`);
      found.add(filename);
      if (target) targets.add(target);
      sums.push(`${sha256(await packageFile(directory, filename))}  ${filename}`);
    }
  }
  if (found.size !== expected.size || targets.size !== nativeTargets.length)
    throw new Error("Incomplete native package set");
  const stable = channel === "stable";
  if (stable) sums.push(...(await hostChecksums(directory, entries)));
  for (const name of extra) sums.push(`${sha256(await packageFile(directory, name))}  ${name}`);
  const checksum = "SHA256SUMS.txt";
  await writeFile(join(directory, checksum), `${sums.sort().join("\n")}\n`);
  const files = [...found].sort().concat(stable ? expectedHostAssets() : [], extra, checksum);
  await writeFile(join(directory, "github-release.json"), JSON.stringify({
    tag, version, channel, distribution, files, app_id: "com.molfar.native", updater: stable,
  }, null, 2));
  return { tag, files };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [directory, version, distribution] = process.argv.slice(2);
  await collectNativePackages(directory, version, distribution);
}
