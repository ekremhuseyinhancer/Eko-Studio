import { createApp } from "vue";
import App from "./App.vue";
import "./style.css";

import { api } from "./api";
import { store, applyState } from "./store";
import * as actions from "./actions";

createApp(App).mount("#app");

// Otomatik uçtan uca testler (tauri-driver) için kanca. Yerel uygulamadır;
// web görünümündeki her betik zaten aynı komutlara erişebilir.
(window as unknown as Record<string, unknown>).__eko = { api, store, applyState, actions };
