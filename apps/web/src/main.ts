import { mount } from "svelte";
import App from "./App.svelte";
import { safereload } from "./lib/daemon";
import { initrecorder } from "./recorder";

initrecorder({ onpreload: () => void safereload("chunk") });
const target = document.getElementById("app");
if (!target) throw new Error("Missing app root");
target.replaceChildren();
mount(App, { target });
