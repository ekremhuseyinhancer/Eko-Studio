#!/usr/bin/env node
// Sürüm numarası tek yerden gelir: package.json.
//   tauri.conf.json  → "version": "../package.json" (Tauri package.json'dan okur)
//   MSIX             → scripts/make-msix.ps1 package.json'dan okur (a.b.c.0)
//   Site / Hakkında  → vite.config.ts package.json'dan okur
//   Cargo.toml       → [workspace.package] version bu betikle eşitlenir
//
// Kullanım:
//   node scripts/surum.mjs 0.3.0          Sürümü değiştirir (package.json, package-lock.json,
//                                         Cargo.toml, Cargo.lock) ve docs/release-notes.json'a
//                                         doldurulacak bir kayıt ekler.
//   node scripts/surum.mjs kontrol        Hepsi aynı mı, yama notu yazılmış mı?
//   node scripts/surum.mjs kontrol v0.3.0 Ayrıca etiket sürümle aynı mı?
//   node scripts/surum.mjs notlar 0.3.0   O sürümün notlarını Markdown olarak yazar (GitHub sürüm metni).
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const path = (p) => root + p;
const read = (p) => readFileSync(path(p), "utf8");
const json = (p) => JSON.parse(read(p));
const writeJson = (p, v) => writeFileSync(path(p), JSON.stringify(v, null, 2) + "\n");
const SEMVER = /^\d+\.\d+\.\d+$/;
const CRATES = ["eko-core", "eko-web", "eko-studio"];
const NOTES = "docs/release-notes.json";

function cargoVersion() {
  const m = read("Cargo.toml").match(/\[workspace\.package\][^[]*?\nversion = "([^"]+)"/);
  return m?.[1];
}
function lockVersions() {
  const lock = read("Cargo.lock");
  return Object.fromEntries(CRATES.map((c) => [c, lock.match(new RegExp(`\\[\\[package\\]\\]\\nname = "${c}"\\nversion = "([^"]+)"`))?.[1]]));
}

function check(tag) {
  const errors = [];
  const v = json("package.json").version;
  if (!SEMVER.test(v)) errors.push(`package.json sürümü a.b.c biçiminde değil: ${v}`);
  const lock = json("package-lock.json");
  if (lock.version !== v || lock.packages?.[""]?.version !== v) errors.push(`package-lock.json sürümü ${lock.version}, package.json ${v}`);
  const conf = json("src-tauri/tauri.conf.json");
  if (conf.version !== "../package.json") errors.push(`tauri.conf.json "version" alanı "../package.json" olmalı (şu an ${conf.version})`);
  const cv = cargoVersion();
  if (cv !== v) errors.push(`Cargo.toml [workspace.package] sürümü ${cv}, package.json ${v}`);
  for (const [c, lv] of Object.entries(lockVersions())) if (lv !== v) errors.push(`Cargo.lock'ta ${c} sürümü ${lv}, package.json ${v}`);
  if (tag && tag.replace(/^v/, "") !== v) errors.push(`Etiket ${tag} ama package.json sürümü ${v}`);
  let notes = [];
  try {
    notes = json(NOTES);
  } catch (e) {
    errors.push(`${NOTES} okunamadı: ${e.message}`);
  }
  const note = notes.find?.((n) => n.version === v);
  if (!note) errors.push(`${NOTES} içinde ${v} için yama notu yok`);
  else {
    if (notes[0] !== note) errors.push(`${NOTES}: en yeni sürüm (${v}) listenin başında olmalı`);
    if (!/^\d{4}-\d{2}-\d{2}$/.test(note.date)) errors.push(`${NOTES}: ${v} tarihi YYYY-AA-GG olmalı`);
    const items = (note.sections ?? []).flatMap((s) => s.items ?? []);
    if (!note.title?.trim() || note.title.includes("TODO") || !items.length || items.some((i) => !i.trim() || i.includes("TODO")))
      errors.push(`${NOTES}: ${v} notları doldurulmamış (başlık ve en az bir madde gerekli, TODO kalmamalı)`);
  }
  if (errors.length) {
    console.error("Sürüm denetimi başarısız:\n - " + errors.join("\n - "));
    process.exit(1);
  }
  console.log(`Sürüm ${v}: package.json, package-lock.json, tauri.conf.json, Cargo.toml, Cargo.lock ve yama notları uyumlu${tag ? `; etiket ${tag}` : ""}.`);
}

function setVersion(v) {
  if (!SEMVER.test(v)) {
    console.error(`Sürüm a.b.c biçiminde olmalı (ör. 0.3.0), verilen: ${v}`);
    process.exit(1);
  }
  const pkg = json("package.json");
  pkg.version = v;
  writeJson("package.json", pkg);
  const lock = json("package-lock.json");
  lock.version = v;
  if (lock.packages?.[""]) lock.packages[""].version = v;
  writeJson("package-lock.json", lock);
  writeFileSync(path("Cargo.toml"), read("Cargo.toml").replace(/(\[workspace\.package\][^[]*?\nversion = ")[^"]+(")/, `$1${v}$2`));
  let cl = read("Cargo.lock");
  for (const c of CRATES) cl = cl.replace(new RegExp(`(\\[\\[package\\]\\]\\nname = "${c}"\\nversion = ")[^"]+(")`), `$1${v}$2`);
  writeFileSync(path("Cargo.lock"), cl);
  const notes = json(NOTES);
  if (!notes.some((n) => n.version === v)) {
    notes.unshift({
      version: v,
      date: new Date().toISOString().slice(0, 10),
      title: "TODO: bu sürümün kısa başlığı",
      sections: [
        { title: "Yeni", items: ["TODO: yenilik"] },
        { title: "Düzeltmeler", items: ["TODO: düzeltme"] },
      ],
    });
    writeJson(NOTES, notes);
    console.log(`${NOTES}: ${v} için kayıt eklendi; TODO yazan yerleri Türkçe notlarla doldurun (boş bölümleri silin).`);
  }
  console.log(`Sürüm ${v} olarak ayarlandı. Sonra: notları doldurun, "npm run surum:kontrol", commit, "git tag v${v}" ve "git push origin v${v}".`);
}

function notesMarkdown(v) {
  const note = json(NOTES).find((n) => n.version === v.replace(/^v/, ""));
  if (!note) {
    console.error(`${NOTES} içinde ${v} yok`);
    process.exit(1);
  }
  const out = [`## ${note.title}`, ""];
  for (const s of note.sections) out.push(`### ${s.title}`, ...s.items.map((i) => `- ${i}`), "");
  out.push("Tüm sürümlerin notları: https://ekremhuseyinhancer.github.io/Eko-Studio/yama-notlari.html");
  console.log(out.join("\n"));
}

const [cmd, arg] = process.argv.slice(2);
if (cmd === "kontrol") check(arg);
else if (cmd === "notlar" && arg) notesMarkdown(arg);
else if (cmd && SEMVER.test(cmd.replace(/^v/, ""))) setVersion(cmd.replace(/^v/, ""));
else {
  console.error("Kullanım: node scripts/surum.mjs <a.b.c> | kontrol [vA.B.C] | notlar <a.b.c>");
  process.exit(1);
}
