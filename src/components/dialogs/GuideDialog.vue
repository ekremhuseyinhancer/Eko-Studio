<script setup lang="ts">
import { computed, ref } from "vue";
import Modal from "./Modal.vue";
import { store } from "../../store";
import { addGuide } from "../../guides";
const emit = defineEmits<{ (e: "close"): void }>();
const horizontal = ref(false);
const unit = ref<"px" | "%">("px");
const value = ref(0);
const limit = computed(() => (horizontal.value ? store.doc.height : store.doc.width));
const pos = computed(() => (unit.value === "%" ? (value.value / 100) * limit.value : value.value));
const valid = computed(() => Number.isFinite(pos.value) && pos.value >= 0 && pos.value <= limit.value);
async function apply() {
  if (!valid.value) return;
  store.showGuides = true;
  await addGuide({ horizontal: horizontal.value, pos: Math.round(pos.value * 2) / 2 });
  emit("close");
}
</script>
<template>
  <Modal title="Yeni kılavuz" @close="emit('close')">
    <div class="seg" style="margin-bottom: 10px">
      <button :class="{ on: !horizontal }" @click="horizontal = false">Dikey (x)</button>
      <button :class="{ on: horizontal }" @click="horizontal = true">Yatay (y)</button>
    </div>
    <label>
      Konum
      <input v-model.number="value" type="number" min="0" :max="unit === '%' ? 100 : limit" step="1" @keydown.enter="apply" />
      <select v-model="unit"><option value="px">px</option><option value="%">%</option></select>
    </label>
    <p class="muted small">
      Tuval {{ store.doc.width }} × {{ store.doc.height }} px. Kılavuz {{ horizontal ? "y" : "x" }} = {{ Math.round(pos * 2) / 2 }} px konumuna eklenir.
      Kılavuzlar dışa aktarılan görsele girmez, projeyle birlikte kaydedilir.
    </p>
    <p v-if="!valid" class="small" style="color: #f87171">Konum 0 ile {{ limit }} px arasında olmalı.</p>
    <template #footer>
      <button class="btn" @click="emit('close')">Vazgeç</button>
      <button class="btn primary" :disabled="!valid" @click="apply">Ekle</button>
    </template>
  </Modal>
</template>
