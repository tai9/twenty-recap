import { Icon } from "../../components/Icon";
import { Button } from "../../components/ui";
import { useMenu } from "../../components/useMenu";
import { t } from "../../strings";

export interface MenuItem {
  label: string;
  disabled?: boolean;
  run: () => void;
}

export function MoreMenu({ items }: { items: MenuItem[] }) {
  const { open, setOpen, menuRef, root } = useMenu();
  return (
    <div {...root} className="relative">
      <Button look="bare" aria-label={t.meeting.more} title={t.meeting.more} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}><Icon name="more" /></Button>
      {open && (
        <div ref={menuRef} role="menu" className="absolute top-full right-0 z-20 mt-1 w-52 rounded-xl bg-raised p-1 shadow-float">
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
