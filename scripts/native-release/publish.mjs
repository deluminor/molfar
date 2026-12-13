import { execFileSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { nativeVersion } from "../package-native-support.mjs";
import { feedName, nativeDownloadBase, nativeTargets } from "../native-release.mjs";
import { collectNativePackages, expectedPackages, nativeTag, refuseLatestJson } from "./github.mjs";

export function publicationContext(version, sha, env) {
  const tag = nativeTag(version);
  if (env.NATIVE_PUBLISH !== "true" || env.GITHUB_EVENT_NAME !== "workflow_dispatch" || env.GITHUB_REF !== "refs/heads/main" || env.GITHUB_REPOSITORY !== "deluminor/molfar")
    throw new Error("Native publication requires a manual run from MOLFAR main");
  if (!/^[a-f0-9]{40}$/.test(sha) || sha !== env.GITHUB_SHA)
    throw new Error("Native release must use the workflow commit");
  return tag;
}

export async function stableFeed(directory, version) {
  const name = feedName("stable");
  const envelope = JSON.parse(await readFile(join(directory, name), "utf8"));
  const manifest = JSON.parse(Buffer.from(envelope.payload ?? "", "base64").toString("utf8"));
  if (!envelope.signature || manifest.app_id !== "com.molfar.native" || manifest.channel !== "stable" || manifest.version !== version)
    throw new Error(`${name} is not the signed stable feed for ${version}`);
  const base = `${nativeDownloadBase(version)}/`;
  const packages = expectedPackages(version);
  for (const target of nativeTargets) {
    const url = manifest.platforms?.[target]?.url ?? "";
    if (!url.startsWith(base) || packages.get(decodeURIComponent(url.slice(base.length))) !== target)
      throw new Error(`${name} does not point ${target} to a package of this release`);
  }
  return name;
}

export async function publishNative(directory, version, sha, env = process.env, command = execFileSync) {
  const tag = publicationContext(version, sha, env);
  const stable = nativeVersion(version).channel === "stable";
  const feed = stable ? [await stableFeed(directory, version)] : [];
  const { files } = await collectNativePackages(directory, version, "public", feed);
  refuseLatestJson(files);
  const existing = command("git", ["ls-remote", "--tags", "origin", `refs/tags/${tag}`, `refs/tags/${tag}^{}`], { encoding: "utf8", env }).trim();
  if (existing) {
    const refs = existing.split("\n");
    const peeled = refs.find((line) => line.endsWith("^{}")) || refs[0];
    if (peeled.split(/\s/)[0] !== sha) throw new Error("Native tag already points to a different commit");
  }
  const gh = (args) => command("gh", [...args, "-R", "deluminor/molfar"], { stdio: "inherit", env });
  const visibility = stable ? ["--latest"] : ["--prerelease", "--latest=false"];
  gh(["release", "create", tag, "--target", sha, "--draft", ...visibility, "--title", `MOLFAR ${version}`, "--notes-file", stable ? "docs/release-notes.md" : "docs/preview-release-notes.md"]);
  gh(["release", "upload", tag, ...files.map((file) => resolve(directory, file))]);
  gh(["release", "edit", tag, "--draft=false", ...visibility]);
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  await publishNative(...process.argv.slice(2));
}
