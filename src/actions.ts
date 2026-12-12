// Menü ve kısayolların çağırdığı komutlar.

import { reactive } from "vue";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { api } from "./api";
import { isWeb } from "./platform/env";
import { pickFiles, recoveryDelete, saveBytes } from "./platform/files";
import { active, applyState, flatLayers, run, store, toast } from "./store";
import type { LayerId } from "./types";

// ---------------------------------------------------------------- onay penceresi

export interface ConfirmReq {
  title: string;
  message: string;
  buttons: { id: string; label: string; primary?: boolean; danger?: boolean }[];
  resolve: (id: string) => void;
}
export const confirmState = reactive({ req: null as ConfirmReq | null });

export function ask(title: string, message: string, buttons: ConfirmReq["buttons"]): Promise<string> {
  return new Promise((resolve) => {
    confirmState.req = { title, message, buttons, resolve: (id) => { confirmState.req = null; resolve(id); } };
  });
}

/** Kaydedilmemiş değişiklik varsa sorar. true = devam edilebilir. */
export async function confirmDiscard(what = "devam etmeden"): Promise<boolean> {
  if (!store.doc.open || !store.doc.dirty) return true;
  const r = await ask(
    "Kaydedilmemiş değişiklikler",
    `“${store.doc.title}” belgesinde kaydedilmemiş değişiklikler var. ${what[0].toUpperCase() + what.slice(1)} kaydetmek ister misiniz?`,
    [
      { id: "cancel", label: "Vazgeç" },
      { id: "discard", label: "Kaydetme", danger: true },
      { id: "save", label: "Kaydet", primary: true },
    ],
  );
  if (r === "cancel") return false;
  if (r === "save") return await saveProject();
  return true;
}

const IMAGE_EXT = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff"];

const ACCEPT_IMAGES = IMAGE_EXT.map((e) => `.${e}`).join(",") + ",image/*";

/** Web: seçilen/bırakılan dosyaları açar (ilk dosya belge, kalanlar katman). */
export async function openFiles(files: File[]) {
  if (!files.length) return;
  const [first, ...rest] = files;
  const bytes = new Uint8Array(await first.arrayBuffer());
  if (first.name.toLowerCase().endsWith(".ekostudio")) await run(() => api.openProjectBytes(first.name, bytes), "Proje açılıyor…");
  else await run(() => api.openImageBytes(first.name, bytes), "Görsel açılıyor…");
  if (rest.length && store.doc.open) await importFiles(rest);
}

/** Web: dosyaları açık belgeye katman olarak ekler. */
export async function importFiles(files: File[]) {
  for (const f of files) {
    if (f.name.toLowerCase().endsWith(".ekostudio")) {
      if (!store.doc.open || (await confirmDiscard("projeyi açmadan önce"))) await openFiles([f]);
      continue;
    }
    const bytes = new Uint8Array(await f.arrayBuffer());
    const s = await run(() => api.importImageBytes(bytes, active.value?.id ?? null, f.name), "Görsel ekleniyor…");
    if (s) selectTop();
  }
}

export async function openFile() {
  if (!(await confirmDiscard("başka bir dosya açmadan önce"))) return;
  if (isWeb) {
    await openFiles(await pickFiles(`${ACCEPT_IMAGES},.ekostudio`, false));
    return;
  }
  const p = await openDialog({
    multiple: false,
    filters: [
      { name: "Görseller ve Eko Studio projeleri", extensions: [...IMAGE_EXT, "ekostudio"] },
      { name: "Eko Studio projesi", extensions: ["ekostudio"] },
      { name: "Görseller", extensions: IMAGE_EXT },
    ],
  });
  if (!p || Array.isArray(p)) return;
  await openPath(p);
}

export async function openPath(p: string) {
  if (p.toLowerCase().endsWith(".ekostudio")) {
    await run(() => api.openProject(p), "Proje açılıyor…");
  } else {
    await run(() => api.openImage(p), "Görsel açılıyor…");
  }
}

export async function importImages(paths?: string[]) {
  let list = paths;
  if (!list && isWeb) {
    await importFiles(await pickFiles(ACCEPT_IMAGES, true));
    return;
  }
  if (!list) {
    const p = await openDialog({ multiple: true, filters: [{ name: "Görseller", extensions: IMAGE_EXT }] });
    if (!p) return;
    list = Array.isArray(p) ? p : [p];
  }
  for (const path of list) {
    if (path.toLowerCase().endsWith(".ekostudio")) {
      if (!store.doc.open || (await confirmDiscard("projeyi açmadan önce"))) await run(() => api.openProject(path), "Proje açılıyor…");
      continue;
    }
    const s = await run(() => api.importImage(path, active.value?.id ?? null), "Görsel ekleniyor…");
    if (s) selectTop();
  }
}

function selectTop() {
  if (store.doc.layers.length) {
    // yeni eklenen katman etkin katmanın hemen üstündedir: en büyük kimlik
    const ids = flatLayers().map((l) => l.id);
    store.selected = [Math.max(...ids)];
    store.editTarget = "pixels";
  }
}

export async function pasteImage() {
  if (isWeb) {
    // tarayıcı: Ctrl+V doğrudan "paste" olayıyla gelir; menüden pano API'si
    try {
      const items = await navigator.clipboard.read();
      for (const it of items) {
        const type = it.types.find((t) => t.startsWith("image/"));
        if (!type) continue;
        const bytes = new Uint8Array(await (await it.getType(type)).arrayBuffer());
        const r = await run(() => api.importImageBytes(bytes, active.value?.id ?? null, null), "Panodan yapıştırılıyor…");
        if (r) selectTop();
        return;
      }
      toast("Panoda görsel bulunamadı.", "warn");
    } catch {
      toast("Tarayıcı panoya erişime izin vermedi. Görseli Ctrl+V ile yapıştırın.", "warn", 7000);
    }
    return;
  }
  const s = await run(() => api.pasteImage(active.value?.id ?? null), "Panodan yapıştırılıyor…");
  if (s) selectTop();
}

const PROJECT_KIND = { description: "Eko Studio projesi", mime: "application/x-ekostudio", ext: ["ekostudio"] };

/** Web: proje baytlarını kullanıcının seçtiği dosyaya yazar (veya indirir). */
async function saveProjectWeb(asNew: boolean): Promise<boolean> {
  const docId = store.doc.docId;
  const base = store.doc.title.replace(/\.[^.]+$/, "") || "Adsız";
  const bytes = await run(() => api.projectBytes(), "Proje hazırlanıyor…");
  if (!bytes) return false;
  try {
    const r = await saveBytes(`${base}.ekostudio`, bytes, PROJECT_KIND, { docId, reuse: !asNew && !!store.doc.path });
    if (!r) return false;
    const name = r.name.toLowerCase().endsWith(".ekostudio") ? r.name : `${r.name}.ekostudio`;
    await run(() => api.markSaved(name));
    await recoveryDelete(docId);
    toast(r.downloaded ? `Proje indirildi: ${name} (tarayıcının indirme klasörü)` : `Proje kaydedildi: ${name}`, "ok");
    return true;
  } catch (e) {
    toast(`Kaydedilemedi: ${String(e)}`, "error");
    return false;
  }
}

export async function saveProject(): Promise<boolean> {
  if (!store.doc.open) return false;
  if (isWeb) return saveProjectWeb(false);
  if (!store.doc.path || !store.doc.path.toLowerCase().endsWith(".ekostudio")) return await saveProjectAs();
  const p = store.doc.path;
  const r = await run(() => api.saveProject(p), "Proje kaydediliyor…");
  if (r) toast(`Proje kaydedildi: ${p}`, "ok");
  return !!r;
}

export async function saveProjectAs(): Promise<boolean> {
  if (!store.doc.open) return false;
  if (isWeb) return saveProjectWeb(true);
  const base = store.doc.title.replace(/\.[^.]+$/, "") || "Adsız";
  const p = await saveDialog({ defaultPath: `${base}.ekostudio`, filters: [{ name: "Eko Studio projesi", extensions: ["ekostudio"] }] });
  if (!p) return false;
  const path = p.toLowerCase().endsWith(".ekostudio") ? p : `${p}.ekostudio`;
  const r = await run(() => api.saveProject(path), "Proje kaydediliyor…");
  if (r) toast(`Proje kaydedildi: ${path}`, "ok");
  return !!r;
}

export async function closeDocument() {
  if (!(await confirmDiscard("belgeyi kapatmadan önce"))) return;
  await run(() => api.closeDocument());
}

export const undo = () => run(() => api.undo());
export const redo = () => run(() => api.redo());

// ---------------------------------------------------------------- katman komutları

const sel = () => store.selected.slice();
const needActive = (): LayerId | null => {
  const a = active.value;
  if (!a) toast("Önce bir katman seçin.", "warn");
  return a?.id ?? null;
};

export async function newLayer() {
  const r = await run(() => api.addLayer(active.value?.id ?? null));
  if (r) { store.selected = [r[0]]; store.editTarget = "pixels"; }
}
export async function duplicateLayers() {
  if (store.doc.selection && active.value) return copySelectionToLayer();
  const ids = sel();
  if (!ids.length) return;
  const r = await run(() => api.duplicate(ids));
  if (r) store.selected = r[0];
}
export async function deleteLayers() {
  const ids = sel();
  if (!ids.length) return;
  await run(() => api.deleteLayers(ids));
}
export async function groupLayers() {
  const ids = sel();
  if (!ids.length) return;
  const r = await run(() => api.group(ids));
  if (r) store.selected = [r[0]];
}
export async function ungroupLayer() {
  const a = active.value;
  if (!a || a.kind !== "group") return toast("Bir grup seçin.", "warn");
  const r = await run(() => api.ungroup(a.id));
  if (r) store.selected = r[0];
}
export async function rasterizeLayer() {
  const id = needActive();
  if (id == null) return;
  await run(() => api.rasterize(id));
}
export async function toggleClip() {
  const a = active.value;
  if (!a) return;
  await run(() => api.patchLayer(a.id, { clip: !a.clip }));
}
export async function stepLayer(up: boolean) {
  const id = needActive();
  if (id == null) return;
  await run(() => api.stepLayer(id, up));
}
export async function addMask(how: "reveal-all" | "hide-all" | "from-selection") {
  const id = needActive();
  if (id == null) return;
  if (how === "from-selection" && !store.doc.selection) return toast("Aktif seçim yok.", "warn");
  const r = await run(() => api.addMask(id, how));
  if (r) store.editTarget = "mask";
}
export async function maskOp(op: "invert" | "delete" | "enable" | "disable") {
  const id = needActive();
  if (id == null) return;
  await run(() => api.maskOp(id, op));
}
export async function align(how: string, toCanvas: boolean) {
  const ids = sel();
  if (!ids.length) return;
  await run(() => api.align(ids, how, toCanvas));
}

// ---------------------------------------------------------------- seçim

export const selectAll = () => run(() => api.selectionCmd("all"));
export const deselect = () => run(() => api.selectionCmd("deselect"));
export const invertSelection = () => run(() => api.selectionCmd("invert"));
export async function copySelectionToLayer() {
  const id = needActive();
  if (id == null) return;
  const r = await run(() => api.selectionToLayer(id));
  if (r) store.selected = [r[0]];
}

// ---------------------------------------------------------------- görüntü

export const rotateCanvas = (deg: number) => run(() => api.rotateCanvas(deg));
export const flipCanvas = (h: boolean) => run(() => api.flipCanvas(h));

export async function flipLayer(horizontal: boolean) {
  const a = active.value;
  if (!a || a.kind === "group") return toast("Bir katman seçin.", "warn");
  const t = { ...a.transform };
  if (horizontal) t.sx = -t.sx; else t.sy = -t.sy;
  await run(() => api.setTransform(a.id, t));
}

export async function rotateLayer(deg: number) {
  const a = active.value;
  if (!a || a.kind === "group") return toast("Bir katman seçin.", "warn");
  await run(() => api.setTransform(a.id, { ...a.transform, rotation: ((a.transform.rotation + deg + 540) % 360) - 180 }));
}

export function openDialogNamed(name: string) {
  if (name !== "new" && name !== "recovery" && name !== "shortcuts" && name !== "about" && !store.doc.open) {
    toast("Önce bir belge açın veya oluşturun.", "warn");
    return;
  }
  store.dialog = name;
}

export async function applyCrop() {
  const r = store.crop.rect;
  if (!r) return;
  const target: [number, number] | null = store.crop.ratio === "target" ? [store.crop.targetW, store.crop.targetH] : null;
  const W = store.doc.width, H = store.doc.height;
  const full = Math.round(r.x) === 0 && Math.round(r.y) === 0 && Math.round(r.w) === W && Math.round(r.h) === H;
  if (full && (!target || (target[0] === W && target[1] === H))) {
    store.crop.rect = null;
    toast(`Görsel zaten ${W} × ${H} px; kırpılacak bir şey yok.`);
    return;
  }
  const s = await run(() => api.crop(r, target), "Kırpılıyor…");
  if (s) {
    store.crop.rect = null;
    toast(`Kırpıldı: ${store.doc.width} × ${store.doc.height} px`, "ok");
  }
}

export function setState(s: import("./types").DocState) {
  applyState(s);
}
