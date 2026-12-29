const PATHS = {
  back: "M12 4.5 6.5 10l5.5 5.5",
  settings: "M3 6h8M15 6h2M3 14h2M9 14h8M13 4v4M7 12v4",
  copy: "M7 7h9v9H7zM13 7V4H4v9h3",
  check: "m4 10.5 4 4 8-9",
  close: "m5 5 10 10M15 5 5 15",
  warn: "M10 3 2.5 16.5h15zM10 8v4M10 14.2v.1",
  send: "M10 16V4.5M5 9l5-5 5 5",
  external: "M11 4h5v5M16 4l-7 7M14 12v4H4V6h4",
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
