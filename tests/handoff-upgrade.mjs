// Frozen Beta 3 checkpoint layout. Only machine-specific paths vary.
// Keep this independent of the current writer when adding newer formats.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve, toNamespacedPath } from "node:path";

const cli = resolve(process.argv[2]);
const temp = realpathSync.native(mkdtempSync(join(tmpdir(), "climit-upgrade-")));
const summary = "# Next steps\n\nCheck the release notes.\n";

function verify(custom) {
  const home = join(temp, custom ? "custom" : "default");
  const base = join(home, ".climit");
  const root = custom ? join(home, "My notes") : join(base, "handoffs");
  mkdirSync(base, { recursive: true });
  const expected = new Map();
  function save(path, text) {
    writeFileSync(path, text);
    expected.set(path, text);
  }
  if (custom) save(join(base, "config.json"), JSON.stringify({
    handoff: { output_dir: root }, unrelated: "preserve",
  }));
  function run(cwd, args, input = "") {
    return execFileSync(cli, args, {
      cwd, input, encoding: "utf8", timeout: 10000,
      env: { ...process.env, HOME: home, USERPROFILE: home, CLIMIT_HOME: base },
    });
  }
  const projects = ["first project", "second project"].map((name, i) => {
    const cwd = join(home, name);
    mkdirSync(cwd);
    const project = toNamespacedPath(realpathSync.native(cwd));
    const hash = createHash("sha256").update(JSON.stringify(project)).digest("hex").slice(0, 24);
    const id = ["d415869f84023da6d7b53845", "6f05b8628feb7d36ff6fc45d"][i];
    const dir = join(root, hash, id);
    mkdirSync(dir, { recursive: true });
    const record = {
      branch: null, changes: null, commit: null, created_at: 1797362208 + i,
      event: "checkpoint", id, manual: true, product: "codex", project,
      summary_path: join(dir, "summary.md"),
    };
    save(join(dir, "snapshot.json"), JSON.stringify(record, null, 2));
    if (!i) save(record.summary_path, summary);
    return { cwd, project, id, ready: !i };
  });
  const list = () => JSON.parse(run(home, ["handoff", "list", "--all"]));
  const before = list();
  assert.equal(before.length, 2);
  for (const { cwd, project, id, ready } of projects) {
    const row = before.find((r) => r.id === id);
    assert.equal(row.project, project);
    assert.equal(row.ready, ready);
    const doc = run(cwd, ["handoff", "export", id]);
    assert.ok(doc.includes(ready ? summary : "Technical snapshot only"));
    const response = JSON.parse(run(home, ["desktop-bridge"],
      JSON.stringify({ op: "records", folder: project, id })));
    assert.equal(response.data.summary, ready ? summary : null);
  }
  assert.deepEqual(list(), before);
  for (const [file, text] of expected) assert.equal(readFileSync(file, "utf8"), text);
}
try {
  verify(false);
  verify(true);
  console.log("Beta 3 handoff compatibility OK (default and custom folders)");
} finally {
  rmSync(temp, { recursive: true, force: true });
}
