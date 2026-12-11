<script setup lang="ts">
import { ref } from "vue";
import Modal from "./Modal.vue";
import { api } from "../../api";
import { run } from "../../store";
const emit = defineEmits<{ (e: "close"): void }>();
const r = ref(8);
async function apply() {
  if (await run(() => api.feather(r.value))) emit("close");
}
</script>
<template>
  <Modal title="Seçim kenarını yumuşat" @close="emit('close')">
    <label>Yarıçap <input v-model.number="r" type="number" min="0.5" max="250" step="0.5" /> px</label>
    <p class="muted small">Seçim kenarı Gauss bulanıklığıyla yumuşatılır; fırça, silgi, maske ve kopyalama işlemleri kısmi kapsamayı dikkate alır.</p>
    <template #footer>
      <button class="btn" @click="emit('close')">Vazgeç</button>
      <button class="btn primary" @click="apply">Uygula</button>
    </template>
  </Modal>
</template>
