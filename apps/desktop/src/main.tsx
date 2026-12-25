import "@fontsource/jetbrains-mono/500.css";
import "@fontsource/jetbrains-mono/700.css";
import "@fontsource/manrope/400.css";
import "@fontsource/manrope/500.css";
import "@fontsource/manrope/600.css";
import "@fontsource/manrope/700.css";
import "@fontsource/manrope/800.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../../design/tokens.css";
import { App } from "./App";
import "./styles/base.css";
import "./styles/shell.css";
import "./styles/views.css";
import "./styles/today.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
