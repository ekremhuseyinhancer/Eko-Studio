<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { listen } from "@tauri-apps/api/event";
import MenuBar from "./components/MenuBar.vue";
import OptionsBar from "./components/OptionsBar.vue";
import ToolBar from "./components/ToolBar.vue";
import CanvasArea from "./components/CanvasArea.vue";
import LayersPanel from "./components/LayersPanel.vue";
import PropertiesPanel from "./components/PropertiesPanel.vue";
import StatusBar from "./components/StatusBar.vue";
import NewDocDialog from "./components/dialogs/NewDocDialog.vue";
import ResizeDialog from "./components/dialogs/ResizeDialog.vue";
import GuideDialog from "./components/dialogs/GuideDialog.vue";
import CanvasSizeDialog from "./components/dialogs/CanvasSizeDialog.vue";
import FitDialog from "./components/dialogs/FitDialog.vue";
import ExportDialog from "./components/dialogs/ExportDialog.vue";
import CompressDialog from "./components/dialogs/CompressDialog.vue";
import AdjustDialog from "./components/dialogs/AdjustDialog.vue";
import FeatherDialog from "./components/dialogs/FeatherDialog.vue";
import RecoveryDialog from "./components/dialogs/RecoveryDialog.vue";
import InfoDialogs from "./components/dialogs/InfoDialogs.vue";
import ConfirmDialog from "./components/dialogs/ConfirmDialog.vue";
import { api } from "./api";
import { refresh, run, store, toast } from "./store";
import { handleShortcut } from "./menus";
import { ask, confirmDiscard, importFiles, importImages, openFiles, openPath, saveProject } from "./actions";
import { isWeb } from "./platform/env";

const close = () => (store.dialog = null);
const dropping = ref(false);
let unlisten: Array<() => void> = [];
let autosaveTimer = 0;

function onKey(e: KeyboardEvent) {
  if (handleShortcut(e)) e.preventDefault();
}

// panel ayırıcıları
function startResize(kind: "right" | "split", e: PointerEvent) {
  const sx = e.clientX, sy = e.clientY;
  const w0 = store.rightWidth, h0 = store.layersHeight;
  const mv = (ev: PointerEvent) => {
    if (kind === "right") store.rightWidth = Math.min(560, Math.max(240, w0 - (ev.clientX - sx)));
    else store.layersHeight = Math.min(window.innerHeight - 220, Math.max(140, h0 + (ev.clientY - sy)));
  };
  const up = () => {
    window.removeEventListener("pointermove", mv);
    window.removeEventListener("pointerup", up);
    localStorage.setItem("eko.layout", JSON.stringify({ r: store.rightWidth, l: store.layersHeight }));
  };
  window.addEventListener("pointermove", mv);
  window.addEventListener("pointerup", up);
}

async function onPaste(e: ClipboardEvent) {
  const t = e.target as HTMLElement;
  if (t?.closest?.("input, textarea")) return;
  const file = Array.from(e.clipboardData?.files ?? []).find((f) => f.type.startsWith("image/"));
  if (file) {
    e.preventDefault();
    const bytes = new Uint8Array(await file.arrayBuffer());
    await run(() => api.importImageBytes(bytes, store.selected[store.selected.length - 1] ?? null, file.name || null), "Yapıştırılıyor…");
  }
}

onMounted(async () => {
  try {
    const l = JSON.parse(localStorage.getItem("eko.layout") || "null");
    if (l) { store.rightWidth = l.r; store.layersHeight = l.l; }
  } catch { /* yok */ }
  window.addEventListener("keydown", onKey);
  window.addEventListener("paste", onPaste);
  await refresh();
  api.listFonts().then((f) => (store.fonts = f)).catch(() => (store.fonts = ["Noto Sans"]));

  if (isWeb) setupWeb();
  else await setupDesktop();

  // otomatik kurtarma kaydı (asıl dosyanın üzerine yazmaz)
  autosaveTimer = window.setInterval(() => { api.autosave().catch(() => {}); }, 60_000);

  const rec = await api.recoveryList().catch(() => []);
  if (rec.length) toast(`${rec.length} kurtarma kaydı bulundu. Dosya › Kurtarma kayıtları… menüsünden açabilirsiniz.`, "warn", 12000);
});

/** Web: sürükle-bırak, sekme kapatma uyarısı. */
function setupWeb() {
  let depth = 0;
  const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer?.types ?? []).includes("Files");
  const enter = (e: DragEvent) => { if (!hasFiles(e)) return; e.preventDefault(); depth++; dropping.value = true; };
  const over = (e: DragEvent) => { if (hasFiles(e)) e.preventDefault(); };
  const leave = () => { depth = Math.max(0, depth - 1); if (!depth) dropping.value = false; };
  const drop = async (e: DragEvent) => {
    if (!hasFiles(e)) return;
    e.preventDefault();
    depth = 0;
    dropping.value = false;
    const files = Array.from(e.dataTransfer?.files ?? []);
    if (!files.length) return;
    if (!store.doc.open) await openFiles(files);
    else await importFiles(files);
  };
  // kaydedilmemiş değişiklik varken sekmeyi kapatmadan önce tarayıcı sorar
  const beforeUnload = (e: BeforeUnloadEvent) => {
    if (store.doc.open && store.doc.dirty) { api.autosave().catch(() => {}); e.preventDefault(); e.returnValue = ""; }
  };
  window.addEventListener("dragenter", enter);
  window.addEventListener("dragover", over);
  window.addEventListener("dragleave", leave);
  window.addEventListener("drop", drop);
  window.addEventListener("beforeunload", beforeUnload);
  unlisten.push(() => {
    window.removeEventListener("dragenter", enter);
    window.removeEventListener("dragover", over);
    window.removeEventListener("dragleave", leave);
    window.removeEventListener("drop", drop);
    window.removeEventListener("beforeunload", beforeUnload);
  });
}

async function setupDesktop() {
  const win = getCurrentWindow();
  unlisten.push(await win.onCloseRequested(async (ev) => {
    if (!store.doc.open || !store.doc.dirty) return;
    ev.preventDefault();
    const r = await ask("Çıkmadan önce", `“${store.doc.title}” kaydedilmedi. Kaydetmeden çıkarsanız değişiklikler kaybolur (son kurtarma kaydı saklanır).`, [
      { id: "cancel", label: "Vazgeç" },
      { id: "discard", label: "Kaydetmeden çık", danger: true },
      { id: "save", label: "Kaydet ve çık", primary: true },
    ]);
    if (r === "cancel") return;
    if (r === "save") {
      if (!(await saveProject())) return;
    }
    await win.destroy();
  }));

  unlisten.push(await getCurrentWebview().onDragDropEvent(async (ev) => {
    const p = ev.payload;
    if (p.type === "enter" || p.type === "over") dropping.value = true;
    else if (p.type === "leave") dropping.value = false;
    else if (p.type === "drop") {
      dropping.value = false;
      const paths = p.paths ?? [];
      if (!paths.length) return;
      if (!store.doc.open) {
        await openPath(paths[0]);
        if (paths.length > 1) await importImages(paths.slice(1));
      } else await importImages(paths);
    }
  }));

  // işletim sisteminden "bununla aç" (dosya ilişkilendirmesi, komut satırı)
  const openRequests = async () => {
    const files = await api.takeOpenRequests().catch(() => [] as string[]);
    if (!files.length) return;
    if (!(await confirmDiscard("başka bir dosya açmadan önce"))) return;
    await openPath(files[0]);
    if (files.length > 1 && store.doc.open) await importImages(files.slice(1).filter((f) => !f.toLowerCase().endsWith(".ekostudio")));
  };
  unlisten.push(await listen("eko-open-requests", openRequests));
  await openRequests();
}

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKey);
  window.removeEventListener("paste", onPaste);
  unlisten.forEach((u) => u());
  clearInterval(autosaveTimer);
});
</script>

<template>
  <div class="app">
    <MenuBar />
    <OptionsBar />
    <div class="main">
      <ToolBar />
      <CanvasArea />
      <div class="vsplit" title="Panel genişliği" @pointerdown="startResize('right', $event)" />
      <aside class="right" :style="{ width: store.rightWidth + 'px' }">
        <LayersPanel :style="{ height: store.layersHeight + 'px' }" />
        <div class="hsplit" title="Panel yüksekliği" @pointerdown="startResize('split', $event)" />
        <PropertiesPanel class="grow" />
      </aside>
    </div>
    <StatusBar />

    <div v-if="dropping" class="drop">Görselleri bırakın — {{ store.doc.open ? "katman olarak eklenecek" : "açılacak" }}</div>

    <NewDocDialog v-if="store.dialog === 'new'" @close="close" />
    <ResizeDialog v-if="store.dialog === 'resize'" @close="close" />
    <CanvasSizeDialog v-if="store.dialog === 'canvas'" @close="close" />
    <FitDialog v-if="store.dialog === 'fit'" @close="close" />
    <ExportDialog v-if="store.dialog === 'export'" @close="close" />
    <CompressDialog v-if="store.dialog === 'compress'" @close="close" />
    <AdjustDialog v-if="store.dialog === 'adjust'" @close="close" />
    <FeatherDialog v-if="store.dialog === 'feather'" @close="close" />
    <GuideDialog v-if="store.dialog === 'guide'" @close="close" />
    <RecoveryDialog v-if="store.dialog === 'recovery'" @close="close" />
    <InfoDialogs v-if="store.dialog === 'shortcuts' || store.dialog === 'about'" :kind="store.dialog as 'shortcuts' | 'about'" @close="close" />
    <ConfirmDialog />

    <div class="toasts" aria-live="polite">
      <div v-for="t in store.toasts" :key="t.id" class="toast" :class="t.kind" @click="store.toasts = store.toasts.filter((x) => x.id !== t.id)">{{ t.text }}</div>
    </div>
  </div>
</template>

<style scoped>
.app { display: flex; flex-direction: column; height: 100vh; }
.main { flex: 1; display: flex; min-height: 0; }
.right { display: flex; flex-direction: column; background: #1e2026; border-left: 1px solid #2b2f37; min-width: 240px; }
.grow { flex: 1; min-height: 0; }
.vsplit { width: 5px; cursor: col-resize; background: #17191e; }
.vsplit:hover, .hsplit:hover { background: #3b82f6; }
.hsplit { height: 5px; cursor: row-resize; background: #17191e; }
.drop { position: fixed; inset: 12px; border: 2px dashed #60a5fa; border-radius: 16px; background: rgba(30, 58, 138, 0.25); display: flex; align-items: center; justify-content: center; font-size: 18px; pointer-events: none; z-index: 90; }
.toasts { position: fixed; right: 16px; bottom: 36px; display: flex; flex-direction: column; gap: 8px; z-index: 200; max-width: 460px; }
.toast { background: #2a2e36; border: 1px solid #3a3e48; border-left: 4px solid #60a5fa; padding: 10px 12px; border-radius: 8px; font-size: 13px; box-shadow: 0 8px 24px rgba(0,0,0,.4); cursor: pointer; word-break: break-word; }
.toast.error { border-left-color: #ef4444; }
.toast.warn { border-left-color: #f59e0b; }
.toast.ok { border-left-color: #22c55e; }
</style>
