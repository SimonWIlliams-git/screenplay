const { test } = require("node:test");
const fs = require("node:fs");
const path = require("node:path");

const cacheDir = path.join(__dirname, "..", "node_modules", ".cache", "fc-tests");
fs.writeFileSync(path.join(cacheDir, "package.json"), JSON.stringify({ type: "commonjs" }));

const { frontendTestCases } = require(path.join(cacheDir, "tests", "frontend.test.js"));

for (const tc of frontendTestCases) {
  test(tc.name, tc.run);
}
