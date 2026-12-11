// Menü tanımları ve klavye kısayolları (tek kaynak). Her öğe gerçek bir komuta
// bağlıdır; belge yokken veya koşul sağlanmadığında devre dışı görünür.

import * as A from "./actions";
import { active, store } from "./store";
import { fitView, zoomAt } from "./geometry";
import { addCenterGuides, clearGuides } from "./guides";
import { isWeb } from "./platform/env";
import type { Tool } from "./types";

export interface MenuItem {
  label?: string;
  shortcut?: string; // "Ctrl+Shift+S" biçimi (macOS'ta ⌘)
  run?: () => unknown;
  enabled?: () => boolean;
  checked?: () => boolean;
  sep?: boolean;
  sub?: MenuItem[];
}

export interface Menu { label: string; items: MenuItem[] }

const hasDoc = () => store.doc.open;
const hasLayer = () => store.doc.open && !!active.value;
const hasSel = () => store.doc.open && !!store.doc.selection;
const hasMask = () => !!active.value?.mask;

function zoomBy(f: number) {
  store.view = zoomAt(store.view, { x: store.viewSize.w / 2, y: store.viewSize.h / 2 }, store.view.zoom * f);
}

export const menus: Menu[] = [
  {
    label: "Dosya",
    items: [
      { label: "Yeni…", shortcut: "Ctrl+N", run: () => A.openDialogNamed("new") },
      { label: "Aç…", shortcut: "Ctrl+O", run: A.openFile },
      { label: "Görsel ekle (katman olarak)…", shortcut: "Ctrl+Shift+O", run: () => A.importImages(), enabled: hasDoc },
      { sep: true },
      { label: "Projeyi kaydet", shortcut: "Ctrl+S", run: A.saveProject, enabled: hasDoc },
      { label: "Projeyi farklı kaydet…", shortcut: "Ctrl+Shift+S", run: A.saveProjectAs, enabled: hasDoc },
      { sep: true },
      { label: "Normal kaydet… (PNG / JPEG / WebP)", shortcut: "Ctrl+Alt+E", run: () => A.openDialogNamed("export"), enabled: hasDoc },
      { label: "Sıkıştırarak kaydet…", shortcut: "Ctrl+Alt+S", run: () => A.openDialogNamed("compress"), enabled: hasDoc },
      { sep: true },
      { label: "Kurtarma kayıtları…", run: () => A.openDialogNamed("recovery") },
      { label: "Belgeyi kapat", shortcut: "Ctrl+W", run: A.closeDocument, enabled: hasDoc },
    ],
  },
  {
    label: "Düzen",
    items: [
      { label: "Geri al", shortcut: "Ctrl+Z", run: A.undo, enabled: () => store.doc.canUndo },
      { label: "Yinele", shortcut: "Ctrl+Shift+Z", run: A.redo, enabled: () => store.doc.canRedo },
      { sep: true },
      { label: "Panodan görsel yapıştır", shortcut: "Ctrl+V", run: A.pasteImage },
      { sep: true },
      { label: "Ön plan / arka plan rengini değiştir", shortcut: "X", run: () => { const f = store.fg; store.fg = store.bg; store.bg = f; } },
      { label: "Varsayılan renkler (siyah/beyaz)", shortcut: "D", run: () => { store.fg = "#000000ff"; store.bg = "#ffffffff"; } },
      { sep: true },
      { label: "Kılavuzlara yapış", run: () => (store.snapping = !store.snapping), checked: () => store.snapping },
    ],
  },
  {
    label: "Görüntü",
    items: [
      { label: "Görsel boyutu…", shortcut: "Ctrl+Alt+I", run: () => A.openDialogNamed("resize"), enabled: hasDoc },
      { label: "Tuval boyutu…", shortcut: "Ctrl+Alt+C", run: () => A.openDialogNamed("canvas"), enabled: hasDoc },
      { label: "Hedef ölçüye getir… (ör. 900 × 600)", run: () => A.openDialogNamed("fit"), enabled: hasDoc },
      { label: "Kırp", shortcut: "C", run: () => (store.tool = "crop"), enabled: hasDoc },
      { sep: true },
      { label: "Tuvali 90° saat yönünde döndür", run: () => A.rotateCanvas(90), enabled: hasDoc },
      { label: "Tuvali 90° saat yönü tersine döndür", run: () => A.rotateCanvas(270), enabled: hasDoc },
      { label: "Tuvali 180° döndür", run: () => A.rotateCanvas(180), enabled: hasDoc },
      { label: "Tuvali yatay aynala", run: () => A.flipCanvas(true), enabled: hasDoc },
      { label: "Tuvali dikey aynala", run: () => A.flipCanvas(false), enabled: hasDoc },
      { sep: true },
      { label: "Ayarlar (parlaklık, kontrast, renk, bulanıklık…)…", shortcut: "Ctrl+M", run: () => A.openDialogNamed("adjust"), enabled: hasLayer },
    ],
  },
  {
    label: "Katman",
    items: [
      { label: "Yeni katman", shortcut: "Ctrl+Shift+N", run: A.newLayer, enabled: hasDoc },
      { label: "Çoğalt / seçimi yeni katmana kopyala", shortcut: "Ctrl+J", run: A.duplicateLayers, enabled: hasLayer },
      { label: "Sil", shortcut: "Delete", run: A.deleteLayers, enabled: hasLayer },
      { sep: true },
      { label: "Grupla", shortcut: "Ctrl+G", run: A.groupLayers, enabled: hasLayer },
      { label: "Grubu çöz", shortcut: "Ctrl+Shift+G", run: A.ungroupLayer, enabled: () => active.value?.kind === "group" },
      { label: "Kırpma maskesi (alttaki katmana)", shortcut: "Ctrl+Alt+G", run: A.toggleClip, enabled: hasLayer, checked: () => !!active.value?.clip },
      { label: "Rasterleştir (yazı/şekli piksele çevir)", run: A.rasterizeLayer, enabled: () => active.value?.kind === "text" || active.value?.kind === "shape" },
      { sep: true },
      {
        label: "Katman maskesi",
        sub: [
          { label: "Tümünü göster (beyaz)", run: () => A.addMask("reveal-all"), enabled: () => hasLayer() && !hasMask() },
          { label: "Tümünü gizle (siyah)", run: () => A.addMask("hide-all"), enabled: () => hasLayer() && !hasMask() },
          { label: "Seçimden maske", run: () => A.addMask("from-selection"), enabled: () => hasLayer() && !hasMask() && hasSel() },
          { sep: true },
          { label: "Maskeyi düzenle (fırça maskeye boyar)", run: () => (store.editTarget = store.editTarget === "mask" ? "pixels" : "mask"), enabled: hasMask, checked: () => store.editTarget === "mask" },
          { label: "Maskeyi ters çevir", run: () => A.maskOp("invert"), enabled: hasMask },
          { label: "Maskeyi devre dışı bırak / etkinleştir", run: () => A.maskOp(active.value?.mask?.enabled ? "disable" : "enable"), enabled: hasMask },
          { label: "Maskeyi kaldır", run: () => A.maskOp("delete"), enabled: hasMask },
        ],
      },
      {
        label: "Dönüştür",
        sub: [
          { label: "Yatay aynala", run: () => A.flipLayer(true), enabled: hasLayer },
          { label: "Dikey aynala", run: () => A.flipLayer(false), enabled: hasLayer },
          { label: "90° saat yönünde döndür", run: () => A.rotateLayer(90), enabled: hasLayer },
          { label: "90° saat yönü tersine döndür", run: () => A.rotateLayer(-90), enabled: hasLayer },
        ],
      },
      {
        label: "Hizala",
        sub: [
          { label: "Sola", run: () => A.align("left", false), enabled: hasLayer },
          { label: "Yatay ortala", run: () => A.align("h-center", false), enabled: hasLayer },
          { label: "Sağa", run: () => A.align("right", false), enabled: hasLayer },
          { label: "Üste", run: () => A.align("top", false), enabled: hasLayer },
          { label: "Dikey ortala", run: () => A.align("v-center", false), enabled: hasLayer },
          { label: "Alta", run: () => A.align("bottom", false), enabled: hasLayer },
          { sep: true },
          { label: "Tuvalde ortala", run: async () => { await A.align("h-center", true); await A.align("v-center", true); }, enabled: hasLayer },
        ],
      },
      { sep: true },
      { label: "Katmanı yukarı taşı", shortcut: "Ctrl+]", run: () => A.stepLayer(true), enabled: hasLayer },
      { label: "Katmanı aşağı taşı", shortcut: "Ctrl+[", run: () => A.stepLayer(false), enabled: hasLayer },
    ],
  },
  {
    label: "Seçim",
    items: [
      { label: "Tümünü seç", shortcut: "Ctrl+A", run: A.selectAll, enabled: hasDoc },
      { label: "Seçimi kaldır", shortcut: "Ctrl+D", run: A.deselect, enabled: hasSel },
      { label: "Seçimi ters çevir", shortcut: "Ctrl+Shift+I", run: A.invertSelection, enabled: hasDoc },
      { label: "Kenarı yumuşat…", shortcut: "Shift+F6", run: () => A.openDialogNamed("feather"), enabled: hasSel },
      { sep: true },
      { label: "Seçili alanı yeni katmana kopyala", run: A.copySelectionToLayer, enabled: () => hasSel() && hasLayer() },
      { label: "Seçimden katman maskesi", run: () => A.addMask("from-selection"), enabled: () => hasSel() && hasLayer() && !hasMask() },
    ],
  },
  {
    label: "Görünüm",
    items: [
      { label: "Yakınlaştır", shortcut: "Ctrl+=", run: () => zoomBy(1.25), enabled: hasDoc },
      { label: "Uzaklaştır", shortcut: "Ctrl+-", run: () => zoomBy(0.8), enabled: hasDoc },
      { label: "Ekrana sığdır", shortcut: "Ctrl+0", run: () => (store.view = fitView(store.doc.width, store.doc.height, store.viewSize.w, store.viewSize.h)), enabled: hasDoc },
      { label: "Gerçek boyut (%100)", shortcut: "Ctrl+1", run: () => { const v = fitView(store.doc.width, store.doc.height, store.viewSize.w, store.viewSize.h); store.view = zoomAt(v, { x: store.viewSize.w / 2, y: store.viewSize.h / 2 }, 1); }, enabled: hasDoc },
      { sep: true },
      { label: "Cetveller", shortcut: "Ctrl+R", run: toggleRulers, checked: () => store.showRulers },
      {
        label: "Kılavuzlar",
        sub: [
          { label: "Kılavuzları göster", shortcut: "Ctrl+;", run: () => (store.showGuides = !store.showGuides), checked: () => store.showGuides, enabled: hasDoc },
          { label: "Kılavuzları kilitle", shortcut: "Ctrl+Alt+;", run: () => (store.lockGuides = !store.lockGuides), checked: () => store.lockGuides, enabled: hasDoc },
          { label: "Yeni kılavuz…", run: () => A.openDialogNamed("guide"), enabled: hasDoc },
          { label: "Tuvalin ortasına kılavuz ekle", run: () => { store.showGuides = true; addCenterGuides(); }, enabled: hasDoc },
          { label: "Kılavuzları temizle", run: () => clearGuides(), enabled: () => store.doc.open && store.doc.guides.length > 0 },
        ],
      },
    ],
  },
  {
    label: "Yardım",
    items: [
      { label: "Klavye kısayolları", run: () => A.openDialogNamed("shortcuts") },
      { label: "Eko Studio hakkında", run: () => A.openDialogNamed("about") },
    ],
  },
];

export const toolKeys: Record<string, Tool> = {
  v: "move", m: "marquee-rect", l: "lasso", w: "wand", c: "crop", b: "brush", e: "eraser",
  i: "eyedropper", t: "text", u: "shape", h: "hand", z: "zoom",
};

function allItems(items: MenuItem[] = menus.flatMap((m) => m.items)): MenuItem[] {
  return items.flatMap((i) => (i.sub ? allItems(i.sub) : [i]));
}

function toggleRulers() {
  store.showRulers = !store.showRulers;
  localStorage.setItem("eko.rulers", store.showRulers ? "1" : "0");
}

function matches(e: KeyboardEvent, sc: string): boolean {
  const parts = sc.split("+");
  const key = parts.pop()!;
  const ctrl = parts.includes("Ctrl"), shift = parts.includes("Shift"), alt = parts.includes("Alt");
  const mod = e.ctrlKey || e.metaKey;
  if (ctrl !== mod || shift !== e.shiftKey || alt !== e.altKey) return false;
  const k = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  if (key === "=" ) return k === "=" || k === "+";
  // ";" tuşu klavye düzenine göre değişir (Türkçe Q'da "ş"); fiziksel tuşa bak
  if (key === ";") return e.code === "Semicolon" || k === ";";
  if (key === "Delete") return k === "Delete" || k === "Backspace";
  // Alt basılıyken e.key farklı karakter üretebilir; fiziksel tuşa bak
  if (alt && /^[A-Z]$/.test(key)) return e.code === `Key${key}`;
  return k === key.toUpperCase() || e.code === `Key${key}`;
}

/** Global kısayol işleyici. true dönerse olay tüketilmiştir. */
export function handleShortcut(e: KeyboardEvent): boolean {
  const target = e.target as HTMLElement;
  const typing = !!target?.closest?.("input, textarea, select, [contenteditable]");
  if (store.dialog && e.key !== "Escape") return false;
  // yazarken yalnızca kaydetme/geri alma dışındakiler yazı alanına kalır
  if (typing && !((e.ctrlKey || e.metaKey) && ["s", "S"].includes(e.key))) return false;
  if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "y") {
    A.redo();
    return true;
  }
  for (const it of allItems()) {
    if (!it.shortcut || !it.run) continue;
    // web: Ctrl+V tarayıcının "paste" olayına bırakılır (pano izni gerekmez)
    if (isWeb && it.shortcut === "Ctrl+V") continue;
    if (matches(e, it.shortcut)) {
      if (it.enabled && !it.enabled()) return true;
      it.run();
      return true;
    }
  }
  if (!e.ctrlKey && !e.metaKey && !e.altKey) {
    const t = toolKeys[e.key.toLowerCase()];
    if (t) {
      if (t === "marquee-rect" && store.tool === "marquee-rect" && e.shiftKey) store.tool = "marquee-ellipse";
      else store.tool = t;
      return true;
    }
    if (e.key === "[" || e.key === "]") {
      const o = store.tool === "eraser" ? store.eraser : store.brush;
      o.size = Math.max(1, Math.min(1000, Math.round(o.size * (e.key === "]" ? 1.2 : 1 / 1.2))));
      return true;
    }
  }
  return false;
}
