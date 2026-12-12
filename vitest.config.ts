import { defineConfig } from "vitest/config";

const windows = process.platform === "win32";

export default defineConfig({
  test: {
    environment: "node",
    include: ["scripts/**/*.test.mjs"],
    // Native GPUI script tests use node:test and run through `npm run native:test:dev`.
    exclude: ["**/node_modules/**", "scripts/*native*.test.mjs", "scripts/native-release/**/*.test.mjs"],
    setupFiles: ["scripts/test/isolate-git-env.mjs"],
    restoreMocks: true,
    // Git fixture suites (scripts/upstream) spawn real git processes. On Windows
    // runners under parallel load they exceed the default 5s budget.
    testTimeout: windows ? 30_000 : 5_000,
    hookTimeout: windows ? 30_000 : 10_000,
  },
});
