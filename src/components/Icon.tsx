const PATHS = {
  back: "M12 4.5 6.5 10l5.5 5.5",
  settings: "M3 6h8M15 6h2M3 14h2M9 14h8M13 4v4M7 12v4",
  copy: "M7 7h9v9H7zM13 7V4H4v9h3",
  check: "m4 10.5 4 4 8-9",
  close: "m5 5 10 10M15 5 5 15",
  warn: "M10 3 2.5 16.5h15zM10 8v4M10 14.2v.1",
  send: "M10 16V4.5M5 9l5-5 5 5",
  external: "M11 4h5v5M16 4l-7 7M14 12v4H4V6h4",
  attach: "m15.5 9.5-5.8 5.8a3.3 3.3 0 0 1-4.7-4.7l6.2-6.2a2.2 2.2 0 0 1 3.1 3.1l-6 6a1.1 1.1 0 0 1-1.6-1.6l5.3-5.2",
  file: "M5 3h6.5L15 6.5V17H5zM11 3v4h4",
  folder: "M2.5 5h5l2 2h8v9h-15zM10 9.5v4M8 11.7l2 2 2-2",
  chevron: "m6 8 4 4 4-4",
  import: "M10 3v9M6 8.5l4 4 4-4M3.5 13v3.5h13V13",
  down: "M10 4v11.5M5 11l5 5 5-5",
} as const;

export function Icon({ name, size = 18 }: { name: keyof typeof PATHS | "more" | "stop"; size?: number }) {
  if (name === "more" || name === "stop") {
    return (
      <svg width={size} height={size} viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
        {name === "stop" ? (
          <rect x="4.5" y="4.5" width="11" height="11" rx="1.5" />
        ) : (
          [4.5, 10, 15.5].map((x) => <circle key={x} cx={x} cy="10" r="1.5" />)
        )}
      </svg>
    );
  }
  return (
    <svg width={size} height={size} viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={PATHS[name]} />
    </svg>
  );
}

export function Bars() {
  return (
    <span className="bars" aria-hidden="true">
      <i /><i /><i /><i />
    </span>
  );
}
