<script setup lang="ts">
// Tuval + isteğe bağlı cetveller (Görünüm → Cetveller, Ctrl+R).
import CanvasView from "./CanvasView.vue";
import Ruler from "./Ruler.vue";
import { store } from "../store";
</script>

<template>
  <div class="canvas-area" :class="{ 'with-rulers': store.showRulers }">
    <template v-if="store.showRulers">
      <div class="corner" title="Cetvel birimi: piksel">px</div>
      <Ruler class="rh" :horizontal="true" />
      <Ruler class="rv" :horizontal="false" />
    </template>
    <CanvasView class="cv-area" />
  </div>
</template>

<style scoped>
.canvas-area { flex: 1; min-width: 0; display: flex; }
.canvas-area.with-rulers { display: grid; grid-template-columns: 20px 1fr; grid-template-rows: 20px 1fr; }
.corner { background: #202329; border-right: 1px solid #2b2f37; border-bottom: 1px solid #2b2f37; color: #6b7280; font-size: 9px; display: flex; align-items: center; justify-content: center; user-select: none; }
.rh { grid-column: 2; grid-row: 1; min-width: 0; }
.rv { grid-column: 1; grid-row: 2; min-height: 0; }
.with-rulers .cv-area { grid-column: 2; grid-row: 2; min-width: 0; min-height: 0; }
</style>
