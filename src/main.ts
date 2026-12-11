import { createApp } from "vue";
import { createPinia } from "pinia";
import "@fontsource-variable/dm-sans";
import "./styles/main.css";
import App from "./App.vue";
import { lockDownWebview } from "./lib/lockdown";

lockDownWebview();

createApp(App).use(createPinia()).mount("#app");
