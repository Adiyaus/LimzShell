import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/styles/globals.css";
import { TopPillApp } from "./TopPillApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <TopPillApp />
  </StrictMode>,
);
