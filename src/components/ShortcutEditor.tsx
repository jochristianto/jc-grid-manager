// The Shortcuts editor (idea.md §4 "every shortcut is rebindable" / §5.4). Lists every action
// grouped like §4, records a new combo per row, and surfaces the backend's validation verbatim
// (duplicate / OS-refused) — the UI never decides validity itself. All backend access is via
// ../lib/tauriBridge (issue 020's rebinding contract).

import { useCallback, useEffect, useState } from "react";
import {
  errorMessage,
  getBindings,
  getConfig,
  getPlatformNotices,
  onBindingsChanged,
  resetAllBindings,
  resetBinding,
  setBinding,
  setShortcutsEnabled,
  type Bind,
  type BindingInfo,
  type PlatformNotice,
} from "../lib/tauriBridge";
import { BASE_MODIFIER_LABEL, formatBind } from "../lib/format";

// Grouping mirrors §4 (and the tray menu). Action ids are the stable Rust `Action::id` values.
const GROUPS: { title: string; actions: string[] }[] = [
  { title: "Halves", actions: ["left-half", "right-half", "top-half", "bottom-half", "center-half"] },
  { title: "Corners", actions: ["top-left", "top-right", "bottom-left", "bottom-right"] },
  {
    title: "Thirds",
    actions: ["first-third", "center-third", "last-third", "first-two-thirds", "center-two-thirds", "last-two-thirds"],
  },
  {
    title: "Sizing",
    actions: ["maximize", "almost-maximize", "maximize-height", "smaller", "larger", "center", "restore"],
  },
  { title: "Displays", actions: ["next-display", "previous-display"] },
  { title: "Move to Edge", actions: ["move-left", "move-right", "move-up", "move-down"] },
  { title: "Fourths", actions: ["first-fourth", "second-fourth", "third-fourth", "last-fourth"] },
  {
    title: "Sixths",
    actions: [
      "sixth-top-left",
      "sixth-top-center",
      "sixth-top-right",
      "sixth-bottom-left",
      "sixth-bottom-center",
      "sixth-bottom-right",
    ],
  },
];

// WebKitGTK reports the Super key as "Super" (or "OS") rather than "Meta".
const SUPER_KEYS = new Set(["Meta", "Super", "OS"]);
const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", ...SUPER_KEYS]);

/** A tiny screen showing where the action puts the window — same artwork as the tray menu. */
function ActionIcon({ shapes }: { shapes: BindingInfo["preview"] }) {
  return (
    <svg className="s-icon" viewBox="0 0 32 24" aria-hidden="true">
      <rect className="s-icon-screen" x="1" y="1" width="30" height="22" />
      {shapes.map(([x, y, width, height], i) => (
        <rect className="s-icon-block" key={i} x={x + 2} y={y + 2} width={width} height={height} />
      ))}
    </svg>
  );
}

export function ShortcutEditor() {
  const [byId, setById] = useState<Map<string, BindingInfo> | null>(null);
  const [enabled, setEnabled] = useState(true);
  const [recording, setRecording] = useState<string | null>(null);
  const [rowErrors, setRowErrors] = useState<Record<string, string>>({});
  const [globalError, setGlobalError] = useState<string | null>(null);
  const [notices, setNotices] = useState<PlatformNotice[]>([]);

  const refresh = useCallback(async () => {
    try {
      const [list, config] = await Promise.all([getBindings(), getConfig()]);
      setEnabled(config.shortcuts_enabled);
      setById(new Map(list.map((b) => [b.action, b])));
    } catch (err) {
      setGlobalError(errorMessage(err));
    }
  }, []);

  // Initial load + stay in sync when the backend re-registers anything (issue 020).
  useEffect(() => {
    void refresh();
    const unlisten = onBindingsChanged(() => void refresh());
    return () => {
      void unlisten.then((un) => un());
    };
  }, [refresh]);

  // Platform-specific conflict warnings (issue 027) — Windows / Linux; empty on macOS.
  useEffect(() => {
    let active = true;
    getPlatformNotices()
      .then((n) => active && setNotices(n))
      .catch(() => {
        /* notices are advisory; ignore fetch errors */
      });
    return () => {
      active = false;
    };
  }, []);

  const clearRowError = useCallback((action: string) => {
    setRowErrors((m) => {
      if (!(action in m)) return m;
      const next = { ...m };
      delete next[action];
      return next;
    });
  }, []);

  // While recording a row, capture the next non-modifier keydown as the new combo.
  useEffect(() => {
    if (!recording) return;
    const action = recording;
    // WebKitGTK doesn't reliably set `metaKey` for Super, so track the key ourselves.
    let superHeld = false;
    const onKeyUp = (e: KeyboardEvent) => {
      if (SUPER_KEYS.has(e.key)) superHeld = false;
    };
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;
      if (e.key === "Escape") {
        setRecording(null);
        return;
      }
      if (SUPER_KEYS.has(e.key)) superHeld = true;
      if (MODIFIER_KEYS.has(e.key)) return; // wait for the actual key
      const base = e.ctrlKey && e.altKey;
      const bind: Bind = {
        base_modifier: base,
        ctrl: e.ctrlKey && !base,
        alt: e.altKey && !base,
        shift: e.shiftKey,
        super: e.metaKey || superHeld,
        code: e.code,
      };
      setRecording(null);
      clearRowError(action);
      // Trust the backend's verdict: it validates duplicates + OS-refusal and re-registers live.
      setBinding(action, bind)
        .then(() => refresh())
        .catch((err) => setRowErrors((m) => ({ ...m, [action]: errorMessage(err) })));
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", onKeyUp, true);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("keyup", onKeyUp, true);
    };
  }, [recording, refresh, clearRowError]);

  async function resetOne(action: string) {
    clearRowError(action);
    try {
      await resetBinding(action);
      await refresh();
    } catch (err) {
      setRowErrors((m) => ({ ...m, [action]: errorMessage(err) }));
    }
  }

  async function toggleEnabled(next: boolean) {
    setGlobalError(null);
    setEnabled(next); // optimistic
    try {
      await setShortcutsEnabled(next);
    } catch (err) {
      setGlobalError(errorMessage(err));
    }
    await refresh();
  }

  async function resetAll() {
    setGlobalError(null);
    try {
      await resetAllBindings();
      await refresh();
    } catch (err) {
      setGlobalError(errorMessage(err));
    }
  }

  if (!byId) {
    return <p className="muted">Loading…</p>;
  }

  return (
    <section className="section shortcuts">
      <div className="shortcuts-head">
        <h2>Shortcuts</h2>
        <button className="link" onClick={() => void resetAll()}>
          Reset all
        </button>
      </div>
      <label className="toggle">
        <input
          type="checkbox"
          checked={enabled}
          onChange={(e) => void toggleEnabled(e.currentTarget.checked)}
        />
        <span>Enable keyboard shortcuts</span>
      </label>
      {!enabled && (
        <p className="hint">
          All shortcuts are off and their keys are free for other apps. Your combos are kept, and
          the menu still works.
        </p>
      )}
      <p className="hint">
        Click <b>Record</b>, then press a combo. The defaults start with {BASE_MODIFIER_LABEL}.
        Press Esc to cancel.
      </p>
      {globalError && <p className="error">{globalError}</p>}

      {notices.map((notice) => (
        <div className="notice" key={notice.title}>
          <strong>{notice.title}</strong>
          <p>{notice.body}</p>
        </div>
      ))}

      {GROUPS.map((group) => (
        <div className={enabled ? "shortcut-group" : "shortcut-group off"} key={group.title}>
          <h3>{group.title}</h3>
          {group.actions.map((action) => {
            const info = byId.get(action);
            if (!info) return null;
            const isRecording = recording === action;
            return (
              <div className="shortcut-row" key={action}>
                <ActionIcon shapes={info.preview} />
                <span className="s-label">{info.label}</span>
                <span className={info.bind ? "s-combo" : "s-combo none"}>
                  {isRecording ? "Press keys…" : info.bind ? formatBind(info.bind) : "None"}
                </span>
                <button
                  className={isRecording ? "s-record recording" : "s-record"}
                  onClick={() => setRecording(isRecording ? null : action)}
                >
                  {isRecording ? "Cancel" : "Record"}
                </button>
                <button className="s-reset" disabled={info.is_default} onClick={() => void resetOne(action)}>
                  Reset
                </button>
                {rowErrors[action] && <p className="s-error error">{rowErrors[action]}</p>}
              </div>
            );
          })}
        </div>
      ))}
    </section>
  );
}
