import { useEffect, useRef, useState, type KeyboardEvent } from "react";

/** Open state, focus and keys shared by the popup menus. Spread `root` on the wrapper of the trigger and the menu. */
export function useMenu() {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const options = () => [...(menuRef.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
  const close = () => {
    setOpen(false);
    rootRef.current?.querySelector("button")?.focus();
  };

  useEffect(() => {
    if (!open) return;
    const all = options();
    (all.find((o) => o.ariaChecked === "true") ?? all[0])?.focus();
    const away = (e: PointerEvent) => !rootRef.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("pointerdown", away);
    return () => window.removeEventListener("pointerdown", away);
  }, [open]);

  const onKeyDown = (e: KeyboardEvent) => {
    if (!open) return;
    if (e.key === "Escape") close();
    if (e.key === "Tab") setOpen(false);
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const all = options();
    all[(all.indexOf(document.activeElement as HTMLButtonElement) + step + all.length) % all.length]?.focus();
  };

  return { open, setOpen, close, menuRef, root: { ref: rootRef, onKeyDown } };
}
