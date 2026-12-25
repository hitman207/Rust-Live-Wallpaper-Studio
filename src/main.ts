import "./app.css";
import App from "./App.svelte";
import { mount } from "svelte";

async function start() {
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
    const { installDevMock } = await import("./lib/devMock");
    installDevMock();
  }
  mount(App, { target: document.getElementById("app")! });
}

void start();
