<script setup lang="ts">
import Modal from "./Modal.vue";
import { menus } from "../../menus";
import { shortcutLabel } from "../../units";
import { isWeb } from "../../platform/env";
import logoUrl from "../../assets/logo.png";
const version = __APP_VERSION__;
const props = defineProps<{ kind: "shortcuts" | "about" }>();
const emit = defineEmits<{ (e: "close"): void }>();
const toolKeys = [
  ["V", "Taşı / dönüştür"], ["M", "Dikdörtgen seçim (tekrar Shift+M: elips)"], ["L", "Kement"], ["W", "Sihirli değnek"],
  ["C", "Kırp"], ["B", "Fırça"], ["E", "Silgi"], ["I", "Damlalık"], ["T", "Yazı"], ["U", "Şekil"], ["H / Boşluk", "El"], ["Z", "Yakınlaştır"],
  ["[ ]", "Fırça boyutu"], ["Shift / Alt", "Seçime ekle / çıkar"], ["Enter / Esc", "Kırpmayı uygula / sıfırla"],
];
const list = menus.flatMap((m) => m.items.flatMap((i) => (i.sub ? i.sub : [i])).filter((i) => i.shortcut).map((i) => [shortcutLabel(i.shortcut!), `${m.label} › ${i.label}`]));
</script>
<template>
  <Modal :title="props.kind === 'about' ? 'Eko Studio hakkında' : 'Klavye kısayolları'" :width="560" @close="emit('close')">
    <template v-if="props.kind === 'about'">
      <img class="about-logo" :src="logoUrl" alt="Eko Studio logosu" />
      <p><b>Eko Studio {{ version }}</b> — hafif görsel düzenleyici ({{ isWeb ? "web sürümü" : "masaüstü sürümü" }}).</p>
      <p v-if="isWeb" class="small"><a href="indir.html" target="_blank" rel="noopener">Masaüstü sürümünü indir</a> · <a href="yama-notlari.html" target="_blank" rel="noopener">Yama notları</a></p>
      <p v-if="isWeb" class="small">Web sürümünde Rust motoru WebAssembly olarak tarayıcınızda çalışır. Açtığınız dosyalar hiçbir sunucuya yüklenmez; kurtarma kayıtları yalnızca bu tarayıcıda saklanır. Tarayıcı bazı kısayolları kendine ayırır (ör. Ctrl+N, Ctrl+W); bunlar için menüyü kullanın.</p>
      <p class="small">Rust (görüntü işleme, dosya, dışa aktarma) + Tauri v2 + Vue 3. Tüm işlemler cihazınızda yapılır; hesap, sunucu veya dosya yükleme yoktur.</p>
      <p class="small muted">Gömülü yazı tipi: Noto Sans (SIL Open Font License 1.1).</p>
    </template>
    <template v-else>
      <table class="sc">
        <tbody>
          <tr v-for="[k, d] in toolKeys" :key="k"><td><kbd>{{ k }}</kbd></td><td>{{ d }}</td></tr>
          <tr v-for="[k, d] in list" :key="d"><td><kbd>{{ k }}</kbd></td><td>{{ d }}</td></tr>
        </tbody>
      </table>
    </template>
    <template #footer><button class="btn" @click="emit('close')">Kapat</button></template>
  </Modal>
</template>
<style scoped>
.sc { width: 100%; font-size: 12.5px; border-collapse: collapse; }
.sc td { padding: 3px 6px; border-bottom: 1px solid #2f333c; }
kbd { background: #2f333c; border-radius: 4px; padding: 1px 6px; font-family: inherit; }
a { color: #93c5fd; }
.about-logo { width: 72px; height: 72px; float: right; margin: 0 0 8px 12px; }
</style>
