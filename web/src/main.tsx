import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { initSkin } from "./skin";
import { ErrorBoundary, RootError } from "./components/ErrorBoundary";
import "./styles.css";
import "./util.css";
import { applyFontPref } from "./a11y";
import { cellTips } from "./celltip";
import { autoLabels } from "./autolabel";

applyFontPref();
cellTips();
autoLabels();

const start = () => createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary fallback={(error) => <RootError error={error} />}><App /></ErrorBoundary>
  </StrictMode>,
);
const modern = initSkin();
if (modern) void modern.then(start); else start();
