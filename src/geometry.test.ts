import { describe, expect, it } from "vitest";
import {
  apply, constrainCrop, docToScreen, fitView, invert, largestRatioRect, layerMatrix, renderRequest,
  resizeFromHandle, rotateFromPointer, screenToDoc, snapMove, zoomAt,
} from "./geometry";
import { formatBytes, reduction, toBytes } from "./units";

describe("görünüm", () => {
  it("ekran↔belge dönüşümü tersinir ve zoom imleç altında sabit", () => {
    const v = { zoom: 2.5, panX: 100, panY: 40 };
    const p = { x: 333, y: 77 };
    const d = screenToDoc(v, p);
    const s = docToScreen(v, d);
    expect(s.x).toBeCloseTo(p.x);
    expect(s.y).toBeCloseTo(p.y);
    const v2 = zoomAt(v, p, 7);
    const d2 = screenToDoc(v2, p);
    expect(d2.x).toBeCloseTo(d.x);
    expect(d2.y).toBeCloseTo(d.y);
  });

  it("HiDPI: render ölçeği belge çözünürlüğünü aşmaz", () => {
    const v = fitView(4000, 3000, 1000, 800);
    const r = renderRequest(v, 1000, 800, 4000, 3000, 2)!;
    expect(r.scale).toBeLessThanOrEqual(1);
    expect(r.outW).toBeLessThanOrEqual(2000);
    const zoomed = renderRequest({ zoom: 8, panX: 10, panY: 10 }, 1000, 800, 4000, 3000, 2)!;
    expect(zoomed.scale).toBe(1);
    expect(zoomed.w).toBe(125);
  });
});

describe("katman matrisi", () => {
  it("Rust ile aynı tanım: merkez korunur, ters çevrilebilir", () => {
    const t = { cx: 100, cy: 50, sx: 2, sy: -0.5, rotation: 33 };
    const m = layerMatrix(t, 40, 20);
    const c = apply(m, { x: 20, y: 10 });
    expect(c.x).toBeCloseTo(100);
    expect(c.y).toBeCloseTo(50);
    const inv = invert(m)!;
    const back = apply(inv, apply(m, { x: 3, y: 7 }));
    expect(back.x).toBeCloseTo(3);
    expect(back.y).toBeCloseTo(7);
  });

  it("köşe tutamacı karşı köşeyi sabit tutar ve oranı korur", () => {
    const t = { cx: 50, cy: 50, sx: 1, sy: 1, rotation: 0 };
    const r = resizeFromHandle(t, 100, 100, "se", { x: 200, y: 150 }, true);
    expect(r.sx).toBeCloseTo(2);
    expect(r.sy).toBeCloseTo(2);
    const tl = apply(layerMatrix(r, 100, 100), { x: 0, y: 0 });
    expect(tl.x).toBeCloseTo(0);
    expect(tl.y).toBeCloseTo(0);
  });

  it("döndürme 15° adımlarına yapışır", () => {
    const t = { cx: 0, cy: 0, sx: 1, sy: 1, rotation: 0 };
    const r = rotateFromPointer(t, { x: 10, y: 0 }, { x: 10, y: 4 }, true);
    expect(r.rotation).toBe(15);
  });
});

describe("yapışma ve kırpma", () => {
  it("kenar en yakın kılavuza yapışır", () => {
    const s = snapMove({ x: 10, y: 10, w: 45, h: 50 }, 37, 0, [0, 50, 100], [], 5);
    // sol kenar 47 → 50 (sağ kenar 92, eşik dışında)
    expect(s.dx).toBe(40);
    expect(s.guidesX).toEqual([50]);
    const none = snapMove({ x: 10, y: 10, w: 45, h: 50 }, 20, 0, [0, 50, 100], [], 2);
    expect(none.dx).toBe(20);
    expect(none.guidesX).toEqual([]);
  });

  it("900×600 oranlı kırpma çerçevesi 1366×768 içinde", () => {
    const r = largestRatioRect(1366, 768, 900 / 600);
    expect(r.h).toBe(768);
    expect(r.w).toBeCloseTo(1152);
    const c = constrainCrop({ x: 1300, y: 0, w: 500, h: 900 }, 1.5, 1366, 768);
    expect(c.w / c.h).toBeCloseTo(1.5);
    expect(c.x + c.w).toBeLessThanOrEqual(1366);
  });
});

describe("birimler", () => {
  it("KB = 1000 bayt, küçülme yüzdesi", () => {
    expect(toBytes(258, "KB")).toBe(258000);
    expect(toBytes(5, "MB")).toBe(5000000);
    expect(reduction(5_000_000, 250_000)).toBeCloseTo(95);
    expect(formatBytes(258000)).toContain("KB");
  });
});

describe("cetvel", () => {
  it("ana çentikler okunabilir aralıkta ve yuvarlak sayılarda", async () => {
    const { rulerStep } = await import("./geometry");
    for (const z of [0.02, 0.1, 0.5, 1, 3, 16, 64]) {
      const { major, subdiv } = rulerStep(z);
      expect(major * z).toBeGreaterThanOrEqual(64);
      expect((major / subdiv) * z).toBeGreaterThanOrEqual(5);
      expect(Number.isInteger(major / subdiv) || major / subdiv === 0.5).toBe(true);
    }
    expect(rulerStep(1).major).toBe(100);
    expect(rulerStep(1).subdiv).toBe(10);
  });
  it("çentikler ekran konumuna doğru eşlenir", async () => {
    const { rulerTicks } = await import("./geometry");
    const t = rulerTicks(2, -10, 400); // belge -10..190
    const zero = t.find((k) => k.value === 0)!;
    expect(zero.major).toBe(true);
    expect(zero.screen).toBeCloseTo(20);
    const hundred = t.find((k) => k.value === 100)!;
    expect(hundred.screen).toBeCloseTo(220);
    expect(t.every((k, i) => i === 0 || k.screen > t[i - 1].screen)).toBe(true);
  });
  it("kılavuz yapışması toleransa göre", async () => {
    const { snapValue } = await import("./geometry");
    expect(snapValue(97, [0, 100, 450], 5)).toBe(100);
    expect(snapValue(90, [0, 100, 450], 5)).toBe(90);
  });
});
