import React from "react";
import ReactDOM from "react-dom/client";
import App, { ErrorBoundary } from "./App";
import "./index.css";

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
