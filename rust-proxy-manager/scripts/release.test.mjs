import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve, sep } from "node:path";
import { createManifest, releaseVersion } from "./release.mjs";
const options = { version: "0.1.3", tag: "v0.1.3", repository: "hieuknguyen/RouteLab", filename: "RouteLab_0.1.3_x64-setup.exe", signature: Buffer.from("signed updater fixture").toString("base64"), notes: "Release notes", now: new Date("2026-12-10T00:00:00Z") };
test("manifest uses the signed Windows asset of the exact release", () => {
  const m = createManifest(options);
  assert.equal(m.version, "0.1.3");
  assert.equal(m.platforms["windows-x86_64"].url, "https://github.com/hieuknguyen/RouteLab/releases/download/v0.1.3/RouteLab_0.1.3_x64-setup.exe");
  assert.equal(m.platforms["windows-x86_64"].signature, options.signature);
  assert.equal(m.pub_date, options.now.toISOString());
  assert.equal(m.notes, "Release notes");
});
test("rejects missing signatures, wrong versions/binaries, and invalid repositories", () => {
  for (const change of [{ signature: "" }, { signature: "bad signature!" }, { tag: "v0.1.4" }, { version: "0.1.3-beta.1" }, { filename: "other.exe" }, { repository: "owner/repo/../other" }]) assert.throws(() => createManifest({ ...options, ...change }));
});
test("release cannot proceed with inconsistent app versions or a wrong tag", t => {
  const dir = mkdtempSync(join(tmpdir(), "routelab-release-test-"));
  t.after(() => { assert.ok(resolve(dir).startsWith(resolve(tmpdir()) + sep)); rmSync(dir, { recursive: true, force: true }); });
  mkdirSync(join(dir, "src-tauri"));
  writeFileSync(join(dir, "package.json"), JSON.stringify({ version: "0.1.3" }));
  writeFileSync(join(dir, "src-tauri/tauri.conf.json"), JSON.stringify({ version: "0.1.3" }));
  writeFileSync(join(dir, "src-tauri/Cargo.toml"), '[package]\nversion = "0.1.3"\n');
  assert.equal(releaseVersion(dir, "v0.1.3"), "0.1.3");
  assert.throws(() => releaseVersion(dir, "v0.1.4"));
  writeFileSync(join(dir, "src-tauri/Cargo.toml"), '[package]\nversion = "0.1.2"\n');
  assert.throws(() => releaseVersion(dir, "v0.1.3"));
});
