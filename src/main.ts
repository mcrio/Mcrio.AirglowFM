import { createApp } from "vue";
import { createPinia } from "pinia";
import "@fontsource-variable/dm-sans";
import "./styles/main.css";
import App from "./App.vue";
import { i18n } from "./i18n";
import { lockDownWebview } from "./lib/lockdown";
import { useLanguageStore } from "./stores/language";

lockDownWebview();

const pinia = createPinia();
const app = createApp(App).use(pinia).use(i18n);
// Pick the language before the first render, so nothing flashes in English.
void useLanguageStore(pinia)
  .load()
  .finally(() => app.mount("#app"));
