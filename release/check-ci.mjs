// Reuse only the ordinary test workflow for this exact push to main.
// The release workflow always builds and tests its own packages.
import { execFileSync } from "node:child_process";
import { appendFileSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";
import { pathToFileURL } from "node:url";

export async function reusePush(repo, sha, get, wait = sleep) {
  const api = `repos/${repo}/actions`;
  const { workflow_runs } = get(
    `${api}/workflows/test.yml/runs?event=push&branch=main&head_sha=${sha}&per_page=1`,
  );
  let run = workflow_runs[0];
  if (!run) return false;
  const id = run.id;
  for (;;) {
    if (
      run.id !== id ||
      run.path !== ".github/workflows/test.yml" ||
      run.head_repository?.full_name !== repo ||
      run.head_branch !== "main" ||
      run.head_sha !== sha ||
      run.event !== "push"
    ) throw Error("Unexpected CI run identity");
    console.log(`Push checks ${id} · ${run.conclusion || run.status}`);
    if (run.status === "completed") {
      if (run.conclusion === "success") return true;
      if (["cancelled", "skipped"].includes(run.conclusion)) return false;
      throw Error(`Push checks did not pass (${run.conclusion})`);
    }
    await wait(20000);
    run = get(`${api}/runs/${id}`);
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { GITHUB_REPOSITORY, GITHUB_SHA, GITHUB_OUTPUT } = process.env;
  const reuse = await reusePush(GITHUB_REPOSITORY, GITHUB_SHA, (path) =>
    JSON.parse(execFileSync("gh", ["api", path], { encoding: "utf8", timeout: 30000 })),
  );
  appendFileSync(GITHUB_OUTPUT, `reuse=${reuse}\n`);
}
