import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/styles/globals.css";
import { BottomDockApp } from "./BottomDockApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <BottomDockApp />
  </StrictMode>,
);
