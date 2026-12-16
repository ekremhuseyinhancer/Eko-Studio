#!/usr/bin/env node
// Web sürümü uçtan uca testi (gerçek tarayıcı, puppeteer).
// Kullanım: npm run build:web && node e2e/run_web_e2e.mjs [chrome-yolu]  (veya CHROME_PATH)
// Sunucu: dist-web/ yerel olarak sunulur; hiçbir dış adrese istek yapılmaz.
import { createServer } from "node:http";
import { readFileSync, existsSync, mkdtempSync, readdirSync, renameSync, statSync } from "node:fs";
import { join, extname } from "node:path";
import { tmpdir } from "node:os";
import { execFileSync } from "node:child_process";
import puppeteer from "puppeteer-core";

const ROOT = new URL("../dist-web/", import.meta.url).pathname;
const OUT = mkdtempSync(join(tmpdir(), "eko-web-e2e-"));
const SHOTS = process.env.EKO_SHOTS || OUT;
const MIME = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".png": "image/png", ".ico": "image/x-icon" };

const server = createServer((req, res) => {
  let p = decodeURIComponent(new URL(req.url, "http://x").pathname);
  if (p.endsWith("/")) p += "index.html";
  const f = join(ROOT, p);
  if (!f.startsWith(ROOT) || !existsSync(f)) { res.writeHead(404); res.end(); return; }
  res.writeHead(200, { "Content-Type": MIME[extname(f)] || "application/octet-stream" });
  res.end(readFileSync(f));
}).listen(0, "127.0.0.1");
await new Promise((r) => server.once("listening", r));
const URL0 = `http://127.0.0.1:${server.address().port}/`;

const results = [];
const check = (name, cond, detail = "") => {
  results.push([name, !!cond]);
  console.log(`${cond ? "PASS" : "FAIL"} ${name}${detail ? `  [${detail}]` : ""}`);
};
// PIL ile bağımsız doğrulama
const pil = (code) => execFileSync(process.env.EKO_PYTHON || "python3", ["-I", "-c", code], { encoding: "utf8" }).trim();

// 1366×768 test görseli
const src = join(OUT, "kaynak.png");
pil(`
from PIL import Image
im = Image.new("RGB", (1366, 768)); px = im.load()
for y in range(768):
    for x in range(1366): px[x, y] = (x*255//1365, y*255//767, (x*y) % 256)
im.save(${JSON.stringify(src)})`);

const browser = await puppeteer.launch({
  executablePath: process.argv[2] || process.env.CHROME_PATH || "/usr/bin/google-chrome",
  headless: true,
  args: ["--no-sandbox", "--window-size=1440,900"],
  defaultViewport: { width: 1440, height: 900 },
});
const dl = join(OUT, "indirilenler");
try {
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  // "Farklı kaydet" penceresi otomatikleştirilemez: indirme yoluna düşür
  await page.evaluateOnNewDocument(() => {
    delete window.showSaveFilePicker;
    // indirme bağlantısının dosya adını kaydet (headless kabuk adı yok sayabilir)
    window.__downloads = [];
    const click = HTMLAnchorElement.prototype.click;
    HTMLAnchorElement.prototype.click = function () { if (this.download) window.__downloads.push(this.download); return click.call(this); };
  });
  const cdp = await page.createCDPSession();
  await cdp.send("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: dl });
  await page.goto(URL0, { waitUntil: "load" });
  await page.waitForFunction(() => !!window.__eko);
  const E = "const {api, store, applyState, actions} = window.__eko;";
  // Vue proxy'leri düz JSON'a çevrilerek döndürülür
  const js = (body, ...args) => page.evaluate(new Function("...args", `return (async () => { ${E} const __r = await (async () => { ${body} })(); return __r === undefined ? null : JSON.parse(JSON.stringify(__r)); })()`), ...args);
  const shot = (n) => page.screenshot({ path: join(SHOTS, n) });
  const seen = new Set();
  const waitDownload = async (name, ms = 20000) => {
    const t0 = Date.now();
    while (Date.now() - t0 < ms) {
      const f = join(dl, name);
      if (existsSync(f) && !existsSync(f + ".crdownload") && statSync(f).size > 0) { seen.add(name); return f; }
      // headless kabuk blob indirmelerini "download" adıyla kaydedebilir:
      // sayfanın istediği adı doğrulayıp dosyayı o ada taşı
      const asked = await page.evaluate(() => window.__downloads.slice());
      const fresh = existsSync(dl) ? readdirSync(dl).filter((x) => !x.endsWith(".crdownload") && !seen.has(x)) : [];
      if (asked.at(-1) === name && fresh.length) {
        // daha önce adıyla bulunan dosyalar `seen` içinde; kalanlardan en yenisi
        fresh.sort((x, y) => statSync(join(dl, y)).mtimeMs - statSync(join(dl, x)).mtimeMs);
        const g = join(dl, fresh[0]);
        if (statSync(g).size > 0) { renameSync(g, f); seen.add(name); return f; }
      }
      await new Promise((r) => setTimeout(r, 200));
    }
    throw new Error(`indirme yok: ${name} (${existsSync(dl) ? readdirSync(dl) : []})`);
  };

  check("web sürümü açıldı (Tauri yok)", await js("return !('__TAURI_INTERNALS__' in window) && document.title.includes('Eko Studio');"));
  await shot("w01-bos.png");

  // Dosya › Aç: gerçek dosya seçici
  const [chooser] = await Promise.all([page.waitForFileChooser(), js("actions.openFile(); return 1;")]);
  await chooser.accept([src]);
  await page.waitForFunction(() => window.__eko.store.doc.open, { timeout: 30000 });
  let st = await js("return store.doc;");
  check("dosya seçiciyle görsel açıldı 1366x768", st.width === 1366 && st.height === 768, `${st.width}x${st.height} ${st.title}`);

  st = await js("const s = await api.crop({x: 300, y: 84, w: 900, h: 600}, [900, 600]); applyState(s); return s;");
  check("kırpma 900x600 (sünmeden)", st.width === 900 && st.height === 600);
  const baseId = st.layers[0].id;
  st = await js(`
    let [sh, s] = await api.addShape({kind: 'rounded-rect', w: 300, h: 160, fill: '#2266ffcc', stroke: '#ffffffff', strokeWidth: 6, radius: 24, shadow: {color: '#00000088', dx: 6, dy: 6, blur: 8}}, 450, 300, null, 0); applyState(s);
    let [tx, s2] = await api.addText({text: 'Çağrı Şeker İğde ÖÜ', fontFamily: 'Noto Sans', fontSize: 48, color: '#ffee00ff', align: 'left', lineHeight: 1.2, bold: true, italic: false, shadow: null}, 60, 40, null); applyState(s2);
    s2 = await api.patchLayer(sh, {blend: 'multiply', opacity: 0.8}); applyState(s2);
    s2 = await api.addMask(args[0], 'reveal-all'); applyState(s2);
    await api.strokeBegin(args[0], 'mask', {size: 120, hardness: 1, opacity: 1, color: '#000000ff', erase: false});
    const pts = []; for (let y = 0; y <= 600; y += 20) pts.push([60, y]);
    await api.strokePoints(pts);
    s2 = await api.strokeEnd(); applyState(s2);
    return s2;`, baseId);
  check("şekil, Türkçe yazı, maske fırçası", st.layers.length === 3 && st.layers[2].mask && !st.layers[0].warning, st.layers.map((l) => l.kind).join(","));
  st = await js("let s = await api.undo(); applyState(s); const n = !!s.layers[2].mask; s = await api.redo(); applyState(s); return {canRedo: s.canRedo, n};");
  check("fırça geri al / yinele", st.canRedo === false);

  // cetvel + kılavuz: gerçek fare sürüklemesi
  await js("store.showRulers = true; store.snapping = false; store.tool = 'move'; window.dispatchEvent(new Event('eko:fit')); return 1;");
  await new Promise((r) => setTimeout(r, 500));
  const r = await js("const q = (s) => { const r = document.querySelector(s).getBoundingClientRect(); return {x: r.left, y: r.top}; }; return {rh: q('.ruler.h'), cw: q('.canvas-wrap'), v: {...store.view}};");
  const ty = r.cw.y + (150 - r.v.panY) * r.v.zoom;
  await page.mouse.move(r.rh.x + 300, r.rh.y + 10);
  await page.mouse.down();
  for (let i = 1; i <= 8; i++) await page.mouse.move(r.rh.x + 300, r.rh.y + 10 + (ty - r.rh.y - 10) * i / 8);
  await page.mouse.up();
  await new Promise((r) => setTimeout(r, 400));
  const g = await js("return store.doc.guides;");
  check("cetvelden kılavuz sürüklendi", g.length === 1 && g[0].horizontal && Math.abs(g[0].pos - 150) <= 1, JSON.stringify(g));
  await new Promise((r) => setTimeout(r, 800));
  await shot("w02-duzenleme.png");

  // Projeyi kaydet (indirilir) → kapat → dosya seçiciyle geri aç
  await js("await actions.saveProject(); return 1;");
  const projFile = await waitDownload("kaynak.ekostudio");
  st = await js("return store.doc;");
  check("proje kaydedildi (indirildi), kirli değil", !st.dirty && st.path === "kaynak.ekostudio", `${statSync(projFile).size} B`);
  const before = st.layers.map((l) => [l.name, l.kind, l.opacity, l.blend, !!l.mask]);
  await js("await actions.closeDocument(); return 1;");
  const [ch2] = await Promise.all([page.waitForFileChooser(), js("actions.openFile(); return 1;")]);
  await ch2.accept([projFile]);
  await page.waitForFunction(() => window.__eko.store.doc.open, { timeout: 30000 });
  st = await js("return store.doc;");
  const after = st.layers.map((l) => [l.name, l.kind, l.opacity, l.blend, !!l.mask]);
  check("proje yeniden açıldı: katmanlar, maske, kılavuz aynı", JSON.stringify(before) === JSON.stringify(after) && st.guides.length === 1, JSON.stringify(after));
  const tl = st.layers.find((l) => l.kind === "text");
  st = await js("const s = await api.setText(args[0].id, {...args[0].text, text: 'Düzenlendi ğüşıöç'}); applyState(s); return s;", tl);
  check("yazı yeniden açıldıktan sonra düzenlenebilir", st.layers.find((l) => l.id === tl.id).text.text === "Düzenlendi ğüşıöç");

  // Normal kaydet: arayüzdeki diyalogla
  for (const [fmt, ext] of [["png", "png"], ["jpeg", "jpg"], ["webp", "webp"]]) {
    await js("store.dialog = 'export'; return 1;");
    await page.waitForSelector(".modal");
    await js(`
      const m = document.querySelector('.modal');
      const btn = Array.from(m.querySelectorAll('.seg button, button')).find((b) => b.textContent.trim().toLowerCase() === args[0]);
      btn?.click(); return !!btn;`, fmt === "jpeg" ? "jpeg" : fmt);
    await new Promise((r) => setTimeout(r, 300));
    await page.evaluate(() => Array.from(document.querySelectorAll(".modal button")).find((b) => b.textContent.includes("Kaydet"))?.click());
    const f = await waitDownload(`kaynak.${ext}`, 60000);
    const info = pil(`from PIL import Image; im = Image.open(${JSON.stringify(f)}); print(im.format, im.size[0], im.size[1], im.mode)`);
    check(`Normal kaydet ${fmt}: 900x600`, info.includes("900 600"), info);
    await js("store.dialog = null; return 1;");
  }
  const a = pil(`from PIL import Image; print(Image.open(${JSON.stringify(join(dl, "kaynak.png"))}).convert("RGBA").getpixel((30, 300))[3])`);
  check("PNG: maskeyle gizlenen alan şeffaf", Number(a) < 10, `alpha=${a}`);
  const wa = pil(`from PIL import Image; print(Image.open(${JSON.stringify(join(dl, "kaynak.webp"))}).convert("RGBA").getpixel((30, 300))[3])`);
  check("WebP: şeffaflık korunur", Number(wa) < 10, `alpha=${wa}`);

  // Sıkıştırarak kaydet: ayrı worker, 258 KB hedef, önizleme = kayıt
  const cs = await js(`
    const req = {format: 'webp', mode: 'target-size', quality: 90, targetBytes: 258000, png: {level: 2, allowColorReduction: false, maxColors: 256}, jpegBackground: '#ffffffff'};
    const t = performance.now();
    const r = await api.compressStart(req, {mode: 'document'}, await api.nextJobId(), () => {});
    const b = await api.compressBytes(r.job);
    return {r, len: b.length, ms: Math.round(performance.now() - t), head: Array.from(b.slice(0, 32))};`);
  check("WebP hedef ≤258 KB (web worker)", cs.r.report.reached && cs.len <= 258000 && cs.len === cs.r.report.size, `${cs.len} B, ${cs.ms} ms`);
  await js("store.dialog = 'compress'; return 1;");
  await page.waitForSelector(".modal");
  await page.evaluate(() => Array.from(document.querySelectorAll(".modal button")).find((b) => b.textContent.trim() === "Hesapla")?.click());
  await page.waitForFunction(() => Array.from(document.querySelectorAll(".modal button")).some((b) => b.textContent.includes("Kaydet") && !b.disabled), { timeout: 120000 });
  await new Promise((r) => setTimeout(r, 500));
  await shot("w03-sikistir.png");
  await page.evaluate(() => Array.from(document.querySelectorAll(".modal button")).find((b) => b.textContent.includes("Kaydet"))?.click());
  const cf = await waitDownload("kaynak-sikistirilmis.jpg", 60000);
  const csize = statSync(cf).size;
  const shown = await js("return document.querySelector('.modal') ? 'acik' : 'kapandi';");
  check("diyalogla JPEG ≤258 KB indirildi, 900x600", csize <= 258000 && pil(`from PIL import Image; print(Image.open(${JSON.stringify(cf)}).size)`) === "(900, 600)", `${csize} B, diyalog ${shown}`);
  const unreach = await js(`const r = await api.compressStart({format: 'jpeg', mode: 'target-size', quality: 90, targetBytes: 3000, png: {level: 2, allowColorReduction: false, maxColors: 256}, jpegBackground: '#ffffffff'}, {mode: 'document'}, 0, () => {}); return r.report;`);
  check("ulaşılamayan hedef dürüstçe raporlandı", unreach.reached === false, `${unreach.size} B`);
  const cancel = await js(`
    const p = api.compressStart({format: 'webp', mode: 'target-size', quality: 90, targetBytes: 50000, png: {level: 2, allowColorReduction: false, maxColors: 256}, jpegBackground: '#ffffffff'}, {mode: 'document'}, 0, () => {});
    setTimeout(() => api.compressCancel(0), 300);
    try { await p; return 'bitti'; } catch (e) { return String(e); }`);
  check("sıkıştırma iptal edilebilir", cancel.includes("iptal"), cancel);
  st = await js("return await api.getState();");
  check("dışa aktarma ve sıkıştırma belgeyi değiştirmedi", st.width === 900 && st.layers.length === 3);

  // tarayıcıda kurtarma kaydı (IndexedDB)
  const rec = await js("await api.autosave(); return await api.recoveryList();");
  check("kurtarma kaydı tarayıcıda saklandı", rec.length >= 1 && rec[0].title.length > 0, JSON.stringify(rec[0] ?? null));
  check("konsolda hata yok", errors.length === 0, errors.slice(0, 3).join(" | "));
} finally {
  await browser.close();
  server.close();
}
const failed = results.filter((r) => !r[1]);
console.log(`\n${results.length - failed.length}/${results.length} web E2E kontrolü geçti. Çıktılar: ${OUT}`);
process.exit(failed.length ? 1 : 0);
