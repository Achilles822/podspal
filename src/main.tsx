import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "glisse/styles.css";

import "./styles/global.css";
import { syncWindowTheme } from "./lib/tauri";
import { PanelView } from "./views/PanelView";
import { PopupView } from "./views/PopupView";

function syncSystemTheme() {
  const media = window.matchMedia("(prefers-color-scheme: dark)");
  const apply = () => {
    document.documentElement.dataset.theme = media.matches ? "dark" : "light";
    void syncWindowTheme(media.matches);
  };
  apply();
  media.addEventListener("change", apply);
}

syncSystemTheme();

const params = new URLSearchParams(window.location.search);
const windowRole = params.get("window") ?? "panel";

createRoot(document.getElementById("root")!).render(
  <StrictMode>{windowRole === "popup" ? <PopupView /> : <PanelView />}</StrictMode>
);
