<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, ref, watch } from "vue";
import { save } from "@tauri-apps/plugin-dialog";
import Modal from "./Modal.vue";
import OutputSizeEditor from "./OutputSizeEditor.vue";
import CompareView from "./CompareView.vue";
import { api } from "../../api";
import { store, toast } from "../../store";
import { formatBytes, formatExact, reduction, toBytes, type SizeUnit } from "../../units";
import { isWeb } from "../../platform/env";
import { saveBytes } from "../../platform/files";
import type { CompressRequest, CompressStart, ImageFormat, OutputSize } from "../../types";

const emit = defineEmits<{ (e: "close"): void }>();
const req = reactive<CompressRequest>({
  format: "jpeg",
  mode: "target-size",
  quality: 85,
  targetBytes: 258000,
  png: { level: 3, allowColorReduction: false, maxColors: 256 },
  jpegBackground: "#ffffffff",
});
const targetValue = ref(258);
const unit = ref<SizeUnit>("KB");
const size = ref<OutputSize>({ mode: "document" });
const result = ref<CompressStart | null>(null);
const stale = ref(false);
const working = ref(false);
const progress = ref<{ fraction: number; message: string } | null>(null);
let jobHint = 0;
const before = ref<ImageBitmap | null>(null);
const after = ref<ImageBitmap | null>(null);

watch([() => ({ ...req, png: { ...req.png } }), targetValue, unit, size], () => {
  if (result.value) stale.value = true;
}, { deep: true });

const qualityHelp = computed(() => ({
  jpeg: "JPEG kalitesi 1–100 (libjpeg ölçeği). Hedef modunda bu değer aranacak en yüksek kalitedir.",
  webp: isWeb
    ? "WebP kalitesi 0–100 (web sürümünde saf Rust webp-lossy kodlayıcısı; libwebp ölçeğine yakın ama aynı değil, JPEG ile de aynı anlama gelmez). Şeffaflık korunur."
    : "WebP kalitesi 0–100 (libwebp ölçeği; JPEG ile aynı anlama gelmez). Şeffaflık korunur.",
  png: "PNG kayıpsızdır; “kalite” yoktur. Boyut, kayıpsız optimizasyonla ve yalnızca izin verirseniz renk azaltmayla küçülür.",
}[req.format]));

async function compute() {
  req.targetBytes = toBytes(targetValue.value, unit.value);
  working.value = true;
  stale.value = false;
  progress.value = { fraction: 0, message: "Hazırlanıyor…" };
  try {
    jobHint = await api.nextJobId();
    const r = await api.compressStart({ ...req, png: { ...req.png } }, size.value, jobHint, (p) => {
      progress.value = { fraction: p.fraction, message: p.message };
    });
    result.value = r;
    const bytes = await api.compressBytes(r.job);
    const mime = { jpeg: "image/jpeg", webp: "image/webp", png: "image/png" }[r.report.format];
    after.value?.close();
    after.value = await createImageBitmap(new Blob([bytes as BlobPart], { type: mime }));
    const raw = await api.outputRgba(size.value);
    const dv = new DataView(raw.buffer, raw.byteOffset, 8);
    const w = dv.getUint32(0, true), h = dv.getUint32(4, true);
    before.value?.close();
    before.value = await createImageBitmap(new ImageData(new Uint8ClampedArray(raw.buffer, raw.byteOffset + 8, w * h * 4), w, h));
    if (bytes.length !== r.report.size) toast("Uyarı: önizleme baytları rapordan farklı.", "error");
  } catch (e) {
    const msg = String(e);
    toast(msg.includes("iptal") ? "Sıkıştırma iptal edildi." : msg, msg.includes("iptal") ? "info" : "error");
  } finally {
    working.value = false;
    progress.value = null;
  }
}

async function cancel() {
  if (working.value) await api.compressCancel(jobHint);
}

async function saveResult() {
  const r = result.value;
  if (!r || stale.value) return;
  const ext = r.report.format === "jpeg" ? "jpg" : r.report.format;
  const base = store.doc.title.replace(/\.[^.]+$/, "") || "gorsel";
  if (isWeb) {
    try {
      // önizlemede gösterilen baytların kendisi kaydedilir
      const bytes = await api.compressBytes(r.job);
      const mime = { jpeg: "image/jpeg", webp: "image/webp", png: "image/png" }[r.report.format];
      const s = await saveBytes(`${base}-sikistirilmis.${ext}`, bytes, { description: r.report.format.toUpperCase(), mime, ext: r.report.format === "jpeg" ? ["jpg", "jpeg"] : [ext] });
      if (!s) return;
      toast(`${s.downloaded ? "İndirildi" : "Kaydedildi"}: ${s.name} — ${formatBytes(bytes.length)} (${formatExact(bytes.length)}), önizlemedeki dosyanın aynısı.`, "ok", 9000);
      emit("close");
    } catch (e) {
      toast(String(e), "error");
    }
    return;
  }
  const p = await save({ defaultPath: `${base}-sikistirilmis.${ext}`, filters: [{ name: r.report.format.toUpperCase(), extensions: r.report.format === "jpeg" ? ["jpg", "jpeg"] : [ext] }] });
  if (!p) return;
  const path = /\.[a-z0-9]+$/i.test(p) ? p : `${p}.${ext}`;
  try {
    const s = await api.compressSave(r.job, path);
    toast(`Kaydedildi: ${s.path} — ${formatBytes(s.bytes)} (${formatExact(s.bytes)}), önizlemedeki dosyanın aynısı.`, "ok", 9000);
    emit("close");
  } catch (e) {
    toast(String(e), "error");
  }
}

const original = computed(() => result.value?.sourceFileBytes ?? null);
const red = computed(() => {
  const r = result.value;
  if (!r) return null;
  const base = r.sourceFileBytes ?? r.rawBytes;
  return reduction(base, r.report.size);
});
const fmtLabel = (f: ImageFormat) => ({ jpeg: "JPEG", webp: "WebP", png: "PNG" }[f]);
onBeforeUnmount(() => {
  before.value?.close();
  after.value?.close();
  if (working.value) api.compressCancel(jobHint);
});
</script>

<template>
  <Modal title="Sıkıştırarak kaydet" :width="820" @close="emit('close')">
    <p class="muted small">Belge ve katmanlar değişmez. Sonuç, gerçekten kodlanmış dosyanın ölçülen boyutudur; önizlenen dosya ile kaydedilen dosya bayt bayt aynıdır. Birimler: 1 KB = 1000 bayt, 1 MB = 1000 KB.</p>
    <div class="cols">
      <div class="col">
        <div class="seg wide">
          <button v-for="f in (['jpeg', 'webp', 'png'] as ImageFormat[])" :key="f" :class="{ on: req.format === f }" @click="req.format = f">{{ fmtLabel(f) }}</button>
        </div>
        <div class="seg wide">
          <button :class="{ on: req.mode === 'quality' }" @click="req.mode = 'quality'">Kaliteye göre</button>
          <button :class="{ on: req.mode === 'target-size' }" @click="req.mode = 'target-size'">Hedef dosya boyutuna göre</button>
        </div>
        <p class="muted small">{{ qualityHelp }}</p>
        <label v-if="req.format !== 'png'">{{ req.mode === "quality" ? "Kalite" : "En yüksek kalite" }}
          <input v-model.number="req.quality" type="range" :min="req.format === 'jpeg' ? 1 : 0" max="100" />
          <input v-model.number="req.quality" type="number" :min="req.format === 'jpeg' ? 1 : 0" max="100" style="width: 60px" />
        </label>
        <div v-if="req.mode === 'target-size'" class="row">
          <label>Hedef: en fazla <input v-model.number="targetValue" type="number" min="1" step="1" style="width: 90px" /></label>
          <select v-model="unit"><option value="KB">KB</option><option value="MB">MB</option></select>
          <span class="muted small">= {{ formatExact(toBytes(targetValue, unit)) }}</span>
        </div>
        <fieldset v-if="req.format === 'png'">
          <legend>PNG seçenekleri</legend>
          <label>Kayıpsız optimizasyon düzeyi <input v-model.number="req.png.level" type="range" min="0" max="6" /> {{ req.png.level }}</label>
          <label class="chk"><input v-model="req.png.allowColorReduction" type="checkbox" /> Renk azaltmaya izin ver (kayıplı, paletli PNG)</label>
          <label v-if="req.png.allowColorReduction && req.mode === 'quality'">Azami renk <input v-model.number="req.png.maxColors" type="number" min="2" max="256" style="width: 70px" /></label>
          <p v-if="req.png.allowColorReduction && req.mode === 'target-size'" class="muted small">Hedefe kayıpsız ulaşılamazsa sırasıyla 256, 128, 64, 32, 16 renk denenir.</p>
        </fieldset>
        <label v-if="req.format === 'jpeg'">Şeffaf alanların rengi
          <input type="color" :value="req.jpegBackground.slice(0, 7)" @input="req.jpegBackground = ($event.target as HTMLInputElement).value + 'ff'" />
        </label>
        <OutputSizeEditor v-model="size" note="Varsayılan: piksel ölçüleri korunur. Çözünürlük yalnızca burada siz seçerseniz değişir." />
      </div>

      <div class="col">
        <div v-if="working" class="progress">
          <div class="bar"><div :style="{ width: Math.round((progress?.fraction ?? 0) * 100) + '%' }" /></div>
          <span class="small">{{ progress?.message }}</span>
          <button class="btn sm" @click="cancel">İptal</button>
        </div>
        <template v-if="result">
          <div class="status" :class="result.report.reached === false ? 'bad' : 'good'">
            {{ result.report.message }}
          </div>
          <ul v-if="result.report.suggestions.length" class="sugg">
            <li v-for="s in result.report.suggestions" :key="s">{{ s }}</li>
          </ul>
          <p v-if="stale" class="small warn">Ayarlar değişti; kaydetmeden önce yeniden hesaplayın.</p>
          <table class="stats">
            <tbody>
              <tr><td>Kaynak dosya</td><td>{{ original != null ? `${formatBytes(original)} (${formatExact(original)})` : "bilinmiyor (belge dosyadan açılmadı)" }}</td></tr>
              <tr><td>Sıkıştırılmamış (RGBA)</td><td>{{ formatBytes(result.rawBytes) }}</td></tr>
              <tr><td>Sonuç</td><td><b>{{ formatBytes(result.report.size) }}</b> ({{ formatExact(result.report.size) }})</td></tr>
              <tr><td>Ölçüler</td><td>{{ result.report.width }} × {{ result.report.height }} px</td></tr>
              <tr><td>Küçülme</td><td>{{ red != null ? `%${red.toFixed(1)}` : "—" }} <span class="muted small">({{ original != null ? "kaynak dosyaya göre" : "sıkıştırılmamış veriye göre" }})</span></td></tr>
              <tr><td>Ayar</td><td>{{ result.report.setting }}</td></tr>
              <tr v-if="result.report.targetBytes"><td>Hedef</td><td>≤ {{ formatBytes(result.report.targetBytes) }} — {{ result.report.reached ? "ulaşıldı" : "ulaşılamadı" }}</td></tr>
            </tbody>
          </table>
          <details>
            <summary class="small">Denemeler ({{ result.report.attempts.length }} kodlama)</summary>
            <ul class="small"><li v-for="(t, i) in result.report.attempts" :key="i">{{ t.label }}: {{ formatBytes(t.bytes) }}</li></ul>
          </details>
        </template>
        <p v-else-if="!working" class="muted small">Ayarları seçip “Hesapla”ya basın. Kaydetmeden önce sonucu ve önizlemeyi görürsünüz.</p>
      </div>
    </div>
    <CompareView v-if="result" :before="before" :after="after" />
    <template #footer>
      <button class="btn" @click="emit('close')">Kapat</button>
      <button class="btn" :disabled="working" @click="compute">{{ result ? "Yeniden hesapla" : "Hesapla" }}</button>
      <button class="btn primary" :disabled="!result || stale || working" @click="saveResult">Kaydet…</button>
    </template>
  </Modal>
</template>

<style scoped>
.cols { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; }
.col { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
.status { padding: 8px 10px; border-radius: 6px; font-size: 13px; }
.status.good { background: #12301f; color: #86efac; border: 1px solid #166534; }
.status.bad { background: #3a1616; color: #fca5a5; border: 1px solid #7f1d1d; }
.sugg { margin: 0; padding-left: 18px; font-size: 12.5px; color: #fcd34d; }
.stats { width: 100%; border-collapse: collapse; font-size: 12.5px; }
.stats td { padding: 3px 4px; border-bottom: 1px solid #2f333c; vertical-align: top; }
.stats td:first-child { color: #9aa0aa; width: 40%; }
.progress { display: flex; align-items: center; gap: 8px; }
.progress .bar { flex: 1; height: 6px; background: #2f333c; border-radius: 3px; overflow: hidden; }
.progress .bar div { height: 100%; background: #3b82f6; transition: width 0.15s; }
</style>
