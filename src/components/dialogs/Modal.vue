<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";
const props = defineProps<{ title: string; width?: number }>();
const emit = defineEmits<{ (e: "close"): void }>();
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.stopPropagation();
    emit("close");
  }
}
onMounted(() => window.addEventListener("keydown", onKey, true));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey, true));
</script>

<template>
  <div class="backdrop" @mousedown.self="emit('close')">
    <div class="modal" role="dialog" aria-modal="true" :aria-label="props.title" :style="{ width: (props.width ?? 440) + 'px' }">
      <header>
        <h3>{{ props.title }}</h3>
        <button class="x" aria-label="Kapat" @click="emit('close')">✕</button>
      </header>
      <div class="content"><slot /></div>
      <footer v-if="$slots.footer"><slot name="footer" /></footer>
    </div>
  </div>
</template>

<style scoped>
.backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.55); display: flex; align-items: center; justify-content: center; z-index: 100; }
.modal { background: #23262d; border: 1px solid #3a3e48; border-radius: 12px; box-shadow: 0 24px 64px rgba(0, 0, 0, 0.6); max-width: calc(100vw - 40px); max-height: calc(100vh - 40px); display: flex; flex-direction: column; }
header { display: flex; align-items: center; justify-content: space-between; padding: 12px 16px; border-bottom: 1px solid #343842; }
h3 { margin: 0; font-size: 15px; font-weight: 600; }
.x { background: none; border: 0; color: #9aa0aa; font-size: 14px; }
.content { padding: 14px 16px; overflow: auto; display: flex; flex-direction: column; gap: 10px; }
footer { display: flex; justify-content: flex-end; gap: 8px; padding: 12px 16px; border-top: 1px solid #343842; }
</style>
