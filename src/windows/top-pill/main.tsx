import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/styles/globals.css";
import { ShellMotionProvider } from "@/shared/motion/ShellMotionProvider";
import { TopPillApp } from "./TopPillApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ShellMotionProvider>
      <TopPillApp />
    </ShellMotionProvider>
  </StrictMode>,
);
