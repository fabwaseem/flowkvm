import React from "react";
import ReactDOM from "react-dom/client";
import App, { ErrorBoundary } from "./App";
import "./index.css";
import { api } from "./lib/api";
import { setLanguage } from "./lib/i18n";

const render = () =>
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      {/* Last line of defence: a crash shows a message instead of a blank window. */}
      <div className="h-full">
        <ErrorBoundary root>
          <App />
        </ErrorBoundary>
      </div>
    </React.StrictMode>,
  );

// The chosen language first, so the first paint is already translated.
api
  .config()
  .then((c) => setLanguage(c.app.language))
  .catch(() => {})
  .finally(render);
