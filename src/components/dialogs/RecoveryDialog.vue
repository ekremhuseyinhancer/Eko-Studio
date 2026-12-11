<script setup lang="ts">
import { onMounted, ref } from "vue";
import Modal from "./Modal.vue";
import { api } from "../../api";
import { run, store } from "../../store";
import { confirmDiscard } from "../../actions";
import type { RecoveryMeta } from "../../types";

const emit = defineEmits<{ (e: "close"): void }>();
const items = ref<RecoveryMeta[]>([]);
async function load() {
  items.value = (await run(() => api.recoveryList())) ?? [];
}
onMounted(load);
async function restore(m: RecoveryMeta) {
  if (!(await confirmDiscard("kurtarma kaydını açmadan önce"))) return;
  const r = await run(() => api.recoveryOpen(m.docId), "Kurtarma kaydı açılıyor…");
  if (r) {
    store.selected = r.layers.length ? [r.layers[0].id] : [];
    emit("close");
  }
}
async function discard(m: RecoveryMeta) {
  await api.recoveryDiscard(m.docId);
  await load();
}
const when = (s: number) => new Date(s * 1000).toLocaleString("tr-TR");
</script>
<template>
  <Modal title="Kurtarma kayıtları" :width="520" @close="emit('close')">
    <p class="muted small">Eko Studio, kaydedilmemiş değişiklikleri düzenli aralıklarla uygulama veri klasörüne ayrı bir kurtarma dosyası olarak yazar. Asıl proje dosyanızın üzerine yazılmaz.</p>
    <p v-if="!items.length" class="small">Kurtarma kaydı yok.</p>
    <div v-for="m in items" :key="m.docId" class="it">
      <div>
        <b>{{ m.title }}</b>
        <div class="muted small">{{ when(m.savedAtUnix) }}{{ m.originalPath ? ` · ${m.originalPath}` : "" }}</div>
      </div>
      <div class="row">
        <button class="btn sm" @click="discard(m)">Sil</button>
        <button class="btn sm primary" @click="restore(m)">Aç</button>
      </div>
    </div>
    <template #footer><button class="btn" @click="emit('close')">Kapat</button></template>
  </Modal>
</template>
<style scoped>
.it { display: flex; justify-content: space-between; align-items: center; gap: 10px; padding: 8px; border: 1px solid #343842; border-radius: 8px; }
</style>
