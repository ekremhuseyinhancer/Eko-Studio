<script setup lang="ts">
import type { Anchor } from "../../types";
const model = defineModel<Anchor>({ required: true });
const grid: Anchor[] = ["top-left", "top", "top-right", "left", "center", "right", "bottom-left", "bottom", "bottom-right"];
</script>
<template>
  <div class="ap" role="radiogroup" aria-label="Referans noktası">
    <button v-for="a in grid" :key="a" :class="{ on: model === a }" :aria-checked="model === a" role="radio" :title="a" @click="model = a">
      <span />
    </button>
  </div>
</template>
<style scoped>
.ap { display: grid; grid-template-columns: repeat(3, 22px); gap: 3px; }
.ap button { width: 22px; height: 22px; border: 1px solid #454a55; background: #2a2e36; border-radius: 3px; padding: 0; display: flex; align-items: center; justify-content: center; }
.ap button span { width: 6px; height: 6px; border-radius: 50%; background: #6b7280; }
.ap button.on { background: #3b82f6; border-color: #60a5fa; }
.ap button.on span { background: #fff; }
</style>
