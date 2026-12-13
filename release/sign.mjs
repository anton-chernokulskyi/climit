import { createHash, createPublicKey, verify, sign } from "node:crypto";
import {
  readFileSync as read,
  writeFileSync as write,
  readdirSync,
} from "node:fs";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import { join } from "node:path";
const version = read("VERSION", "utf8").trim();
const repo = "anton-chernokulskyi/climit";
const dir = process.argv[2] || "packages";
const mac = "Climit-" + version + "-macOS-universal";
const windows = "Climit-" + version + "-windows-x64-setup.exe";
const expected = [
  mac + ".dmg",
  mac + ".app.tar.gz",
  mac + "-brew.zip",
  windows,
  "climit-" + version + "-windows-x64.zip",
  ...["linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64"].map(
    (t) => "climit-" + version + "-" + t + ".tar.gz",
  ),
];
assert.deepEqual(readdirSync(dir).sort(), expected.sort());
const url = (name) =>
  "https://github.com/" + repo + "/releases/download/v" + version + "/" + name;
function signed(name) {
  const path = join(dir, name);
  execFileSync(
    "node_modules/.bin/tauri",
    ["signer", "sign", "--app-version", version, path],
    {
      env: {
        PATH: process.env.PATH,
        HOME: process.env.HOME,
        TAURI_SIGNING_PRIVATE_KEY: process.env.TAURI_SIGNING_PRIVATE_KEY,
        TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "",
      },
      stdio: ["ignore", "ignore", "inherit"],
    },
  );
  const signature = read(path + ".sig", "utf8").trim();
  const lines = (data) =>
    Buffer.from(data, "base64").toString().trim().split("\n");
  const [, encoded, comment, global] = lines(signature);
  const raw = Buffer.from(encoded, "base64");
  const publicBytes = Buffer.from(
    lines(read("release/updater.pub", "utf8"))[1],
    "base64",
  );
  const key = createPublicKey({
    format: "der",
    type: "spki",
    key: Buffer.concat([
      Buffer.from("302a300506032b6570032100", "hex"),
      publicBytes.subarray(10),
    ]),
  });
  assert.equal(raw.subarray(0, 2).toString(), "ED");
  assert.deepEqual(raw.subarray(2, 10), publicBytes.subarray(2, 10));
  assert(
    verify(
      null,
      createHash("blake2b512").update(read(path)).digest(),
      key,
      raw.subarray(10),
    ),
  );
  const trusted = comment.replace(/^trusted comment: /, "");
  assert(trusted.split("\t").includes("version:" + version));
  assert(
    verify(
      null,
      Buffer.concat([raw.subarray(10), Buffer.from(trusted)]),
      key,
      Buffer.from(global, "base64"),
    ),
  );
  return { url: url(name), signature };
}
const darwin = signed(mac + ".app.tar.gz");
const notes = read("CHANGELOG.md", "utf8")
  .split("## " + version + "\n")[1]
  .split("\n## ")[0]
  .trim();
const manifest = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    "darwin-aarch64": darwin,
    "darwin-x86_64": darwin,
    "windows-x86_64": signed(windows),
  },
};
write(join(dir, "latest.json"), JSON.stringify(manifest, null, 2) + "\n");
const sums = readdirSync(dir)
  .sort()
  .map(
    (f) =>
      createHash("sha256")
        .update(read(join(dir, f)))
        .digest("hex") +
      "  " +
      f +
      "\n",
  )
  .join("");
const signature = sign(
  "sha256",
  Buffer.from(sums),
  process.env.CHECKSUMS_PRIVATE_KEY,
);
assert(
  verify("sha256", Buffer.from(sums), read("release/checksums.pem"), signature),
);
write(join(dir, "SHA256SUMS"), sums);
write(join(dir, "SHA256SUMS.sig"), signature);
