import { readFileSync, writeFileSync, readdirSync } from "node:fs";
import { resolve, join } from "node:path";
import { fileURLToPath } from "node:url";

export const appRoot = resolve(fileURLToPath(new URL("..", import.meta.url)));
export function releaseVersion(root, tag) {
  const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
  const tauri = JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8"));
  const cargo = readFileSync(join(root, "src-tauri/Cargo.toml"), "utf8").match(/^version\s*=\s*"([^"]+)"/m)?.[1];
  if (!/^\d+\.\d+\.\d+$/.test(pkg.version) || tauri.version !== pkg.version || cargo !== pkg.version) throw new Error("App versions must match across package.json, Cargo.toml and tauri.conf.json");
  if (tag !== `v${pkg.version}`) throw new Error(`Release tag must be v${pkg.version}`);
  return pkg.version;
}
export function createManifest({ version, repository, tag, filename, signature, notes = "", now = new Date() }) {
  if (!/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(repository)) throw new Error("Invalid GitHub repository");
  if (!/^\d+\.\d+\.\d+$/.test(version) || tag !== `v${version}`) throw new Error("Version and tag do not match");
  if (filename !== `RouteLab_${version}_x64-setup.exe`) throw new Error("Unexpected Windows installer filename");
  if (!signature.trim() || !/^[A-Za-z0-9+/=\r\n]+$/.test(signature.trim())) throw new Error("Missing or malformed updater signature");
  return { version, notes, pub_date: now.toISOString(), platforms: {
    "windows-x86_64": { signature: signature.trim(), url: `https://github.com/${repository}/releases/download/${tag}/${encodeURIComponent(filename)}` },
  } };
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const value = name => { const i = args.indexOf(name); if (i < 0 || !args[i + 1]) throw new Error(`Missing ${name}`); return args[i + 1]; };
  const tag = value("--tag"), version = releaseVersion(appRoot, tag);
  if (args.includes("--check")) console.log(`Release version verified: ${tag}`);
  else {
    const bundle = resolve(value("--bundle")), filename = `RouteLab_${version}_x64-setup.exe`;
    if (!readdirSync(bundle).includes(filename)) throw new Error(`Missing ${filename}`);
    const manifest = createManifest({ version, repository: value("--repo"), tag, filename,
      signature: readFileSync(join(bundle, `${filename}.sig`), "utf8"), notes: readFileSync(join(appRoot, "RELEASE_NOTES.md"), "utf8") });
    writeFileSync(join(bundle, "latest.json"), JSON.stringify(manifest, null, 2) + "\n");
    console.log(`Created updater manifest for ${tag}`);
  }
}
