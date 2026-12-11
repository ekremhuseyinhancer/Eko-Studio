<script setup lang="ts">
import Modal from "./Modal.vue";
import { confirmState } from "../../actions";
</script>
<template>
  <Modal v-if="confirmState.req" :title="confirmState.req.title" :width="460" @close="confirmState.req.resolve('cancel')">
    <p>{{ confirmState.req.message }}</p>
    <template #footer>
      <button
        v-for="b in confirmState.req.buttons"
        :key="b.id"
        class="btn"
        :class="{ primary: b.primary, danger: b.danger }"
        @click="confirmState.req!.resolve(b.id)"
      >{{ b.label }}</button>
    </template>
  </Modal>
</template>
