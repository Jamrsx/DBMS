import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Power } from "lucide-react";
import { isLinux } from "../lib/os";

/**
 * Quit, for Linux desktops with no tray area (plain GNOME). There, closing the window only
 * minimises it, and the tray menu's Quit can't be reached.
 */
export function QuitButton() {
  const [show, setShow] = useState(false);

  useEffect(() => {
    if (!isLinux) return;
    invoke<boolean>("tray_shown")
      .then((shown) => setShow(!shown))
      .catch(() => setShow(false));
  }, []);

  if (!show) return null;
  return (
    <button
      type="button"
      className="nav-item"
      title="Quit NexDB. Running services keep running."
      onClick={() => {
        if (window.confirm("Quit NexDB? Running services keep running.")) void invoke("quit_nexdb");
      }}
    >
      <Power size={16} strokeWidth={2} aria-hidden="true" />
      <span className="nav-label">Quit NexDB</span>
    </button>
  );
}
