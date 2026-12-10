import { mount } from "svelte";
import App from "./App.svelte";

function applyTheme() {
  const preference = localStorage.getItem("theme") ?? "system";
  document.documentElement.dataset.theme = preference === "system"
    ? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light")
    : preference;
  window.dispatchEvent(new Event("theme-change"));
}
applyTheme();
window.addEventListener("storage", applyTheme);
window.addEventListener("theme-preference-change", applyTheme);
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", applyTheme);

const app = mount(App, { target: document.getElementById("app")! });

export default app;
