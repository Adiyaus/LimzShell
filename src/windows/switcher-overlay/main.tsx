import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/styles/globals.css";
import { SwitcherOverlayApp } from "./SwitcherOverlayApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <SwitcherOverlayApp />
  </StrictMode>,
);
