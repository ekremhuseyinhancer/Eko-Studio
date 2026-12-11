<script setup lang="ts">
import { computed } from "vue";
import { active, store } from "../store";
const zoomPct = computed(() => `${(store.view.zoom * 100).toLocaleString("tr-TR", { maximumFractionDigits: 1 })}%`);
</script>
<template>
  <footer class="status">
    <template v-if="store.doc.open">
      <span title="Belge (tuval) ölçüsü">{{ store.doc.width }} × {{ store.doc.height }} px</span>
      <span title="Yakınlaştırma">{{ zoomPct }}</span>
      <span v-if="store.cursorDoc" title="İmleç (belge pikseli)">x {{ store.cursorDoc.x }}, y {{ store.cursorDoc.y }}</span>
      <span v-if="store.doc.selection" title="Seçim sınırları">Seçim: {{ store.doc.selection.w }} × {{ store.doc.selection.h }}</span>
      <span v-if="active" :class="{ warn: store.editTarget === 'mask' }">
        {{ store.editTarget === "mask" ? "Düzenlenen: MASKE" : "Düzenlenen: katman" }} — {{ active.name }}
      </span>
      <span :class="store.doc.dirty ? 'warn' : 'ok'">{{ store.doc.dirty ? "● Kaydedilmemiş değişiklikler" : "Kaydedildi" }}</span>
    </template>
    <span v-else>Belge yok</span>
    <div class="grow" />
    <span v-if="store.busy" class="busy">⏳ {{ store.busy.message }}</span>
    <span v-else-if="store.doc.undoLabel" class="muted">Son işlem: {{ store.doc.undoLabel }}</span>
  </footer>
</template>
<style scoped>
.status { display: flex; gap: 16px; align-items: center; height: 26px; padding: 0 10px; background: #17191e; border-top: 1px solid #2b2f37; font-size: 12px; color: #aeb3bc; white-space: nowrap; overflow: hidden; }
.grow { flex: 1; }
.warn { color: #fbbf24; }
.ok { color: #86efac; }
.busy { color: #93c5fd; }
</style>
