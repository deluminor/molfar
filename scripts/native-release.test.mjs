import assert from "node:assert/strict";
import { test } from "node:test";
import {
  feedName,
  nativeDownloadBase,
  nativeEndpoint,
  nativeManifest,
  nativeTag,
  nativeTargets,
} from "./native-release.mjs";
import { nativeVersion } from "./package-native-support.mjs";

const artifacts = nativeTargets.map((target) => ({
  target,
  filename: `${target} with spaces.bin`,
  signature: "signed-package",
}));
function manifest(changes = {}) {
  return nativeManifest({
    version: "0.16.0-preview.2",
    channel: "preview",
    downloadBase: "https://dl.example.test/native-preview/0.16.0-preview.2/",
    artifacts,
    ...changes,
  });
}

test("all native architectures and installation types have isolated versioned URLs", () => {
  const result = manifest();
  assert.equal(result.app_id, "com.molfar.native");
  assert.equal(result.channel, "native-preview");
  assert.deepEqual(
    Object.keys(result.platforms).sort(),
    [...nativeTargets].sort(),
  );
  for (const artifact of Object.values(result.platforms)) {
    assert.match(
      artifact.url,
      /^https:\/\/dl\.example\.test\/native-preview\/0\.16\.0-preview\.2\//,
    );
    assert.ok(artifact.url.includes("%20"));
  }
});
test("a missing Intel Mac or Linux package prevents publishing the feed", () => {
  for (const target of nativeTargets) {
    assert.throws(
      () =>
        manifest({ artifacts: artifacts.filter((a) => a.target !== target) }),
      /Missing native package/,
    );
  }
});
test("duplicate targets, unsigned packages and path traversal are refused", () => {
  assert.throws(
    () => manifest({ artifacts: [...artifacts, artifacts[0]] }),
    /Duplicate/,
  );
  assert.throws(
    () =>
      manifest({
        artifacts: artifacts.map((a, i) => (i ? a : { ...a, signature: "" })),
      }),
    /Missing signature/,
  );
  for (const filename of ["../latest.json", "directory\\latest.json"]) {
    assert.throws(
      () =>
        manifest({
          artifacts: artifacts.map((a, i) => (i ? a : { ...a, filename })),
        }),
      /plain filename/,
    );
  }
});
test("malformed versions, mismatched channels and insecure download bases cannot create native releases", () => {
  for (const version of [
    "v0.16.0",
    "native-v0.16.0-preview.1",
    "0.16.0-beta.1",
    "0.16.0-preview.1/../latest.json",
  ]) {
    assert.throws(() => manifest({ version }), /native version/);
  }
  assert.throws(() => manifest({ version: "2.0.0" }), /preview channel/);
  assert.throws(
    () => manifest({ channel: "stable" }),
    /stable channel/,
  );
  for (const downloadBase of [
    "http://dl.example.test",
    "https://user:secret@dl.example.test",
    "https://dl.example.test?channel=stable",
  ]) {
    assert.throws(() => manifest({ downloadBase }), /HTTPS URL/);
  }
});
test("a stable feed names the stable channel and points at the versioned GitHub release", () => {
  const result = manifest({
    version: "2.0.0",
    channel: "stable",
    downloadBase: nativeDownloadBase("2.0.0"),
  });
  assert.equal(result.channel, "stable");
  for (const artifact of Object.values(result.platforms))
    assert.match(
      artifact.url,
      /^https:\/\/github\.com\/deluminor\/molfar\/releases\/download\/v2\.0\.0\/[^/]+$/,
    );
});
test("feeds never use the previous desktop app's latest.json", () => {
  assert.equal(feedName("stable"), "molfar-native-stable.json");
  assert.equal(feedName("preview"), "molfar-native-preview.json");
  assert.throws(() => feedName("latest"));
  assert.equal(
    nativeEndpoint("stable"),
    "https://github.com/deluminor/molfar/releases/latest/download/molfar-native-stable.json",
  );
});
test("stable and preview versions have separate tags", () => {
  assert.equal(nativeTag("2.0.0"), "v2.0.0");
  assert.equal(nativeTag("2.0.0-preview.3"), "native-v2.0.0-preview.3");
  assert.equal(
    nativeDownloadBase("2.0.0-preview.3"),
    "https://github.com/deluminor/molfar/releases/download/native-v2.0.0-preview.3",
  );
});
test("package versions fit deb, rpm and Windows version resources", () => {
  assert.deepEqual(nativeVersion("2.0.0"), {
    version: "2.0.0",
    base: "2.0.0",
    sequence: null,
    channel: "stable",
    windows: "2.0.0.0",
    deb: "2.0.0",
    rpmRelease: "1",
    description: "MOLFAR desktop workspace for coding agents",
  });
  const preview = nativeVersion("0.16.0-preview.12");
  assert.equal(preview.channel, "preview");
  assert.equal(preview.windows, "0.16.0.12");
  assert.equal(preview.deb, "0.16.0~preview.12");
  assert.equal(preview.rpmRelease, "0.preview.12");
  assert.match(preview.description, /preview/);
  assert.doesNotMatch(nativeVersion("2.0.0").description, /preview/);
  assert.throws(() => nativeVersion("0.16.0-preview.65536"));
  assert.throws(() => nativeVersion("2.0.65536"));
});
