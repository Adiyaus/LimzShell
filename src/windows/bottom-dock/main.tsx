import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/styles/globals.css";
import { ShellMotionProvider } from "@/shared/motion/ShellMotionProvider";
import { BottomDockApp } from "./BottomDockApp";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ShellMotionProvider>
      <BottomDockApp />
    </ShellMotionProvider>
  </StrictMode>,
);
