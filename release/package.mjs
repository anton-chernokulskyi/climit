import { execFileSync } from "node:child_process";
import {
  readFileSync,
  copyFileSync,
  mkdirSync,
  writeFileSync,
  readdirSync,
  rmSync,
} from "node:fs";
import { resolve, dirname, join } from "node:path";
const v = readFileSync("VERSION", "utf8").trim();
const out = resolve(process.env.CLIMIT_OUT || "packages");
mkdirSync(out, { recursive: true });
const run = (bin, ...args) =>
  execFileSync(bin, args, {
    stdio: "inherit",
    env: { ...process.env, COPYFILE_DISABLE: "1" },
  });
const cli = (target, platform) =>
  run(
    "tar",
    "-czf",
    join(out, "climit-" + v + "-" + platform + ".tar.gz"),
    "-C",
    target,
    "climit",
  );
if (process.platform === "darwin") {
  const app = resolve(
    "target/universal-apple-darwin/release/bundle/macos/Climit.app",
  );
  const bin = app + "/Contents/MacOS/";
  const sign = (path) => run("codesign", "--force", "--sign", "-", path);
  const verify = (path) =>
    run("codesign", "--verify", "--deep", "--strict", path);
  const smoke = (path) =>
    run("node", "tests/smoke.mjs", path + "/Contents/MacOS/climit-desktop");
  const prefix = join(out, "Climit-" + v + "-macOS-universal");
  const targets = ["aarch64", "x86_64"].map(
    (a) => "target/" + a + "-apple-darwin/release",
  );
  for (const [i, t] of targets.entries()) {
    sign(t + "/climit");
    cli(t, "darwin-" + ["arm64", "x64"][i]);
  }
  run(
    "lipo",
    "-create",
    ...targets.map((t) => t + "/climit"),
    "-output",
    "target/universal-apple-darwin/release/climit",
  );
  run(
    "node_modules/.bin/tauri",
    "bundle",
    "--target",
    "universal-apple-darwin",
    "--features",
    "desktop",
    "--bundles",
    "app",
  );
  for (const name of ["climit", "climit-desktop"]) {
    if (
      execFileSync("lipo", ["-archs", bin + name], { encoding: "utf8" })
        .trim()
        .split(" ")
        .sort()
        .join(" ") !== "arm64 x86_64"
    )
      throw Error("Missing Universal slice: " + name);
    sign(bin + name);
  }
  sign(app);
  verify(app);
  process.env.CLIMIT_EXPECT_CHANNEL = "direct";
  run("node", "tests/handoff-upgrade.mjs", bin + "climit");
  smoke(app);
  run("tar", "-czf", prefix + ".app.tar.gz", "-C", dirname(app), "Climit.app");
  const stage = resolve("target/distribution");
  rmSync(stage, { recursive: true, force: true });
  mkdirSync(stage);
  const copy = stage + "/Climit.app";
  run("tar", "-xzf", prefix + ".app.tar.gz", "-C", stage);
  verify(copy);
  run("ln", "-s", "/Applications", stage + "/Applications");
  run(
    "hdiutil",
    "create",
    "-ov",
    "-format",
    "UDZO",
    "-volname",
    "Climit",
    "-srcfolder",
    stage,
    prefix + ".dmg",
  );
  run("hdiutil", "verify", prefix + ".dmg");
  mkdirSync(copy + "/Contents/Resources", { recursive: true });
  writeFileSync(copy + "/Contents/Resources/homebrew", "Managed by Homebrew\n");
  sign(copy);
  verify(copy);
  process.env.CLIMIT_EXPECT_CHANNEL = "brew";
  smoke(copy);
  run(
    "ditto",
    "-c",
    "-k",
    "--norsrc",
    "--noextattr",
    "--noacl",
    "--keepParent",
    copy,
    prefix + "-brew.zip",
  );
} else if (process.platform === "win32") {
  run("node", "tests/handoff-upgrade.mjs", "target/release/climit.exe");
  const folder = "target/release/bundle/nsis";
  const files = readdirSync(folder).filter((n) => n.endsWith(".exe"));
  if (files.length !== 1) throw Error("Expected one NSIS setup");
  copyFileSync(
    join(folder, files[0]),
    join(out, "Climit-" + v + "-windows-x64-setup.exe"),
  );
  run(
    "tar",
    "-a",
    "-cf",
    join(out, "climit-" + v + "-windows-x64.zip"),
    "-C",
    "target/release",
    "climit.exe",
  );
} else {
  run("node", "tests/handoff-upgrade.mjs", "target/release/climit");
  cli("target/release", "linux-" + process.arch);
}
