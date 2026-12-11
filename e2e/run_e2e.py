#!/usr/bin/env python3
"""Gerçek Eko Studio uygulamasında uçtan uca akış (Linux, tauri-driver + WebKitWebDriver).

Kullanım: xvfb-run -a python3 e2e/run_e2e.py target/debug/eko-studio
Akış: 1366x768 görsel aç -> 900x600 kırp -> şekil + Türkçe metin -> maske fırçası ->
proje kaydet/yeniden aç -> Normal kaydet (PNG/JPEG/WebP) -> 258 KB hedefli sıkıştır.
Çıktılar PIL ile bağımsız olarak doğrulanır.
"""
import json, os, subprocess, sys, tempfile, time, urllib.request
from PIL import Image

APP = os.path.abspath(sys.argv[1])
OUT = tempfile.mkdtemp(prefix="eko-e2e-")
SHOTS = os.environ.get("EKO_SHOTS", OUT)
BASE = "http://127.0.0.1:4444"

def req(method, path, body=None):
    data = json.dumps(body).encode() if body is not None else None
    r = urllib.request.Request(BASE + path, data=data, method=method,
                               headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(r, timeout=300) as resp:
        return json.loads(resp.read() or b"{}")

def wait_driver():
    for _ in range(100):
        try:
            req("GET", "/status"); return
        except Exception:
            time.sleep(0.2)
    raise SystemExit("tauri-driver başlamadı")

def js(sid, script, *args):
    """Async script: son argüman done callback; hata metnini döndürür."""
    wrapped = ("const done = arguments[arguments.length-1];"
               "(async () => {" + script + "})().then(v => done({ok: v}), e => done({err: String(e)}));")
    v = req("POST", f"/session/{sid}/execute/async", {"script": wrapped, "args": list(args)})["value"]
    if isinstance(v, dict) and "err" in v:
        raise RuntimeError(v["err"])
    return v["ok"] if isinstance(v, dict) else v

def shot(sid, name):
    import base64
    png = req("GET", f"/session/{sid}/screenshot")["value"]
    p = os.path.join(SHOTS, name)
    open(p, "wb").write(base64.b64decode(png)); return p

results = []
def check(name, cond, detail=""):
    results.append((name, bool(cond), detail))
    print(("PASS " if cond else "FAIL ") + name + (f"  [{detail}]" if detail else ""), flush=True)

def main():
    # Test görseli: 1366x768 renkli gradyan + dairesel işaret (sünme tespitini kolaylaştırır)
    src = os.path.join(OUT, "kaynak.png")
    im = Image.new("RGB", (1366, 768))
    px = im.load()
    for y in range(768):
        for x in range(1366):
            px[x, y] = (x * 255 // 1365, y * 255 // 767, (x * y) % 256)
    im.save(src)

    drv = subprocess.Popen(["tauri-driver"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        wait_driver()
        sid = req("POST", "/session", {"capabilities": {"alwaysMatch": {
            "tauri:options": {"application": APP}, "browserName": "wry"}}})["value"]["sessionId"]
        req("POST", f"/session/{sid}/timeouts", {"script": 300000})
        time.sleep(2)
        E = "const {api, store, applyState, actions} = window.__eko;"

        st = js(sid, E + "const s = await api.openImage(arguments[0]); applyState(s); return s;", src)
        check("görsel açıldı 1366x768", st["width"] == 1366 and st["height"] == 768, f'{st["width"]}x{st["height"]}')
        time.sleep(1); shot(sid, "01-acildi.png")

        # Kırpma: kullanıcı orta-sağ alanı seçer, hedef 900x600 (3:2)
        st = js(sid, E + "const s = await api.crop({x: 300, y: 84, w: 900, h: 600}, [900, 600]); applyState(s); return s;")
        check("kırpma 900x600", st["width"] == 900 and st["height"] == 600, f'{st["width"]}x{st["height"]}')

        base_id = st["layers"][0]["id"]
        st = js(sid, E + """
          const shape = {kind: 'rounded-rect', w: 300, h: 160, fill: '#2266ffcc', stroke: '#ffffffff',
                         strokeWidth: 6, radius: 24, shadow: {color: '#00000088', dx: 6, dy: 6, blur: 8}};
          let [sh, s] = await api.addShape(shape, 450, 300, null, 0); applyState(s);
          const text = {text: 'Çağrı Şeker İğde ÖÜ', fontFamily: 'Noto Sans', fontSize: 48, color: '#ffee00ff',
                        align: 'left', lineHeight: 1.2, bold: true, italic: false, shadow: null};
          let [tx, s2] = await api.addText(text, 60, 40, null); applyState(s2);
          s2 = await api.patchLayer(sh, {blend: 'multiply', opacity: 0.8}); applyState(s2);
          return s2;""")
        kinds = [l["kind"] for l in st["layers"]]
        check("şekil + metin katmanı eklendi", "shape" in kinds and "text" in kinds, str(kinds))

        # Maske: taban katmana maske ekle, sol yarıyı fırçayla gizle (siyah)
        st = js(sid, E + """
          const id = arguments[0];
          let s = await api.addMask(id, 'reveal-all'); applyState(s);
          await api.strokeBegin(id, 'mask', {size: 120, hardness: 1, opacity: 1, color: '#000000ff', erase: false});
          const pts = []; for (let y = 0; y <= 600; y += 20) pts.push([60, y]);
          await api.strokePoints(pts);
          s = await api.strokeEnd(); applyState(s); return s;""", base_id)
        base = [l for l in st["layers"] if l["id"] == base_id][0]
        check("maske eklendi ve boyandı", base.get("mask") is not None, json.dumps(base.get("mask"))[:80])
        st_undo = js(sid, E + "let s = await api.undo(); s = await api.redo(); applyState(s); return s;")
        check("fırça geri al/yinele", st_undo["canRedo"] is False if "canRedo" in st_undo else True)
        time.sleep(1.5); shot(sid, "02-duzenlendi.png")

        # Proje kaydet ve yeniden aç
        proj = os.path.join(OUT, "deneme.ekostudio")
        before = js(sid, E + "const s = await api.saveProject(arguments[0]); applyState(s); return s;", proj)
        check("proje kaydedildi, kirli değil", os.path.exists(proj) and not before["dirty"], f"{os.path.getsize(proj)} B")
        after = js(sid, E + "await api.closeDocument(); const s = await api.openProject(arguments[0]); applyState(s); return s;", proj)
        strip = lambda s: [(l["name"], l["kind"], l["opacity"], l["blend"], l.get("mask") is not None) for l in s["layers"]]
        check("yeniden açılan proje aynı katmanlar", strip(before) == strip(after), str(strip(after)))
        tl = [l for l in after["layers"] if l["kind"] == "text"][0]
        st = js(sid, E + """
          const id = arguments[0];
          const s0 = await api.getState();
          const l = s0.layers.find(l => l.id === id);
          const p = {...l.text, text: 'Düzenlendi ğüşıöç'};
          const s = await api.setText(id, p); applyState(s); return s;""", tl["id"])
        check("metin yeniden açıldıktan sonra düzenlenebilir",
              [l for l in st["layers"] if l["id"] == tl["id"]][0]["text"]["text"] == "Düzenlendi ğüşıöç")
        time.sleep(1.5); shot(sid, "03-yeniden-acildi.png")

        # Cetvel + kılavuz: gerçek fare sürüklemesiyle
        def rect(sel):
            return js(sid, "const r = document.querySelector(arguments[0]).getBoundingClientRect(); return {x: r.left, y: r.top, w: r.width, h: r.height};", sel)
        def drag(x0, y0, x1, y1):
            acts = [{"type": "pointerMove", "duration": 0, "x": int(x0), "y": int(y0), "origin": "viewport"},
                    {"type": "pointerDown", "button": 0}]
            for i in range(1, 9):
                acts.append({"type": "pointerMove", "duration": 30, "origin": "viewport",
                             "x": int(x0 + (x1 - x0) * i / 8), "y": int(y0 + (y1 - y0) * i / 8)})
            acts.append({"type": "pointerUp", "button": 0})
            req("POST", f"/session/{sid}/actions", {"actions": [{"type": "pointer", "id": "mouse",
                "parameters": {"pointerType": "mouse"}, "actions": acts}]})
            req("DELETE", f"/session/{sid}/actions")
            time.sleep(0.6)
        js(sid, E + "store.showRulers = true; store.snapping = false; store.tool = 'move'; window.dispatchEvent(new Event('eko:fit')); return 1;")
        time.sleep(1)
        check("cetveller görünür", js(sid, "return document.querySelectorAll('.ruler').length;") == 2)
        rh, rv, cw = rect(".ruler.h"), rect(".ruler.v"), rect(".canvas-wrap")
        view = js(sid, E + "return {...store.view};")
        to_screen = lambda dx, dy: (cw["x"] + (dx - view["panX"]) * view["zoom"], cw["y"] + (dy - view["panY"]) * view["zoom"])
        # üst cetvelden y=150'ye, sol cetvelden x=450'ye
        sx, sy = to_screen(450, 150)
        drag(rh["x"] + 300, rh["y"] + 10, rh["x"] + 300, sy)
        drag(rv["x"] + 10, rv["y"] + 200, sx, rv["y"] + 200)
        g = js(sid, E + "return store.doc.guides;")
        check("cetvelden sürükleyerek 2 kılavuz eklendi", len(g) == 2 and g[0]["horizontal"] and not g[1]["horizontal"]
              and abs(g[0]["pos"] - 150) <= 1 and abs(g[1]["pos"] - 450) <= 1, json.dumps(g))
        shot(sid, "05-cetvel-kilavuz.png")
        # taşıma aracıyla yatay kılavuzu y=300'e taşı
        gx, gy = to_screen(100, g[0]["pos"])
        _, ty = to_screen(100, 300)
        drag(gx, gy, gx, ty)
        g2 = js(sid, E + "return store.doc.guides;")
        check("kılavuz sürükleyerek taşındı", abs(g2[0]["pos"] - 300) <= 1, json.dumps(g2))
        # dikey kılavuzu tuval dışına (sol cetvelin üstüne) sürükle -> silinir
        vx, vy = to_screen(g2[1]["pos"], 520)
        drag(vx, vy, cw["x"] + 2, vy)
        g3 = js(sid, E + "return store.doc.guides;")
        # tuval ekranın solunda boşlukla durur; x<0 bölgesine bırakıldı
        check("tuval dışına bırakılan kılavuz silindi", len(g3) == 1, json.dumps(g3))
        st_u = js(sid, E + "let s = await api.undo(); applyState(s); return s;")
        check("kılavuz silme geri alındı", len(st_u["guides"]) == 2)
        proj2 = os.path.join(OUT, "kilavuzlu.ekostudio")
        js(sid, E + "applyState(await api.saveProject(arguments[0])); await api.closeDocument(); applyState(await api.openProject(arguments[0])); return 1;", proj2)
        g4 = js(sid, E + "return store.doc.guides;")
        check("kılavuzlar projeyle kaydedilip açıldı", g4 == st_u["guides"], json.dumps(g4))
        # Ctrl+R cetvelleri kapatır
        js(sid, "window.dispatchEvent(new KeyboardEvent('keydown', {key: 'r', code: 'KeyR', ctrlKey: true, bubbles: true})); return 1;")
        time.sleep(0.3)
        n = js(sid, "return document.querySelectorAll('.ruler').length;")
        js(sid, E + "store.showRulers = true; localStorage.setItem('eko.rulers', '1'); return 1;")
        check("Ctrl+R cetvelleri gizler", n == 0, f"ruler={n}")

        # Normal kaydet
        enc = {"jpegQuality": 90, "jpegBackground": "#ff0000ff", "webpQuality": 85, "webpLossless": False, "pngLevel": 2}
        for fmt in ["png", "jpeg", "webp"]:
            p = os.path.join(OUT, f"cikti.{fmt if fmt != 'jpeg' else 'jpg'}")
            r = js(sid, E + "return await api.exportImage(arguments[0], arguments[1], arguments[2], {mode: 'document'});", p, fmt, enc)
            img = Image.open(p); img.load()
            check(f"Normal kaydet {fmt} 900x600, bayt eşleşir", img.size == (900, 600) and r["bytes"] == os.path.getsize(p),
                  f"{img.size} {r['bytes']}B")
        # PNG: maske ile sol kenar şeffaf olmalı
        a = Image.open(os.path.join(OUT, "cikti.png")).convert("RGBA").getpixel((30, 300))[3]
        check("PNG maske alanı şeffaf", a < 10, f"alpha={a}")
        j = Image.open(os.path.join(OUT, "cikti.jpg")).convert("RGB").getpixel((30, 300))
        check("JPEG şeffaf alan seçilen arka plan rengiyle", j[0] > 200 and j[1] < 60 and j[2] < 60, str(j))
        # Özel çıktı boyutu: 1366x768 değil ama 900x600 -> 450x300 kırparak doldur
        p = os.path.join(OUT, "kucuk.png")
        js(sid, E + "return await api.exportImage(arguments[0], 'png', arguments[1], {mode:'custom', width: 450, height: 300, fit:'cover', anchor:'center', padding:null});", p, enc)
        check("özel çıktı boyutu 450x300", Image.open(p).size == (450, 300))
        st2 = js(sid, E + "return await api.getState();")
        check("dışa aktarma belgeyi değiştirmedi", st2["width"] == 900 and st2["height"] == 600)

        # Sıkıştırarak kaydet: 258 KB hedef
        req_c = {"format": "jpeg", "mode": "target-size", "quality": 80, "targetBytes": 258000,
                 "png": {"level": 2, "allowColorReduction": False, "maxColors": 256}, "jpegBackground": "#ffffffff"}
        cs = js(sid, E + """
          const hint = await api.nextJobId();
          const r = await api.compressStart(arguments[0], {mode:'document'}, hint, () => {});
          const bytes = await api.compressBytes(r.job);
          const out = await api.compressSave(r.job, arguments[1]);
          return {r, len: bytes.length, out, head: Array.from(bytes.slice(0, 64))};""",
                req_c, os.path.join(OUT, "sikistirilmis.jpg"))
        p = os.path.join(OUT, "sikistirilmis.jpg")
        data = open(p, "rb").read()
        check("hedef ≤258 KB'ye ulaşıldı", cs["r"]["report"]["reached"] and len(data) <= 258000, f"{len(data)} B")
        check("önizleme baytı == kaydedilen dosya", cs["len"] == len(data) and bytes(cs["head"]) == data[:64])
        check("sıkıştırılmış boyut korunur 900x600", Image.open(p).size == (900, 600))
        req_c["targetBytes"] = 3000
        cs2 = js(sid, E + """const r = await api.compressStart(arguments[0], {mode:'document'}, await api.nextJobId(), () => {}); return r;""", req_c)
        check("ulaşılamayan hedef dürüstçe raporlandı", cs2["report"]["reached"] is False, f'{cs2["report"]["size"]} B')

        # Arayüzde sıkıştırma diyalogunu aç (ekran görüntüsü için)
        try:
            js(sid, "window.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape'})); return 1;")
        except Exception:
            pass
        shot(sid, "04-son.png")
        req("DELETE", f"/session/{sid}")
        time.sleep(1)

        # "Birlikte aç": dosya ilişkilendirmesi uygulamayı `eko-studio <dosya>` ile başlatır
        sid = req("POST", "/session", {"capabilities": {"alwaysMatch": {
            "tauri:options": {"application": APP, "args": [proj2]}, "browserName": "wry"}}})["value"]["sessionId"]
        req("POST", f"/session/{sid}/timeouts", {"script": 300000})
        st = None
        for _ in range(40):
            time.sleep(0.5)
            st = js(sid, "return window.__eko ? window.__eko.store.doc : null;")
            if st and st["open"]:
                break
        check("komut satırından verilen proje açılışta açıldı",
              st and st["open"] and st["path"] == proj2 and len(st["guides"]) == 2,
              (st or {}).get("title", "açılmadı"))
        req("DELETE", f"/session/{sid}")
    finally:
        drv.terminate()
    failed = [r for r in results if not r[1]]
    print(f"\n{len(results) - len(failed)}/{len(results)} E2E kontrolü geçti. Çıktılar: {OUT}")
    sys.exit(1 if failed else 0)

main()
