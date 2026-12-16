#!/usr/bin/env node
// Bir GitHub sürümündeki imzalı paketlerden Tauri güncelleme dosyası (latest.json) üretir
// ve sürüme yükler. Kurulu uygulamalar
//   https://github.com/<depo>/releases/latest/download/latest.json
// adresine bakar; yalnızca yayınlanmış (taslak olmayan) en son sürümün dosyası görünür.
//
// Kullanım: GH_TOKEN=… GH_REPO=sahip/depo node scripts/latest-json.mjs <release_id> <etiket>
//           node scripts/latest-json.mjs --yerel <klasör> <etiket>   (yalnızca dosyayı yazar; test için)
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));

// Tauri güncelleyicisi önce "{os}-{arch}-{paket türü}", sonra "{os}-{arch}" anahtarına bakar.
const TARGETS = [
  { keys: ["windows-x86_64-nsis", "windows-x86_64"], re: /_x64-setup\.exe$/i },
  { keys: ["windows-x86_64-msi"], re: /_x64(_[a-z]{2}-[A-Z]{2})?\.msi$/i },
  { keys: ["darwin-aarch64-app", "darwin-aarch64", "darwin-x86_64-app", "darwin-x86_64"], re: /_universal\.app\.tar\.gz$/i },
  { keys: ["linux-x86_64-appimage", "linux-x86_64"], re: /_amd64\.AppImage$/i },
  { keys: ["linux-x86_64-deb"], re: /_amd64\.deb$/i },
  { keys: ["linux-x86_64-rpm"], re: /\.x86_64\.rpm$/i },
  { keys: ["linux-aarch64-appimage", "linux-aarch64"], re: /_aarch64\.AppImage$/i },
  { keys: ["linux-aarch64-deb"], re: /_arm64\.deb$/i },
  { keys: ["linux-aarch64-rpm"], re: /\.aarch64\.rpm$/i },
];
// Her güncellemede bulunması gereken platformlar (eksikse iş başarısız olur)
const REQUIRED = ["windows-x86_64", "darwin-aarch64", "darwin-x86_64", "linux-x86_64", "linux-aarch64"];

/** Sürüm notları: docs/release-notes.json'daki kayıt, düz metin. */
export function notesText(version) {
  const notes = JSON.parse(readFileSync(root + "docs/release-notes.json", "utf8"));
  const n = notes.find((x) => x.version === version);
  if (!n) return "";
  return [n.title, ...n.sections.flatMap((s) => [`${s.title}:`, ...s.items.map((i) => `• ${i}`)])].join("\n");
}

/**
 * assets: [{ name, signature }] (signature = .sig dosyasının içeriği)
 * downloadBase: indirme adresinin öneki (…/releases/download/<etiket>/)
 */
export function buildLatest(version, assets, downloadBase, pubDate = new Date().toISOString()) {
  const platforms = {};
  for (const t of TARGETS) {
    const a = assets.find((x) => t.re.test(x.name) && x.signature);
    if (!a) continue;
    for (const k of t.keys) platforms[k] = { signature: a.signature.trim(), url: downloadBase + encodeURIComponent(a.name) };
  }
  const missing = REQUIRED.filter((k) => !platforms[k]);
  return { latest: { version, notes: notesText(version), pub_date: pubDate.replace(/\.\d{3}Z$/, "Z"), platforms }, missing };
}

async function gh(path, init = {}) {
  const r = await fetch(`https://api.github.com/${path}`, {
    ...init,
    headers: { Authorization: `Bearer ${process.env.GH_TOKEN}`, Accept: "application/vnd.github+json", ...(init.headers ?? {}) },
  });
  if (!r.ok) throw new Error(`${init.method ?? "GET"} ${path}: ${r.status} ${await r.text()}`);
  return r;
}

async function fromRelease(releaseId, tag) {
  const repo = process.env.GH_REPO;
  const rel = await (await gh(`repos/${repo}/releases/${releaseId}`)).json();
  const all = await (await gh(`repos/${repo}/releases/${releaseId}/assets?per_page=100`)).json();
  const assets = [];
  for (const a of all) {
    const sig = all.find((s) => s.name === `${a.name}.sig`);
    if (!sig) continue;
    const signature = await (await gh(`repos/${repo}/releases/assets/${sig.id}`, { headers: { Accept: "application/octet-stream" } })).text();
    assets.push({ name: a.name, signature });
  }
  const version = tag.replace(/^v/, "");
  const { latest, missing } = buildLatest(version, assets, `https://github.com/${repo}/releases/download/${tag}/`);
  const out = root + "latest.json";
  writeFileSync(out, JSON.stringify(latest, null, 2) + "\n");
  console.log(JSON.stringify(latest, null, 2));
  if (missing.length) {
    console.error(`İmzalı paketi eksik platformlar: ${missing.join(", ")}. latest.json yüklenmedi.`);
    process.exit(1);
  }
  const old = all.find((a) => a.name === "latest.json");
  if (old) await gh(`repos/${repo}/releases/assets/${old.id}`, { method: "DELETE" });
  const upload = rel.upload_url.replace(/\{.*\}$/, "");
  await fetch(`${upload}?name=latest.json`, {
    method: "POST",
    headers: { Authorization: `Bearer ${process.env.GH_TOKEN}`, "Content-Type": "application/json" },
    body: readFileSync(out),
  }).then(async (r) => {
    if (!r.ok) throw new Error(`latest.json yüklenemedi: ${r.status} ${await r.text()}`);
  });
  console.log(`latest.json yüklendi (${Object.keys(latest.platforms).length} platform anahtarı).`);
}

function fromFolder(dir, tag) {
  const names = readdirSync(dir);
  const assets = names.filter((n) => names.includes(`${n}.sig`)).map((name) => ({ name, signature: readFileSync(`${dir}/${name}.sig`, "utf8") }));
  const { latest, missing } = buildLatest(tag.replace(/^v/, ""), assets, `https://example.invalid/${tag}/`);
  writeFileSync(`${dir}/latest.json`, JSON.stringify(latest, null, 2) + "\n");
  console.log(JSON.stringify(latest, null, 2));
  if (missing.length) console.error(`Eksik platformlar: ${missing.join(", ")}`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [a, b, c] = process.argv.slice(2);
  if (a === "--yerel" && b && c) fromFolder(b, c);
  else if (a && b) await fromRelease(a, b);
  else {
    console.error("Kullanım: node scripts/latest-json.mjs <release_id> <etiket> | --yerel <klasör> <etiket>");
    process.exit(1);
  }
}
