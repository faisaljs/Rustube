import { mount } from "svelte";
import Mobile from "./App.svelte";
import Desktop from "./Desktop.svelte";
declare const __ANDROID__: boolean;
const App = !__ANDROID__ && "__TAURI_INTERNALS__" in window && !/Android/i.test(navigator.userAgent) ? Desktop : Mobile;
import "./app.css";

const app = mount(App, {
  target: document.getElementById("app")!,
});

export default app;