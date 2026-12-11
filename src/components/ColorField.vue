<script setup lang="ts">
// #rrggbbaa renk alanı: renk seçici + opaklık (%).
import { computed } from "vue";
const props = defineProps<{ modelValue: string; disabled?: boolean; alpha?: boolean }>();
const emit = defineEmits<{ (e: "update:modelValue", v: string): void; (e: "commit"): void }>();
const rgb = computed(() => props.modelValue.slice(0, 7));
const a = computed(() => (props.modelValue.length >= 9 ? parseInt(props.modelValue.slice(7, 9), 16) : 255));
const hexA = (n: number) => Math.round(Math.max(0, Math.min(255, n))).toString(16).padStart(2, "0");
function setRgb(v: string) {
  emit("update:modelValue", v + hexA(a.value));
}
function setA(pct: number) {
  emit("update:modelValue", rgb.value + hexA((pct / 100) * 255));
}
</script>

<template>
  <span class="cf">
    <input type="color" :value="rgb" :disabled="disabled" @input="setRgb(($event.target as HTMLInputElement).value)" @change="emit('commit')" />
    <input
      v-if="alpha"
      class="a"
      type="number"
      min="0"
      max="100"
      :value="Math.round((a / 255) * 100)"
      :disabled="disabled"
      title="Opaklık %"
      @change="setA(+($event.target as HTMLInputElement).value); emit('commit')"
    />
    <span v-if="alpha" class="u">%</span>
  </span>
</template>

<style scoped>
.cf { display: inline-flex; align-items: center; gap: 4px; }
.a { width: 52px; }
.u { color: #8b919c; font-size: 11px; }
</style>
