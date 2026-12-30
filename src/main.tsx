import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import "./index.css";
import { api } from "./api";
import { markPlatform } from "./lib/platform";
import { setLanguage } from "./strings";

markPlatform();

/** The first paint is already in the right language; English if the backend cannot tell. */
async function launch() {
  setLanguage(await api.getLanguage().catch(() => "en" as const));
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
void launch();
