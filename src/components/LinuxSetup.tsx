// Linux onboarding: the app moves windows through its GNOME Shell extension, which has to be
// installed once and is only picked up at the next login. "never_asked" = not installed yet;
// "denied" = installed but GNOME hasn't loaded it. App polls, so this closes itself once the
// extension answers.

import { useState } from "react";
import { errorMessage, promptAccessibility } from "../lib/tauriBridge";

const ENABLE_CMD = "gnome-extensions enable jc-grid-manager@jochristianto.com";

export function LinuxSetup({ state }: { state: "never_asked" | "denied" }) {
  const [error, setError] = useState<string | null>(null);

  async function install() {
    setError(null);
    try {
      await promptAccessibility();
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  return (
    <div className="firstrun">
      <div className="firstrun-card">
        <h1>Enable window management</h1>
        <p className="firstrun-lead">
          GNOME only lets its own extensions move other apps' windows, so JC Grid Manager needs its
          small <b>companion extension</b>. Nothing works until it is running.
        </p>

        {state === "never_asked" ? (
          <>
            <button className="firstrun-cta" onClick={() => void install()}>
              Install GNOME Extension
            </button>
            <p className="hint">Installs for your user only. No password needed.</p>
          </>
        ) : (
          <>
            <p>
              <b>Log out and back in</b> to finish — GNOME only picks up new extensions at login.
            </p>
            <div className="firstrun-stale">
              <h3>Still here after logging back in?</h3>
              <p>Make sure the extension is enabled by running this in a terminal:</p>
              <div className="firstrun-cmd">
                <code>{ENABLE_CMD}</code>
                <button
                  className="link"
                  onClick={() => void navigator.clipboard?.writeText(ENABLE_CMD)}
                >
                  Copy
                </button>
              </div>
            </div>
            <button className="link" onClick={() => void install()}>
              Reinstall extension
            </button>
          </>
        )}

        {error && <p className="error">{error}</p>}
        <p className="firstrun-foot">This screen closes itself once the extension is running.</p>
      </div>
    </div>
  );
}
