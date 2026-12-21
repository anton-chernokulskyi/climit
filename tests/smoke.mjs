import { symlinkSync, readdirSync, readFileSync, mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname, resolve } from "node:path";
import { spawnSync, execFileSync } from "node:child_process";
import assert from "node:assert/strict";
const root = mkdtempSync(join(tmpdir(), "climit-"));
const env = {
  ...process.env,
  CLIMIT_HOME: join(root, "store"),
  CLAUDE_CONFIG_DIR: join(root, "claude"),
  CLIMIT_GEMINI_HOME: join(root,"gemini"),
  CLIMIT_AGY_BIN: join(root,"no-live-agy"),
  CODEX_HOME: join(root, "codex"),
};
delete env.CLAUDE_USAGE_GUARD_CONFIG;
const t = Math.floor(Date.now() / 1000);
try {
  for (const [path, p] of [
    [env.CLAUDE_CONFIG_DIR, 55],
    [join(env.CODEX_HOME, "climit"), 32],
  ]) {
    mkdirSync(path, { recursive: true });
    writeFileSync(
      join(path, "usage.json"),
      JSON.stringify({
        at: t,
        api_at: t,
        seven_day: { used_percentage: p, resets_at: t + 200000 },
        five_hour: p===55?undefined:{ used_percentage: p - 14, resets_at: t + 3600 },
        source: "demo",
      }),
    );
  }
  const cache = join(env.CLAUDE_CONFIG_DIR, "usage-guard");
  mkdirSync(cache, { recursive: true });
  writeFileSync(join(cache,"config.json"), JSON.stringify({notify:false}));
  const agy=join(env.CLIMIT_GEMINI_HOME,"climit");
  mkdirSync(agy,{recursive:true});
  writeFileSync(join(agy,"refresh.json"),JSON.stringify({checked:t}));
  writeFileSync(
    join(agy, "usage.json"),
    JSON.stringify({
      groups: ["gemini", "3p"].map((id) => ({
        id, name: id, at: t,
        seven_day: { used_percentage: id === "gemini" ? 0 : 12, resets_at: t + 200000 },
        five_hour: { used_percentage: id === "gemini" ? 0 : 3, resets_at: t + 3600 },
      })),
    }),
  );
  const cli = resolve(dirname(process.argv[2]), process.platform === "win32" ? "climit.exe" : "climit");
  const run = (...args) => execFileSync(cli, args, { env, encoding: "utf8", timeout: 10000 });
  assert.equal(run("version").trim(), "climit " + readFileSync(new URL("../VERSION", import.meta.url), "utf8").trim());
  if (process.platform === "win32") {
    const repo = join(root, "checkout");
    mkdirSync(join(repo, ".git"), { recursive: true });
    symlinkSync(repo, join(env.CLIMIT_GEMINI_HOME, "config"), "junction");
    const result = spawnSync(cli, ["agy", "install", "hook"], { env, encoding: "utf8", timeout: 10000 });
    assert.equal(result.status, 1, result.stderr);
    assert.match(result.stderr, /reparse point|Git worktrees/i);
    assert.deepEqual(readdirSync(repo), [".git"]);
    rmSync(join(env.CLIMIT_GEMINI_HOME, "config"), { recursive: true });
  }
  if (process.platform === "darwin") {
    const link = join(root, "brew bin's", "climit");
    mkdirSync(dirname(link));
    symlinkSync(cli, link);
    for (const [first, second] of [[cli, link], [link, cli]]) {
      const call = (path, ...args) =>
        execFileSync(path, args, { env, encoding: "utf8", timeout: 10000 });
      for (const provider of ["claude", "codex", "agy"]) {
        for (const kind of ["hook", "status"]) {
          call(first, provider, "install", kind);
          assert.equal(JSON.parse(call(second, provider, "doctor")).integration[kind], true);
          call(second, provider, "uninstall", kind);
          assert.equal(JSON.parse(call(first, provider, "doctor")).integration[kind], false);
        }
      }
    }
  }
  const folder = join(root, "empty parent", "example project");
  mkdirSync(folder,{recursive:true});
  env.CLIMIT_SMOKE_FOLDER = folder;
  writeFileSync(join(folder, "prompt.md"), "From file {id}");
  const fixture = (args, input) => execFileSync(cli, args, {cwd:folder,env,input,encoding:"utf8",timeout:10000});
  fixture(["codex","handoff"]);
  const [{id}] = JSON.parse(fixture(["handoff","list"]));
  fixture(["handoff","save",id], "Saved fixture summary");
  fixture(["claude","checkpoint"]);
  const hooks = join(env.CODEX_HOME, "hooks.json");
  const foreign = { hooks: { PreToolUse: [{ hooks: [{ command: "foreign" }] }] } };
  writeFileSync(hooks, JSON.stringify(foreign));
  run("codex", "install", "hook");
  run("codex", "install", "hook");
  const entries = JSON.parse(readFileSync(hooks)).hooks.PreToolUse;
  assert.equal(entries.length, 2);
  const command = entries[1].hooks[0].command;
  assert.match(command, / codex hook$/);
  const usage = join(env.CODEX_HOME, "climit", "usage.json");
  const low = readFileSync(usage);
  writeFileSync(usage, JSON.stringify({at:t, seven_day:{used_percentage:98,resets_at:t+3600}}));
  const result = spawnSync(command, {env, cwd:root, shell:true, input:"{}",encoding:"utf8",timeout:10000});
  assert.equal(result.status, 0, result.stderr);
  assert.equal(JSON.parse(result.stdout).hookSpecificOutput.permissionDecision,"deny");
  writeFileSync(usage,low);
  run("codex","uninstall","hook");
  assert.deepEqual(JSON.parse(readFileSync(hooks)),foreign);
  for (const [damaged, unavailable, guarded] of [[null, false], [null, true], [null, false, true], ["{", false], ['{"hooks":42}', false]]) {
    const claudeUsage = join(env.CLAUDE_CONFIG_DIR, "usage.json");
    const sample = JSON.parse(readFileSync(claudeUsage));
    sample.models = damaged ? [] : [
      { name: "Fable", used_percentage: 81, resets_at: t + 160000 },
      { name: "Long model display name", used_percentage: 0, resets_at: t + 190000 },
    ];
    if (!damaged && !unavailable) sample.models.push({ name: "Opus", used_percentage: 89.6, resets_at: t + 200000 });
    writeFileSync(claudeUsage, JSON.stringify(sample));
    writeFileSync(join(cache, "refresh.json"), JSON.stringify(unavailable ? {retry:t+600} : {checked:t}));
    writeFileSync(join(agy, "refresh.json"), JSON.stringify({
      checked: t, error: unavailable ? "Fixture unavailable" : undefined,
    }));
    if (guarded) run("codex", "install", "hook");
    if (damaged) writeFileSync(join(env.CODEX_HOME, "config.toml"), 'broken = "FIXTURE_PRIVATE" extra');
    if (damaged) writeFileSync(hooks, damaged);
    const args = ["--smoke-test"];
    if (env.CLIMIT_EXPECT_CHANNEL) args.push("--expect-channel="+env.CLIMIT_EXPECT_CHANNEL);
    if (unavailable) args.push("--expect-source-error");
    if (damaged) args.push("--expect-hook-error");
    const output = spawnSync(process.argv[2], args, {
      env,
      timeout: 20000,
      encoding: "utf8",
    });
    if (output.error) throw output.error;
    assert.equal(output.status, 32, output.stderr);
    assert.equal(readFileSync(join(folder, "prompt.md"), "utf8"), "From file {id}");
    if (guarded) run("codex", "uninstall", "hook");
    if (damaged) assert.equal(readFileSync(hooks, "utf8"), damaged);
    console.log("Climit webview OK", { damaged, unavailable });
  }
} finally {
  rmSync(root, { recursive: true, force: true });
}
