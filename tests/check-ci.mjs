import test from "node:test";
import assert from "node:assert/strict";
import { reusePush } from "../release/check-ci.mjs";

const repo = "owner/climit";
const sha = "a".repeat(40);
const push = {
  id: 123,
  path: ".github/workflows/test.yml",
  head_repository: { full_name: repo },
  head_branch: "main",
  head_sha: sha,
  event: "push",
  status: "completed",
  conclusion: "success",
};
const check = (...runs) =>
  reusePush(repo, sha, (path) => {
    if (path.includes("/workflows/")) {
      assert.equal(path, `repos/${repo}/actions/workflows/test.yml/runs?event=push&branch=main&head_sha=${sha}&per_page=1`);
      return { workflow_runs: runs.splice(0, 1) };
    }
    assert.equal(path, `repos/${repo}/actions/runs/123`);
    return runs.shift();
  }, async () => {});
const active = { ...push, status: "in_progress", conclusion: null };

test("reuse successful checks and wait for an active push", async () => {
  assert.equal(await check(push), true);
  assert.equal(await check(active, push), true);
});

test("run fresh checks for absent, skipped and superseded pushes", async () => {
  assert.equal(await check(), false);
  assert.equal(await check({ ...push, conclusion: "skipped" }), false);
  assert.equal(await check(active, { ...push, conclusion: "cancelled" }), false);
});

test("failed checks and unrelated runs cannot authorize signing", async () => {
  await assert.rejects(check(active, { ...push, conclusion: "failure" }), /did not pass/);
  for (const change of [
    { id: 2 }, { head_sha: "other" }, { head_branch: "feature" },
    { event: "pull_request" }, { head_repository: { full_name: "fork/climit" } },
    { path: ".github/workflows/other.yml" },
  ]) await assert.rejects(check(active, { ...push, ...change }), /identity/);
});
