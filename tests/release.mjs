// Test signed releases in a disposable profile with temporary signing keys.
import { execFileSync } from "node:child_process";
import {
  mkdtempSync,
  readFileSync,
  writeFileSync,
  mkdirSync,
  cpSync,
  symlinkSync,
  rmSync,
  existsSync,
} from "node:fs";
import { resolve, join } from "node:path";
import { tmpdir } from "node:os";
import assert from "node:assert/strict";
const root = mkdtempSync(join(tmpdir(), "climit-release-"));
const p = (f) => join(root, f);
const read = (f) => readFileSync(p(f), "utf8");
const write = (f, s, mode = 0o600) => writeFileSync(p(f), s, { mode });
const env = {
  ...process.env,
  CARGO_TARGET_DIR: p("target"),
  CLIMIT_HOME: p("store"),
  CLIMIT_BIN_DIR: p("my bin"),
  CODEX_HOME: p("codex"),
  CLIMIT_GEMINI_HOME: p("gemini"),
  CLIMIT_AGY_BIN: p("not-found"),
  CLAUDE_CONFIG_DIR: p("claude"),
};
delete env.CLAUDE_USAGE_GUARD_CONFIG;
const run = (bin, ...args) =>
  execFileSync(bin, args, {
    cwd: root,
    env,
    encoding: "utf8",
    stdio: "pipe",
  }).trim();
const cli = (...args) => run(p("my bin/climit"), ...args);
try {
  for (const name of [
    "release",
    "tests/tap.rb",
    "install-cli.sh",
    "tauri.conf.json",
    "CHANGELOG.md",
    "Cargo.toml",
    "Cargo.lock",
    "package-lock.json",
    "package.json",
    "VERSION",
    "build.rs",
    "native",
  ])
    cpSync(name, p(name), { recursive: true });
  symlinkSync(resolve("node_modules"), p("node_modules"));
  run("openssl", "genrsa", "-out", "key", "2048");
  const original = read("release/checksums.pem");
  run(
    "openssl",
    "rsa",
    "-in",
    "key",
    "-pubout",
    "-out",
    "release/checksums.pem",
  );
  write(
    "install-cli.sh",
    read("install-cli.sh").replace(
      original.trim(),
      read("release/checksums.pem").trim(),
    ),
  );
  write("release/tap/checksums.pem", read("release/checksums.pem"));
  run(
    "node_modules/.bin/tauri",
    "signer",
    "generate",
    "--ci",
    "-w",
    "updater.key",
  );
  write("release/updater.pub", read("updater.key.pub"));
  const config = JSON.parse(read("tauri.conf.json"));
  config.plugins.updater.pubkey = read("updater.key.pub").trim();
  write("tauri.conf.json", JSON.stringify(config));
  env.CHECKSUMS_PRIVATE_KEY = read("key");
  env.TAURI_SIGNING_PRIVATE_KEY = read("updater.key");
  const make = (v) => {
    run("node", "release/version.mjs", "prepare", v);
    write("CHANGELOG.md", "# Test\n\n## " + v + "\n\nFixtures only.\n");
    run("node", "release/version.mjs", "check", v);
    run("cargo", "build", "--offline", "--locked", "--bin", "climit");
    mkdirSync(p(v));
    for (const name of [
      "macOS-universal.dmg",
      "macOS-universal.app.tar.gz",
      "macOS-universal-brew.zip",
      "windows-x64-setup.exe",
    ])
      write(v + "/Climit-" + v + "-" + name, name);
    write(v + "/climit-" + v + "-windows-x64.zip", "sample");
    for (const arch of [
      "linux-x64",
      "linux-arm64",
      "darwin-x64",
      "darwin-arm64",
    ]) {
      run(
        "tar",
        "-czf",
        v + "/climit-" + v + "-" + arch + ".tar.gz",
        "-C",
        p("target/debug"),
        "climit",
      );
    }
    run("node", "release/sign.mjs", v);
    const manifest = v + "/latest.json";
    const original = read(manifest);
    const notes = run("node", "release/github-notes.mjs", manifest);
    const link = "**[Latest README and screenshots](https://github.com/anton-chernokulskyi/climit/blob/main/README.md)**";
    assert.equal(notes, link + "\n\nFixtures only.");
    assert.equal(read(manifest), original);
    write("repeat.json", JSON.stringify({ notes }));
    assert.equal(run("node", "release/github-notes.mjs", "repeat.json"), notes);
    env.FIXTURE = p(v);
    if (v.includes("-")) {
      assert.throws(() => run("ruby", "release/tap/update.rb", v), /Expected one stable version/);
      assert(!existsSync(p("Formula/climit-cli.rb")));
      return;
    }
    run("ruby", "release/tap/update.rb", v);
    run("ruby", "-c", "Casks/climit.rb");
    run("ruby", "-c", "Formula/climit-cli.rb");
    assert(read("Casks/climit.rb").includes('version "' + v + '"'));
    env.FIXTURE = p(v);
  };
  mkdirSync(p("mock"));
  write(
    "mock/curl",
    '#!/bin/sh\nwhile [ "$1" != -o ]; do url=$1; shift; done\ncp "$FIXTURE/${url##*/}" "$2"\n',
    0o755,
  );
  env.PATH = p("mock") + ":" + env.PATH;
  make("1.0.0-beta.1");
  const install = (...args) => run("sh", "install-cli.sh", ...args);
  assert.throws(() => install(), /Missing or ambiguous release/);
  make("1.0.0");
  run("ruby", "tests/tap.rb");
  install();
  assert.throws(() => install());
  assert.equal(cli("version"), "climit 1.0.0");
  mkdirSync(p("codex"), { recursive: true });
  const foreign = {
    hooks: { PreToolUse: [{ hooks: [{ command: "foreign" }] }] },
  };
  write("codex/hooks.json", JSON.stringify(foreign));
  for (const name of ["claude", "codex", "agy"]) cli(name, "install", "hook");
  cli("checkpoint");
  const list = cli("handoff", "list");
  mkdirSync(p("codex/climit"), { recursive: true });
  write("codex/climit/history.json", "[[123,4,567]]");
  make("1.0.1");
  run("dash", "install-cli.sh", "--upgrade");
  assert.equal(cli("version"), "climit 1.0.1");
  for (const name of ["claude", "codex", "agy"]) {
    assert.equal(JSON.parse(cli(name, "doctor")).integration.hook, true);
    cli(name, "uninstall", "hook");
  }
  assert.deepEqual(JSON.parse(read("codex/hooks.json")), foreign);
  env.FIXTURE = p("1.0.0");
  assert.throws(() => install("--upgrade"));
  env.FIXTURE = p("1.0.1");
  const os = process.platform === "darwin" ? "darwin" : "linux";
  write(
    "1.0.1/climit-1.0.1-" + os + "-" + process.arch + ".tar.gz",
    "tampered",
  );
  assert.throws(() => install("--upgrade"));
  assert.equal(cli("version"), "climit 1.0.1");
  write("1.0.1/SHA256SUMS", "tampered");
  assert.throws(() => install("--upgrade"));
  assert.throws(() => run("ruby", "release/tap/update.rb", "1.0.1"));
  assert.equal(cli("handoff", "list"), list);
  install("--uninstall");
  assert.equal(read("codex/climit/history.json"), "[[123,4,567]]");
  assert(!existsSync(p("my bin/climit")));
  console.log("Signed upgrade, rollback refusal, tap and uninstall OK");
} catch (e) {
  console.error(e.stderr?.toString() || e.message);
  throw e;
} finally {
  rmSync(root, { recursive: true, force: true });
}
