<script setup lang="ts">
import { ref, watch } from "vue";
import Modal from "./Modal.vue";
import { api } from "../../api";
import { run, store, toast } from "../../store";

const emit = defineEmits<{ (e: "close"): void }>();
const W0 = store.doc.width, H0 = store.doc.height;
const w = ref(W0);
const h = ref(H0);
const pct = ref(100);
const lock = ref(true);
let guard = false;
watch(w, (v) => { if (guard) return; guard = true; if (lock.value) h.value = Math.max(1, Math.round((v * H0) / W0)); pct.value = Math.round((v / W0) * 1000) / 10; guard = false; });
watch(h, (v) => { if (guard) return; guard = true; if (lock.value) { w.value = Math.max(1, Math.round((v * W0) / H0)); pct.value = Math.round((v / H0) * 1000) / 10; } guard = false; });
watch(pct, (v) => { if (guard) return; guard = true; w.value = Math.max(1, Math.round((W0 * v) / 100)); h.value = Math.max(1, Math.round((H0 * v) / 100)); guard = false; });
async function apply() {
  if (w.value === store.doc.width && h.value === store.doc.height) {
    toast(`Görsel zaten ${w.value} × ${h.value} px; değişiklik yapılmadı.`);
    emit("close");
    return;
  }
  if (await run(() => api.resizeImage(w.value, h.value), "Boyutlandırılıyor…")) emit("close");
}
</script>

<template>
  <Modal title="Görsel boyutu" @close="emit('close')">
    <p class="muted small">Tüm içerik yeni ölçüye ölçeklenir. Kaynak pikseller korunur (dönüşüm olarak saklanır). Tuvali içerik ölçeklenmeden büyütmek için “Tuval boyutu”nu kullanın.</p>
    <div class="kv"><span>Şu anki ölçü</span><b>{{ W0 }} × {{ H0 }} px</b></div>
    <div class="row">
      <label>Genişlik <input v-model.number="w" type="number" min="1" max="20000" /> px</label>
      <label>Yükseklik <input v-model.number="h" type="number" min="1" max="20000" /> px</label>
    </div>
    <div class="row">
      <label class="chk"><input v-model="lock" type="checkbox" /> En-boy oranını kilitle</label>
      <label>Yüzde <input v-model.number="pct" type="number" min="1" max="1000" step="0.1" :disabled="!lock" /> %</label>
    </div>
    <p v-if="!lock && Math.abs(w / h - W0 / H0) > 0.001" class="small warn">Oran kilidi kapalı: içerik yatay/dikey farklı ölçeklenecek (esnetme).</p>
    <template #footer>
      <button class="btn" @click="emit('close')">Vazgeç</button>
      <button class="btn primary" @click="apply">Uygula</button>
    </template>
  </Modal>
</template>
