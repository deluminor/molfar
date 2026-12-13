import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, writeFile, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { createHash } from "node:crypto";
import { feedName, nativeDownloadBase, nativeManifest } from "../native-release.mjs";
import { collectNativePackages, expectedHostAssets, expectedPackages, nativeTag, refuseLatestJson } from "./github.mjs";
import { prepareRelease, workspaceVersion } from "./prepare.mjs";

const version = "0.16.0-preview.1";
const stable = "2.0.0";
const sha = "a".repeat(40);
const publishEnv = { NATIVE_PUBLISH: "true", GITHUB_EVENT_NAME: "workflow_dispatch", GITHUB_REF: "refs/heads/main", GITHUB_REPOSITORY: "deluminor/molfar", GITHUB_SHA: sha };
async function fixture(t, distribution = "validation", release = version) {
  const directory = await mkdtemp(join(tmpdir(), "native-release-"));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const records = [...expectedPackages(release)].map(([filename, target]) => ({ filename, target, distribution }));
  for (const { filename } of records) await writeFile(join(directory, filename), "fixture-package");
  for (const archive of release === stable ? expectedHostAssets().filter((name) => !name.endsWith(".sha256")) : []) {
    await writeFile(join(directory, archive), `host ${archive}`);
    const digest = createHash("sha256").update(`host ${archive}`).digest("hex");
    await writeFile(join(directory, `${archive}.sha256`), `${digest}  ${archive}\n`);
  }
  const metadata = join(directory, "artifacts-fixture.json");
  await writeFile(metadata, JSON.stringify(records));
  return { directory, records, metadata };
}
async function writeFeed(directory, changes = {}) {
  const artifacts = [...expectedPackages(stable)].map(([filename, target]) => ({ filename, target, signature: "signed" }));
  const manifest = { ...nativeManifest({ version: stable, channel: "stable", downloadBase: nativeDownloadBase(stable), artifacts }), ...changes };
  const payload = Buffer.from(JSON.stringify(manifest)).toString("base64");
  await writeFile(join(directory, feedName("stable")), JSON.stringify({ payload, signature: "signed-feed" }));
}

test("preview tags stay isolated from stable tags", () => {
  assert.equal(nativeTag(version), `native-v${version}`);
  assert.equal(nativeTag(stable), "v2.0.0");
  for (const bad of ["v1.0.23", "../main", "0.16.0-preview.1\n", "2.0.0-rc.1"]) assert.throws(() => nativeTag(bad));
});

test("stable and preview package names use their own deb and rpm versions", () => {
  assert.ok(expectedPackages(stable).has("molfar-native_2.0.0_amd64.deb"));
  assert.equal(expectedPackages(stable).get("molfar-native-2.0.0-1.x86_64.rpm"), "linux-x86_64-rpm");
  assert.equal(expectedPackages(version).get("molfar-native-0.16.0-0.preview.1.x86_64.rpm"), "linux-x86_64-rpm");
});

test("host assets match the packaged runtimes and the bootstrap downloads", async () => {
  const source = await readFile("host/package.mjs", "utf8");
  const runtimes = source.slice(source.indexOf("const runtimes = {"), source.indexOf("};", source.indexOf("const runtimes = {")));
  const targets = [...runtimes.matchAll(/"([a-z0-9]+-[a-z0-9]+)":/g)].map((match) => match[1]);
  assert.equal(targets.length, 6);
  assert.deepEqual(
    expectedHostAssets().sort(),
    targets.flatMap((target) => {
      const archive = `molfar-host-${target}.${target.startsWith("win32-") ? "zip" : "tar.gz"}`;
      return [archive, `${archive}.sha256`];
    }).sort(),
  );
  for (const name of ["molfar-host-linux-arm64.tar.gz", "molfar-host-darwin-x64.tar.gz.sha256", "molfar-host-win32-arm64.zip"])
    assert.ok(expectedHostAssets().includes(name));
});

test("package.json and the Cargo workspace share the release version", async () => {
  const cargo = workspaceVersion(await readFile("crates/molfar-gpui/Cargo.toml", "utf8"));
  const { version: npm } = JSON.parse(await readFile("package.json", "utf8"));
  assert.equal(npm, cargo);
  assert.match(cargo, /^\d+\.\d+\.\d+$/);
  assert.equal(workspaceVersion('[package]\nversion = "9.9.9"\n\n[workspace.package]\r\nedition = "2021"\r\nversion = "1.2.3"\r\n'), "1.2.3");
  assert.throws(() => workspaceVersion('[package]\nversion = "9.9.9"\n'));
});

test("prepare accepts only matching stable versions from main and keeps the main-only publish gate", () => {
  const base = { version: stable, channel: "stable", publish: false, ref: "refs/heads/main", pubkey: "key", cargoVersion: stable, packageVersion: stable };
  assert.deepEqual(prepareRelease(base), {
    version: stable,
    channel: "stable",
    tag: "v2.0.0",
    distribution: "validation",
    endpoint: "https://github.com/deluminor/molfar/releases/latest/download/molfar-native-stable.json",
  });
  assert.equal(prepareRelease({ ...base, publish: true }).distribution, "public");
  const preview = prepareRelease({ ...base, version, channel: "preview", pubkey: "", ref: "refs/pull/1/merge" });
  assert.equal(preview.endpoint, "");
  assert.equal(preview.tag, `native-v${version}`);
  for (const [change, message] of [
    [{ ref: "refs/heads/feature" }, /Stable builds must run from main/],
    [{ version, channel: "preview", pubkey: "", ref: "refs/heads/feature", publish: true }, /Native publication must run from main/],
    [{ channel: "beta" }, /preview or stable/],
    [{ version: "2.0.0-preview.1" }, /plain X\.Y\.Z/],
    [{ channel: "preview" }, /X\.Y\.Z-preview\.N/],
    [{ cargoVersion: "1.9.0" }, /Cargo workspace version/],
    [{ packageVersion: "1.0.23" }, /package\.json version/],
    [{ pubkey: " " }, /MOLFAR_NATIVE_UPDATER_PUBKEY/],
  ]) assert.throws(() => prepareRelease({ ...base, ...change }), message);
});

test("complete packages produce checksums without a production feed", async (t) => {
  const { directory } = await fixture(t);
  const result = await collectNativePackages(directory, version, "validation");
  assert.equal(result.files.length, 9);
  assert.ok(!result.files.some((file) => file.startsWith("molfar-host-")));
  const manifest = JSON.parse(await readFile(join(directory, "github-release.json"), "utf8"));
  assert.equal(manifest.updater, false);
  const sums = await readFile(join(directory, "SHA256SUMS.txt"), "utf8");
  assert.equal(sums.trim().split("\n").length, 8);
  assert.match(sums, /^[a-f0-9]{64} {2}MolfarNative_/);
});

test("preview collection neither requires nor attaches host packages", async (t) => {
  const { directory } = await fixture(t);
  await writeFile(join(directory, "molfar-host-linux-x64.tar.gz"), "stray");
  const result = await collectNativePackages(directory, version, "validation");
  assert.ok(!result.files.some((file) => file.startsWith("molfar-host-")));
  assert.doesNotMatch(await readFile(join(directory, "SHA256SUMS.txt"), "utf8"), /molfar-host-/);
});

test("public collection rejects validation packages", async (t) => {
  const { directory } = await fixture(t);
  await assert.rejects(() => collectNativePackages(directory, version, "public"), /Distribution mismatch/);
});

test("public packages retain an isolated native tag", async (t) => {
  const { directory } = await fixture(t, "public");
  assert.equal((await collectNativePackages(directory, version, "public")).tag, `native-v${version}`);
});

test("stable collection adds the host packages to the release and its checksums", async (t) => {
  const { directory } = await fixture(t, "validation", stable);
  const result = await collectNativePackages(directory, stable, "validation");
  assert.equal(result.tag, "v2.0.0");
  assert.equal(result.files.length, 21);
  for (const name of expectedHostAssets()) assert.ok(result.files.includes(name), name);
  const sums = await readFile(join(directory, "SHA256SUMS.txt"), "utf8");
  assert.equal(sums.trim().split("\n").length, 20);
  assert.match(sums, / {2}molfar-host-win32-arm64\.zip\.sha256$/m);
  const manifest = JSON.parse(await readFile(join(directory, "github-release.json"), "utf8"));
  assert.equal(manifest.updater, true);
  assert.equal(manifest.channel, "stable");
});

for (const scenario of ["missing", "checksum", "extra"]) {
  test(`stable collection refuses a ${scenario} host package`, async (t) => {
    const { directory } = await fixture(t, "validation", stable);
    if (scenario === "missing") await rm(join(directory, "molfar-host-linux-arm64.tar.gz.sha256"));
    if (scenario === "checksum") await writeFile(join(directory, "molfar-host-linux-arm64.tar.gz"), "tampered");
    if (scenario === "extra") await writeFile(join(directory, "molfar-host-freebsd-x64.tar.gz"), "extra");
    await assert.rejects(() => collectNativePackages(directory, stable, "validation"));
  });
}

test("latest.json is refused in collection and before upload", async (t) => {
  const { directory } = await fixture(t, "public", stable);
  await writeFeed(directory);
  await writeFile(join(directory, "latest.json"), "{}");
  await assert.rejects(() => collectNativePackages(directory, stable, "public"), /latest\.json/);
  const { publishNative } = await import("./publish.mjs");
  const calls = [];
  await assert.rejects(() => publishNative(directory, stable, sha, publishEnv, (command, args) => calls.push([command, args])), /latest\.json/);
  assert.deepEqual(calls, []);
  assert.throws(() => refuseLatestJson(["SHA256SUMS.txt", "/tmp/out/latest.json"]), /latest\.json/);
  assert.doesNotThrow(() => refuseLatestJson(["molfar-native-stable.json"]));
});

for (const scenario of ["missing", "duplicate", "traversal", "target", "empty"]) {
  test(`release collection refuses ${scenario} artifacts`, async (t) => {
    const { directory, records, metadata } = await fixture(t);
    if (scenario === "missing") records.pop();
    if (scenario === "duplicate") records.push(records[0]);
    if (scenario === "traversal") records[0].filename = "../latest.json";
    if (scenario === "target") records[0].target = "windows-x86_64-nsis";
    if (scenario === "empty") await writeFile(join(directory, records[0].filename), "");
    await writeFile(metadata, JSON.stringify(records));
    await assert.rejects(() => collectNativePackages(directory, version, "validation"));
  });
}

test("publication refuses PRs, integration refs, other repos and mismatched commits", async () => {
  const { publicationContext } = await import("./publish.mjs");
  const env = publishEnv;
  assert.equal(publicationContext(version, sha, env), `native-v${version}`);
  assert.equal(publicationContext(stable, sha, env), "v2.0.0");
  for (const change of [
    { NATIVE_PUBLISH: "false" },
    { GITHUB_EVENT_NAME: "pull_request" },
    { GITHUB_REF: "refs/heads/migration/gpui-into-main" },
    { GITHUB_REPOSITORY: "hardbeat920/monocode" },
    { GITHUB_SHA: "b".repeat(40) },
  ]) assert.throws(() => publicationContext(version, sha, { ...env, ...change }));
});


test("publication uploads the complete native set before publishing a nonlatest prerelease", async (t) => {
  const { publishNative } = await import("./publish.mjs");
  const { directory } = await fixture(t, "public");
  const env = publishEnv;
  const calls = [];
  await publishNative(directory, version, sha, env, (command, args) => {
    if (command === "git") return "";
    calls.push(args);
  });
  assert.deepEqual(calls.map((args) => args.slice(0, 2)), [["release", "create"], ["release", "upload"], ["release", "edit"]]);
  for (const args of calls) assert.deepEqual(args.slice(-2), ["-R", "deluminor/molfar"]);
  for (const index of [0, 2]) {
    assert.ok(calls[index].includes("--prerelease"));
    assert.ok(calls[index].includes("--latest=false"));
  }
  assert.ok(calls[0].includes("--draft"));
  assert.equal(calls[0][calls[0].indexOf("--notes-file") + 1], "docs/preview-release-notes.md");
  assert.equal(calls[1].filter((arg) => arg.startsWith(directory)).length, 9);
  assert.ok(!calls[1].includes("--clobber"));
});

test("stable publication uploads packages, host files, the signed feed and checksums, then marks the release latest", async (t) => {
  const { publishNative } = await import("./publish.mjs");
  const { directory } = await fixture(t, "public", stable);
  await writeFeed(directory);
  const calls = [];
  await publishNative(directory, stable, sha, publishEnv, (command, args) => {
    if (command === "git") return "";
    calls.push(args);
  });
  assert.deepEqual(calls.map((args) => args.slice(0, 3)), [["release", "create", "v2.0.0"], ["release", "upload", "v2.0.0"], ["release", "edit", "v2.0.0"]]);
  assert.deepEqual(calls[0].slice(3, 7), ["--target", sha, "--draft", "--latest"]);
  assert.deepEqual(calls[2].slice(3, 5), ["--draft=false", "--latest"]);
  assert.equal(calls[0][calls[0].indexOf("--notes-file") + 1], "docs/release-notes.md");
  for (const args of calls) assert.ok(!args.includes("--prerelease") && !args.includes("--latest=false"));
  const uploads = calls[1].filter((arg) => arg.startsWith(directory)).map((file) => file.slice(directory.length + 1));
  assert.equal(uploads.length, 22);
  for (const name of [...expectedHostAssets(), "molfar-native-stable.json", "SHA256SUMS.txt", "molfar-native-2.0.0-1.x86_64.rpm"])
    assert.ok(uploads.includes(name), name);
  assert.ok(!uploads.includes("latest.json"));
  const sums = await readFile(join(directory, "SHA256SUMS.txt"), "utf8");
  assert.equal(sums.trim().split("\n").length, 21);
  const feed = createHash("sha256").update(await readFile(join(directory, "molfar-native-stable.json"))).digest("hex");
  assert.match(sums, new RegExp(`^${feed} {2}molfar-native-stable\\.json$`, "m"));
});

for (const scenario of ["missing", "channel", "version", "url"]) {
  test(`stable publication refuses a ${scenario} feed`, async (t) => {
    const { publishNative } = await import("./publish.mjs");
    const { directory } = await fixture(t, "public", stable);
    if (scenario === "channel") await writeFeed(directory, { channel: "native-preview" });
    if (scenario === "version") await writeFeed(directory, { version: "2.0.1" });
    if (scenario === "url") {
      const platforms = Object.fromEntries([...expectedPackages(stable)].filter(([, target]) => target).map(([filename, target]) => [target, { url: `https://example.test/${filename}`, signature: "signed" }]));
      await writeFeed(directory, { platforms });
    }
    const calls = [];
    await assert.rejects(() => publishNative(directory, stable, sha, publishEnv, (command, args) => calls.push([command, args])));
    assert.deepEqual(calls, []);
  });
}

test("an upload failure keeps the draft; a conflicting tag blocks creation", async (t) => {
  const { publishNative } = await import("./publish.mjs");
  const { directory } = await fixture(t, "public");
  const env = publishEnv;
  const calls = [];
  await assert.rejects(() => publishNative(directory, version, sha, env, (command, args) => {
    if (command === "git") return "";
    calls.push(args[1]);
    if (args[1] === "upload") throw new Error("upload failed");
  }), /upload failed/);
  assert.deepEqual(calls, ["create", "upload"]);
  await assert.rejects(() => publishNative(directory, version, sha, env, (command) => {
    assert.equal(command, "git");
    return `${"b".repeat(40)}\trefs/tags/native-v${version}\n`;
  }), /different commit/);
});

test("Mac signing falls back to ad-hoc only when every Apple credential is absent", async (t) => {
  const directory = await mkdtemp(join(tmpdir(), "native-signing-"));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const githubEnv = join(directory, "github-env");
  await writeFile(githubEnv, "");
  const sign = (extra) => spawnSync("bash", ["scripts/native-release/apple-signing.sh"], {
    encoding: "utf8",
    env: { PATH: process.env.PATH, GITHUB_ENV: githubEnv, RUNNER_TEMP: directory, ...extra },
  });

  const partial = sign({ APPLE_CERTIFICATE: "partial" });
  assert.equal(partial.status, 1);
  assert.match(partial.stderr, /Incomplete public native signing configuration: APPLE_CERTIFICATE_PASSWORD/);
  assert.equal(await readFile(githubEnv, "utf8"), "");

  assert.equal(sign({}).status, 0);
  assert.equal(await readFile(githubEnv, "utf8"), "MOLFAR_NATIVE_MAC_SIGNING=adhoc\n");
});
