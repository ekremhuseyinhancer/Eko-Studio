<script setup lang="ts">
// Çıktı ölçüsü: belge (tuval) ölçüsünden ayrıdır ve belgeyi değiştirmez.
import { ref, watch } from "vue";
import AnchorPicker from "./AnchorPicker.vue";
import { store } from "../../store";
import type { Anchor, FitMode, OutputSize } from "../../types";

const model = defineModel<OutputSize>({ required: true });
const props = defineProps<{ note?: string }>();
const mode = ref<"document" | "percent" | "custom">(model.value.mode);
const percent = ref(model.value.mode === "percent" ? model.value.percent : 50);
const w = ref(model.value.mode === "custom" ? model.value.width : store.doc.width);
const h = ref(model.value.mode === "custom" ? model.value.height : store.doc.height);
const fit = ref<FitMode>(model.value.mode === "custom" ? model.value.fit : "cover");
const anchor = ref<Anchor>(model.value.mode === "custom" ? model.value.anchor : "center");
const padColor = ref<string | null>(model.value.mode === "custom" ? model.value.padding : null);

watch([mode, percent, w, h, fit, anchor, padColor], () => {
  if (mode.value === "document") model.value = { mode: "document" };
  else if (mode.value === "percent") model.value = { mode: "percent", percent: percent.value };
  else model.value = { mode: "custom", width: w.value, height: h.value, fit: fit.value, anchor: anchor.value, padding: fit.value === "contain" ? padColor.value : null };
});
</script>

<template>
  <fieldset>
    <legend>Çıktı ölçüsü</legend>
    <p v-if="props.note" class="muted small">{{ props.note }}</p>
    <label class="chk"><input v-model="mode" type="radio" value="document" /> Belge ölçüsünde ({{ store.doc.width }} × {{ store.doc.height }} px)</label>
    <label class="chk"><input v-model="mode" type="radio" value="percent" /> Oranı koruyarak ölçekle
      <input v-model.number="percent" type="number" min="1" max="1000" step="1" style="width: 70px" :disabled="mode !== 'percent'" /> %</label>
    <label class="chk"><input v-model="mode" type="radio" value="custom" /> Hedef ölçü (esnetmeden)</label>
    <div v-if="mode === 'custom'" class="sub">
      <div class="row">
        <input v-model.number="w" type="number" min="1" max="20000" style="width: 80px" /> ×
        <input v-model.number="h" type="number" min="1" max="20000" style="width: 80px" /> px
        <AnchorPicker v-model="anchor" />
      </div>
      <label class="chk"><input v-model="fit" type="radio" value="cover" /> Kırparak doldur</label>
      <label class="chk"><input v-model="fit" type="radio" value="contain" /> Tamamını sığdır, boşluk ekle</label>
      <div v-if="fit === 'contain'" class="row">
        <label class="chk"><input type="checkbox" :checked="padColor !== null" @change="padColor = ($event.target as HTMLInputElement).checked ? '#ffffffff' : null" /> Boşluğu renkle doldur</label>
        <input v-if="padColor" type="color" :value="padColor.slice(0, 7)" @input="padColor = ($event.target as HTMLInputElement).value + 'ff'" />
        <span v-else class="muted small">(şeffaf; JPEG'de arka plan rengiyle dolar)</span>
      </div>
    </div>
  </fieldset>
</template>

<style scoped>
.sub { margin-left: 22px; display: flex; flex-direction: column; gap: 6px; }
</style>
