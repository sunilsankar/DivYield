import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ThemeProvider } from "./context/ThemeContext";
import "./index.css";

// Inside the Tauri shell, plain external anchors never reach the system
// browser, so one delegated handler covers every link in the app.
if ("__TAURI_INTERNALS__" in window) {
  const openerPromise = import("@tauri-apps/plugin-opener");
  document.addEventListener("click", (event) => {
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey) return;
    const target = event.target as Element | null;
    const anchor = target?.closest?.("a[href]");
    if (!anchor) return;
    const href = anchor.getAttribute("href") ?? "";
    if (!/^https?:\/\//i.test(href)) return;
    event.preventDefault();
    openerPromise
      .then(({ openUrl }) => openUrl(href))
      .catch(() => {
        window.open(href, "_blank", "noopener,noreferrer");
      });
  });
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <ThemeProvider>
      <App />
    </ThemeProvider>
  </React.StrictMode>
);
