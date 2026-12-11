import { useEffect, useState } from "react";
import "./App.css";
import { SettingsWindow } from "./components/SettingsWindow";
import { FirstRun } from "./components/FirstRun";
import { LinuxSetup } from "./components/LinuxSetup";
import { getAccessibilityState, type AccessibilityState } from "./lib/tauriBridge";
import { IS_LINUX, IS_MAC } from "./lib/format";

type Gate = AccessibilityState | "loading";

// macOS needs the Accessibility permission and Linux needs the GNOME extension before windows
// can be moved. Windows needs neither, so it skips straight to the Settings window.
const NEEDS_GATE = IS_MAC || IS_LINUX;

// Gate the app on that access (issue 030).
export default function App() {
  const [gate, setGate] = useState<Gate>(NEEDS_GATE ? "loading" : "trusted");

  useEffect(() => {
    if (!NEEDS_GATE) return;
    let active = true;
    let timer: number | undefined;

    const check = async () => {
      try {
        const state = await getAccessibilityState();
        if (!active) return;
        setGate(state);
        // Stop polling once granted; a later regression is re-caught on window focus.
        if (state === "trusted" && timer !== undefined) {
          window.clearInterval(timer);
          timer = undefined;
        }
      } catch {
        // If the backend can't be reached, don't trap the user on the gate.
        if (active) setGate("trusted");
      }
    };

    void check();
    const onFocus = () => void check();
    window.addEventListener("focus", onFocus);
    // Slow poll so granting permission in System Settings advances us without a relaunch.
    timer = window.setInterval(() => void check(), 2000);

    return () => {
      active = false;
      window.removeEventListener("focus", onFocus);
      if (timer !== undefined) window.clearInterval(timer);
    };
  }, []);

  if (gate === "loading") return null;
  if (gate === "trusted") return <SettingsWindow />;
  return IS_LINUX ? <LinuxSetup state={gate} /> : <FirstRun state={gate} />;
}
