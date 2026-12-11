import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/styles/globals.css";
import { SearchOverlayApp } from "./SearchOverlayApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <SearchOverlayApp />
  </StrictMode>,
);
