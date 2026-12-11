<script setup lang="ts">
import { ref } from "vue";
import Modal from "./Modal.vue";
import { api } from "../../api";
import { run, store } from "../../store";
import { confirmDiscard } from "../../actions";

const emit = defineEmits<{ (e: "close"): void }>();
const w = ref(1920);
const h = ref(1080);
const bg = ref<"transparent" | "white" | "color">("white");
const color = ref("#ffffff");
const presets = [
  { label: "Full HD 1920 × 1080", w: 1920, h: 1080 },
  { label: "Kare 1080 × 1080", w: 1080, h: 1080 },
  { label: "Dikey 1080 × 1350", w: 1080, h: 1350 },
  { label: "Hikâye 1080 × 1920", w: 1080, h: 1920 },
  { label: "900 × 600", w: 900, h: 600 },
  { label: "A4 300 dpi 2480 × 3508", w: 2480, h: 3508 },
];
async function create() {
  if (!(await confirmDiscard("yeni belge oluşturmadan önce"))) return;
  const background = bg.value === "transparent" ? null : bg.value === "white" ? "#ffffffff" : color.value + "ff";
  const r = await run(() => api.newDocument(Math.round(w.value), Math.round(h.value), background));
  if (r) {
    store.selected = r.layers.length ? [r.layers[0].id] : [];
    emit("close");
  }
}
</script>

<template>
  <Modal title="Yeni belge" @close="emit('close')">
    <label>Hazır ölçü
      <select @change="(e) => { const p = presets[+(e.target as HTMLSelectElement).value]; if (p) { w = p.w; h = p.h; } }">
        <option value="">Seçin…</option>
        <option v-for="(p, i) in presets" :key="i" :value="i">{{ p.label }}</option>
      </select>
    </label>
    <div class="row">
      <label>Genişlik <input v-model.number="w" type="number" min="1" max="20000" /> px</label>
      <label>Yükseklik <input v-model.number="h" type="number" min="1" max="20000" /> px</label>
    </div>
    <fieldset>
      <legend>Arka plan</legend>
      <label class="chk"><input v-model="bg" type="radio" value="transparent" /> Şeffaf</label>
      <label class="chk"><input v-model="bg" type="radio" value="white" /> Beyaz</label>
      <label class="chk"><input v-model="bg" type="radio" value="color" /> Renk <input v-model="color" type="color" :disabled="bg !== 'color'" /></label>
    </fieldset>
    <template #footer>
      <button class="btn" @click="emit('close')">Vazgeç</button>
      <button class="btn primary" :disabled="!(w >= 1 && h >= 1)" @click="create">Oluştur</button>
    </template>
  </Modal>
</template>
