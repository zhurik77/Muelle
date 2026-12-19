import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Center } from "./Center";
import "./styles.css";
import "./center.css";
import "./notifications.css";
import "./plugin-catalog.css";
import "./spaces.css";
import "./nook.css";
import "./nook-modules.css";
import "./spectrum.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {getCurrentWindow().label === "center" ? <Center /> : <App />}
  </StrictMode>,
);
