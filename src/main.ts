import { mount } from "svelte";
import App from "./App.svelte";
import { apiBase, setBase } from "./lib/api";
import { copyPlain } from "./lib/text";
import "./fonts";
import "./styles.css";

setBase(apiBase());
document.addEventListener("copy", copyPlain);
mount(App, { target: document.getElementById("app")! });
