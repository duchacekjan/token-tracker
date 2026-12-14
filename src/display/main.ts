import { mount } from "svelte";
import "../app.css";
import Display from "./Display.svelte";

const challenge = location.hash.slice(1);
if (challenge) history.replaceState(null, "", "/");
mount(Display, { target: document.body, props: { challenge } });
