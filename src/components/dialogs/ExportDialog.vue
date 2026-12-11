<script setup lang="ts">
import { reactive, ref, watch } from "vue";
import { save } from "@tauri-apps/plugin-dialog";
import Modal from "./Modal.vue";
import OutputSizeEditor from "./OutputSizeEditor.vue";
import { api } from "../../api";
import { run, store, toast } from "../../store";
import { formatBytes, formatExact } from "../../units";
import { isWeb } from "../../platform/env";
import { saveBytes } from "../../platform/files";
import type { EncodeOptions, ImageFormat, OutputSize } from "../../types";

const emit = defineEmits<{ (e: "close"): void }>();
const format = ref<ImageFormat>("png");
const opts = reactive<EncodeOptions>({ jpegQuality: 90, jpegBackground: "#ffffffff", webpQuality: 90, webpLossless: false, pngLevel: 2 });
const size = ref<OutputSize>({ mode: "document" });
const dims = ref<[number, number] | null>(null);
watch(size, async (s) => { dims.value = (await api.outputDims(s).catch((e) => { dims.value = null; toast(String(e), "error"); return null; })) ?? null; }, { immediate: true, deep: true });

async function doExport() {
  const base = store.doc.title.replace(/\.[^.]+$/, "") || "gorsel";
  const ext = format.value === "jpeg" ? "jpg" : format.value;
  const names: Record<ImageFormat, string> = { png: "PNG görseli", jpeg: "JPEG görseli", webp: "WebP görseli" };
  if (isWeb) {
    const out = await run(() => api.exportBytes(format.value, { ...opts }, size.value), "Dışa aktarılıyor…");
    if (!out) return;
    const mime = { png: "image/png", jpeg: "image/jpeg", webp: "image/webp" }[format.value];
    try {
      const r = await saveBytes(`${base}.${ext}`, out.bytes, { description: names[format.value], mime, ext: format.value === "jpeg" ? ["jpg", "jpeg"] : [ext] });
      if (!r) return;
      toast(`${r.downloaded ? "İndirildi" : "Kaydedildi"}: ${r.name} — ${out.width} × ${out.height} px, ${formatBytes(out.bytes.length)} (${formatExact(out.bytes.length)})`, "ok", 8000);
      emit("close");
    } catch (e) {
      toast(`Kaydedilemedi: ${String(e)}`, "error");
    }
    return;
  }
  const p = await save({ defaultPath: `${base}.${ext}`, filters: [{ name: names[format.value], extensions: format.value === "jpeg" ? ["jpg", "jpeg"] : [ext] }] });
  if (!p) return;
  const path = /\.[a-z0-9]+$/i.test(p) ? p : `${p}.${ext}`;
  const r = await run(() => api.exportImage(path, format.value, { ...opts }, size.value), "Dışa aktarılıyor…");
  if (r) {
    toast(`Kaydedildi: ${r.path} — ${r.width} × ${r.height} px, ${formatBytes(r.bytes)} (${formatExact(r.bytes)})`, "ok", 8000);
    emit("close");
  }
}
</script>

<template>
  <Modal title="Normal kaydet (düz görsel)" :width="520" @close="emit('close')">
    <p class="muted small">Belge tek bir görsel olarak düzleştirilir ve seçilen biçimin kendi ayarlarıyla kaydedilir; hedef dosya boyutu zorlanmaz. Katmanlı çalışmanızı korumak için ayrıca “Projeyi kaydet”i kullanın.</p>
    <div class="seg wide">
      <button :class="{ on: format === 'png' }" @click="format = 'png'">PNG</button>
      <button :class="{ on: format === 'jpeg' }" @click="format = 'jpeg'">JPEG</button>
      <button :class="{ on: format === 'webp' }" @click="format = 'webp'">WebP</button>
    </div>
    <fieldset v-if="format === 'png'">
      <legend>PNG ayarları</legend>
      <p class="small">Kayıpsız; şeffaflık korunur.</p>
      <label>Sıkıştırma düzeyi <input v-model.number="opts.pngLevel" type="range" min="0" max="6" /> {{ opts.pngLevel }}</label>
      <p class="muted small">Düzey yalnızca kodlama süresini ve dosya boyutunu etkiler; görüntü kalitesi her düzeyde aynıdır.</p>
    </fieldset>
    <fieldset v-if="format === 'jpeg'">
      <legend>JPEG ayarları</legend>
      <label>Kalite <input v-model.number="opts.jpegQuality" type="range" min="1" max="100" /> <input v-model.number="opts.jpegQuality" type="number" min="1" max="100" style="width: 60px" /></label>
      <label>Şeffaf alanların rengi <input type="color" :value="opts.jpegBackground.slice(0, 7)" @input="opts.jpegBackground = ($event.target as HTMLInputElement).value + 'ff'" /></label>
      <p class="muted small">JPEG şeffaflığı desteklemez; şeffaf ve yarı saydam alanlar bu renkle birleştirilir. Kroma alt örnekleme 4:2:0.</p>
    </fieldset>
    <fieldset v-if="format === 'webp'">
      <legend>WebP ayarları</legend>
      <label class="chk"><input v-model="opts.webpLossless" type="checkbox" /> Kayıpsız</label>
      <label v-if="!opts.webpLossless">Kalite <input v-model.number="opts.webpQuality" type="range" min="0" max="100" /> <input v-model.number="opts.webpQuality" type="number" min="0" max="100" style="width: 60px" /></label>
      <p class="muted small">Şeffaflık korunur. WebP kalite ölçeği JPEG ile aynı anlama gelmez.</p>
    </fieldset>
    <OutputSizeEditor v-model="size" note="Belgenin kendisi değişmez; yalnızca kaydedilen dosyanın ölçüsü." />
    <div class="kv"><span>Belge (tuval)</span><b>{{ store.doc.width }} × {{ store.doc.height }} px</b></div>
    <div class="kv"><span>Kaydedilecek dosya</span><b>{{ dims ? `${dims[0]} × ${dims[1]} px` : "—" }} · {{ format.toUpperCase() }}</b></div>
    <template #footer>
      <button class="btn" @click="emit('close')">Vazgeç</button>
      <button class="btn primary" :disabled="!dims" @click="doExport">Kaydet…</button>
    </template>
  </Modal>
</template>
