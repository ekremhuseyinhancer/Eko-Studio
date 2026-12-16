<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { menus, type MenuItem } from "../menus";
import { shortcutLabel } from "../units";
import logoUrl from "../assets/logo.png";
import UpdateNotice from "./UpdateNotice.vue";

const open = ref<number | null>(null);
const sub = ref<string | null>(null);
const root = ref<HTMLElement>();

function toggle(i: number) {
  open.value = open.value === i ? null : i;
  sub.value = null;
}
function hover(i: number) {
  if (open.value !== null) open.value = i;
}
function exec(it: MenuItem) {
  if (it.sub || it.sep) return;
  if (it.enabled && !it.enabled()) return;
  open.value = null;
  sub.value = null;
  it.run?.();
}
function onDoc(e: MouseEvent) {
  if (root.value && !root.value.contains(e.target as Node)) open.value = null;
}
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") open.value = null;
}
onMounted(() => {
  document.addEventListener("mousedown", onDoc);
  document.addEventListener("keydown", onKey);
});
onBeforeUnmount(() => {
  document.removeEventListener("mousedown", onDoc);
  document.removeEventListener("keydown", onKey);
});
const en = (it: MenuItem) => !it.enabled || it.enabled();
</script>

<template>
  <nav ref="root" class="menubar" role="menubar">
    <img class="brand" :src="logoUrl" alt="Eko Studio" title="Eko Studio" draggable="false" />
    <div v-for="(m, i) in menus" :key="m.label" class="menu">
      <button class="menu-title" :class="{ on: open === i }" role="menuitem" @mousedown.prevent="toggle(i)" @mouseenter="hover(i)">
        {{ m.label }}
      </button>
      <div v-if="open === i" class="dropdown" role="menu">
        <template v-for="(it, k) in m.items" :key="k">
          <div v-if="it.sep" class="sep" />
          <div
            v-else
            class="item"
            :class="{ disabled: !en(it), hasSub: !!it.sub }"
            role="menuitem"
            :aria-disabled="!en(it)"
            @mouseenter="sub = it.sub ? it.label! : null"
            @click="exec(it)"
          >
            <span class="check">{{ it.checked && it.checked() ? "✓" : "" }}</span>
            <span class="lbl">{{ it.label }}</span>
            <span class="sc">{{ it.shortcut ? shortcutLabel(it.shortcut) : it.sub ? "›" : "" }}</span>
            <div v-if="it.sub && sub === it.label" class="dropdown subm">
              <template v-for="(s, j) in it.sub" :key="j">
                <div v-if="s.sep" class="sep" />
                <div v-else class="item" :class="{ disabled: !en(s) }" @click.stop="exec(s)">
                  <span class="check">{{ s.checked && s.checked() ? "✓" : "" }}</span>
                  <span class="lbl">{{ s.label }}</span>
                  <span class="sc">{{ s.shortcut ? shortcutLabel(s.shortcut) : "" }}</span>
                </div>
              </template>
            </div>
          </div>
        </template>
      </div>
    </div>
    <UpdateNotice />
  </nav>
</template>

<style scoped>
.brand { width: 20px; height: 20px; margin: 0 6px 0 2px; flex: none; user-select: none; }
.menubar { display: flex; gap: 2px; padding: 0 6px; height: 30px; align-items: center; background: #17191e; border-bottom: 1px solid #2b2f37; }
.menu { position: relative; }
.menu-title { background: none; border: 0; color: #d7dae0; padding: 5px 10px; border-radius: 5px; font-size: 13px; }
.menu-title:hover, .menu-title.on { background: #2a2e37; }
.dropdown { position: absolute; top: 100%; left: 0; min-width: 300px; background: #23262d; border: 1px solid #383c46; border-radius: 8px; padding: 5px; z-index: 50; box-shadow: 0 12px 32px rgba(0,0,0,.5); }
.subm { top: -6px; left: calc(100% - 4px); }
.item { position: relative; display: flex; align-items: center; gap: 8px; padding: 6px 10px; border-radius: 5px; font-size: 13px; cursor: default; white-space: nowrap; }
.item:hover:not(.disabled) { background: #3b82f6; color: white; }
.item.disabled { color: #6b7280; }
.check { width: 14px; }
.lbl { flex: 1; }
.sc { color: #9aa0aa; font-size: 12px; }
.item:hover:not(.disabled) .sc { color: #e5e7eb; }
.sep { height: 1px; background: #383c46; margin: 4px 6px; }
</style>
