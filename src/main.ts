import { createApp } from "vue";
import { createPinia } from "pinia";
import "@fontsource-variable/dm-sans";
import "./styles/main.css";
import App from "./App.vue";
import { i18n } from "./i18n";
import { lockDownWebview } from "./lib/lockdown";
import { useLanguageStore } from "./stores/language";
import { useThemeStore } from "./stores/theme";

lockDownWebview();

const pinia = createPinia();
const app = createApp(App).use(pinia).use(i18n);
// Pick the language and theme before the first render, so nothing flashes in English or in the
// wrong theme. index.html starts dark (the default) for the moment before this script runs.
void Promise.allSettled([useLanguageStore(pinia).load(), useThemeStore(pinia).load()]).finally(() =>
  app.mount("#app"),
);
