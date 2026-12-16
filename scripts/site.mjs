#!/usr/bin/env node
// Web derlemesine (dist-web) site sayfalarını ekler: indir.html, yama-notlari.html,
// site.css ve release-notes.json (masaüstü güncelleme penceresi de bu dosyayı okur).
import { cpSync, existsSync, readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const out = root + (process.argv[2] ?? "dist-web");
if (!existsSync(out)) {
  console.error(`${out} yok; önce web derlemesini yapın (npm run build:web).`);
  process.exit(1);
}
const files = readdirSync(root + "docs").filter((f) => /\.(html|css|json)$/.test(f));
for (const f of files) cpSync(`${root}docs/${f}`, `${out}/${f}`);
console.log(`Site sayfaları eklendi: ${files.join(", ")}`);
