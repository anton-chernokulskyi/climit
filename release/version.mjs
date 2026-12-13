import { readFileSync as read, writeFileSync as write } from "node:fs";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
const text = (p) => read(p, "utf8");
const run = (bin, ...args) =>
  execFileSync(bin, args, { encoding: "utf8" }).trim();
const repo = "anton-chernokulskyi/climit";
const current = text("VERSION").trim();
const [mode, version = current] = process.argv.slice(2);
assert.match(
  version,
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?:beta|rc)\.[1-9]\d*)?$/,
);
const files = [
  "Cargo.toml",
  "Cargo.lock",
  "package.json",
  "package-lock.json",
  "VERSION",
];
const edits = new Map();
for (const file of files) {
  let s = text(file);
  if (file.endsWith(".json")) {
    const data = JSON.parse(s);
    for (const obj of [data, data.packages?.[""]].filter(Boolean)) {
      assert.equal(obj.version, current, file);
      obj.version = version;
    }
    s = JSON.stringify(data, null, 2) + "\n";
  } else if (file === "VERSION") s = version + "\n";
  else {
    const pattern = /(name = "climit-desktop"\nversion = ")([^"]+)"/;
    assert.equal(s.match(pattern)?.[2], current, file);
    s = s.replace(pattern, (_, prefix) => prefix + version + '"');
  }
  edits.set(file, s);
}
assert.equal(
  JSON.parse(text("tauri.conf.json")).plugins.updater.pubkey,
  text("release/updater.pub").trim(),
);
assert.equal(text("release/checksums.pem"), text("release/tap/checksums.pem"));
assert(text("install-cli.sh").includes(text("release/checksums.pem").trim()));
if (mode === "prepare") {
  for (const [path, data] of edits) write(path, data);
  console.log(
    "Update CHANGELOG.md, review, commit and push before requesting the draft.",
  );
} else {
  assert.equal(version, current);
  assert(
    text("CHANGELOG.md")
      .split("\n")
      .includes("## " + version),
    "Missing release notes",
  );
  if (mode === "release") {
    assert.equal(
      run("git", "status", "--porcelain"),
      "",
      "Working tree must be clean",
    );
    assert.equal(run("git", "branch", "--show-current"), "main");
    process.env.GH_TOKEN = run(
      "gh",
      "auth",
      "token",
      "--hostname",
      "github.com",
      "--user",
      repo.split("/")[0],
    );
    assert.equal(
      run("gh", "api", "user", "--jq", ".login"),
      repo.split("/")[0],
      "Select the personal GitHub account",
    );
    const sha = run("git", "rev-parse", "HEAD");
    assert.equal(
      run("gh", "api", "repos/" + repo + "/commits/main", "--jq", ".sha"),
      sha,
    );
    run(
      "gh",
      "workflow",
      "run",
      "release.yml",
      "--repo",
      repo,
      "--ref",
      "main",
      "-f",
      "version=" + version,
      "-f",
      "revision=" + sha,
    );
    console.log("Requested draft v" + version + " for " + sha);
  } else assert.equal(mode, "check");
}
