import { useEffect, useRef, useState } from "react";
import { Icon } from "../../components/Icon";
import { Button } from "../../components/ui";
import { t } from "../../strings";

export interface MenuItem {
  label: string;
  disabled?: boolean;
  run: () => void;
}

export function MoreMenu({ items }: { items: MenuItem[] }) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const options = () => [...(menu.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];

  useEffect(() => {
    if (!open) return;
    options()[0]?.focus();
    const away = (e: PointerEvent) => !root.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("pointerdown", away);
    return () => window.removeEventListener("pointerdown", away);
  }, [open]);

  return (
    <div
      ref={root}
      className="relative"
      onKeyDown={(e) => {
        if (!open) return;
        if (e.key === "Escape") {
          setOpen(false);
          root.current?.querySelector("button")?.focus();
        }
        if (e.key === "Tab") setOpen(false);
        const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
        if (step) {
          e.preventDefault();
          const all = options();
          all[(all.indexOf(document.activeElement as HTMLButtonElement) + step + all.length) % all.length]?.focus();
        }
      }}
    >
      <Button look="bare" aria-label={t.meeting.more} title={t.meeting.more} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}><Icon name="more" /></Button>
      {open && (
        <div ref={menu} role="menu" className="absolute top-full right-0 z-20 mt-1 w-52 rounded-xl bg-raised p-1 shadow-float">
          {items.map((item) => (
            <button
              key={item.label}
              type="button"
              role="menuitem"
              disabled={item.disabled}
              onClick={() => {
                setOpen(false);
                item.run();
              }}
              className="block h-9 w-full rounded-lg px-3 text-left hover:bg-hover disabled:opacity-45"
            >
              {item.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
