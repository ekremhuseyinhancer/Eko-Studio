<script setup lang="ts">
// Üst çubuktaki "Güncelleme var" düğmesi ve yama notları penceresi (yalnızca masaüstü).
// Açılışta yalnızca kontrol edilir; kullanıcı "Güncelle"ye basmadan hiçbir şey inmez.
import { onMounted, ref, shallowRef } from "vue";
import type { Update } from "@tauri-apps/plugin-updater";
import Modal from "./dialogs/Modal.vue";
import { store } from "../store";
import { isDesktop } from "../platform/env";
import { fetchReleaseNotes, findUpdate, installUpdate, notesBetween, RELEASE_NOTES_PAGE, SITE_URL, type ReleaseNote } from "../updates";

const update = shallowRef<Update | null>(null);
const notes = ref<ReleaseNote[]>([]);
const notesLoaded = ref(false);
const open = ref(false);
const state = ref<{ installing: boolean; progress: number | null; error: string }>({ installing: false, progress: null, error: "" });

onMounted(async () => {
  if (!isDesktop) return;
  const found = await findUpdate();
  if (!found) return;
  update.value = found;
});

async function show() {
  if (!update.value) return;
  state.value = { installing: false, progress: null, error: "" };
  open.value = true;
  if (!notesLoaded.value) {
    notes.value = notesBetween(await fetchReleaseNotes(), update.value.currentVersion, update.value.version);
    notesLoaded.value = true;
  }
}

function close() {
  if (!state.value.installing) open.value = false;
}

async function start() {
  if (!update.value || state.value.installing) return;
  state.value = { installing: true, progress: null, error: "" };
  try {
    await installUpdate(update.value, (f) => (state.value.progress = f));
  } catch (e) {
    state.value = { installing: false, progress: null, error: describeError(e) };
  }
}

function describeError(e: unknown): string {
  const m = String(e);
  if (/signature/i.test(m)) return "İndirilen paketin imzası doğrulanamadı (dosya bozuk ya da değiştirilmiş olabilir); hiçbir şey kurulmadı.";
  if (/network|connect|timed? ?out|dns|request/i.test(m)) return `İndirme başarısız oldu, internet bağlantınızı kontrol edin. (${m})`;
  return m;
}

const fmtDate = (d: string) => new Date(`${d}T00:00:00`).toLocaleDateString("tr-TR", { day: "numeric", month: "long", year: "numeric" });
</script>

<template>
  <button v-if="update" class="update-btn" type="button" :title="`Eko Studio ${update.version} yüklenmeye hazır`" @click="show">
    <span class="dot" aria-hidden="true" />Güncelleme var
  </button>
  <Modal v-if="open && update" :title="`Eko Studio ${update.version} hazır`" :width="520" @close="close">
    <p class="lead">
      Şu an <b>{{ update.currentVersion }}</b> sürümünü kullanıyorsunuz. “Güncelle”ye basınca yeni sürüm indirilip kurulur ve uygulama yeniden açılır.
    </p>
    <div class="notes" data-testid="update-notes">
      <p v-if="!notesLoaded" class="muted">Yama notları yükleniyor…</p>
      <template v-else-if="notes.length">
        <section v-for="n in notes" :key="n.version">
          <h4>{{ n.version }} · {{ n.title }}</h4>
          <div class="date">{{ fmtDate(n.date) }}</div>
          <template v-for="s in n.sections" :key="s.title">
            <h5>{{ s.title }}</h5>
            <ul><li v-for="(it, i) in s.items" :key="i">{{ it }}</li></ul>
          </template>
        </section>
      </template>
      <p v-else-if="update.body" class="pre">{{ update.body }}</p>
      <p v-else class="muted">Yama notları şu an yüklenemedi. Ayrıntılar: {{ RELEASE_NOTES_PAGE }}</p>
    </div>
    <p v-if="store.doc.open && store.doc.dirty && !state.installing" class="warn">
      Kaydedilmemiş değişiklikleriniz var. Güncellemeden önce kaydedin; uygulama yeniden açılınca kaydedilmemiş değişiklikler kaybolur (son kurtarma kaydı saklanır).
    </p>
    <div v-if="state.installing" class="progress">
      <div class="plabel">{{ state.progress === 1 ? "Kuruluyor…" : "İndiriliyor…" }}</div>
      <div class="bar"><div class="fill" :class="{ pulse: state.progress === null }" :style="{ width: `${Math.round((state.progress ?? 1) * 100)}%` }" /></div>
    </div>
    <p v-if="state.error" class="err">Güncelleme kurulamadı: {{ state.error }}<br />Yeni sürümü siteden indirip kurabilirsiniz: {{ SITE_URL }}indir.html</p>
    <template #footer>
      <button class="btn" :disabled="state.installing" @click="close">Sonra</button>
      <button class="btn primary" :disabled="state.installing" @click="start">{{ state.installing ? "Güncelleniyor…" : "Güncelle" }}</button>
    </template>
  </Modal>
</template>

<style scoped>
.update-btn { margin-left: auto; display: inline-flex; align-items: center; gap: 7px; background: #14532d; color: #bbf7d0; border: 1px solid #166534; border-radius: 6px; padding: 3px 10px; font-size: 12.5px; font-weight: 600; }
.update-btn:hover { background: #166534; color: white; }
.dot { width: 7px; height: 7px; border-radius: 50%; background: #4ade80; }
.lead { margin: 0; font-size: 13px; color: #c9cdd4; }
.notes { max-height: 46vh; overflow: auto; border: 1px solid #343842; border-radius: 8px; padding: 10px 12px; background: #1d2026; font-size: 13px; }
.notes section + section { margin-top: 12px; padding-top: 10px; border-top: 1px solid #343842; }
h4 { margin: 0; font-size: 14px; }
h5 { margin: 8px 0 2px; font-size: 12px; text-transform: uppercase; letter-spacing: .04em; color: #9aa0aa; }
.date { font-size: 12px; color: #8b919b; }
ul { margin: 2px 0 0; padding-left: 18px; }
li { margin: 2px 0; }
.pre { white-space: pre-line; margin: 0; }
.muted { color: #9aa0aa; margin: 0; }
.warn { margin: 0; background: #3b2f12; border: 1px solid #a16207; color: #fde68a; border-radius: 8px; padding: 8px 10px; font-size: 12.5px; }
.err { margin: 0; background: #3b1414; border: 1px solid #b91c1c; color: #fecaca; border-radius: 8px; padding: 8px 10px; font-size: 12.5px; word-break: break-word; }
.plabel { font-size: 12.5px; color: #c9cdd4; margin-bottom: 4px; }
.bar { height: 7px; background: #2f333c; border-radius: 999px; overflow: hidden; }
.fill { height: 100%; background: #22c55e; transition: width .2s; }
.pulse { animation: pulse 1.2s ease-in-out infinite; }
@keyframes pulse { 50% { opacity: .45; } }
</style>
