import { useEffect, useRef, type ComponentProps, type ReactNode } from "react";
import { t } from "../strings";
import { Icon } from "./Icon";

const BUTTON = {
  primary: "bg-signal text-white hover:bg-signal-hover h-9 px-4 font-semibold",
  strong: "bg-ink text-on-ink h-9 px-4 font-semibold",
  quiet: "bg-hover text-ink hover:bg-line h-9 px-4 font-medium",
  bare: "text-ink hover:bg-hover h-8 px-2 font-medium",
} as const;

export function Button({ look = "quiet", className = "", ...props }: ComponentProps<"button"> & { look?: keyof typeof BUTTON }) {
  return (
    <button
      type="button"
      {...props}
      className={`inline-flex shrink-0 items-center justify-center gap-2 rounded-lg whitespace-nowrap transition-colors active:translate-y-px disabled:opacity-50 aria-disabled:opacity-50 ${BUTTON[look]} ${className}`}
    />
  );
}

/** Something failed: says what, and offers the way out. */
export function ErrorNote({ title, message, onRetry, onClose, children }: {
  title?: string; message: string; onRetry?: () => void; onClose?: () => void; children?: ReactNode;
}) {
  return (
    <div role="alert" className="flex items-start gap-3 rounded-lg bg-signal-tint p-3">
      <span className="mt-0.5 text-signal-text"><Icon name="warn" /></span>
      <div className="selectable min-w-0 flex-1 break-words">
        {title && <p className="font-semibold">{title}</p>}
        <p>{message}</p>
        {children && <div className="mt-2">{children}</div>}
      </div>
      {onRetry && <Button look="strong" onClick={onRetry}>{t.common.retry}</Button>}
      {onClose && <Button look="bare" aria-label={t.common.close} onClick={onClose}><Icon name="close" size={16} /></Button>}
    </div>
  );
}

/** In-place confirmation. Focus starts on the safe choice; Esc takes it. */
export function Confirm({ title, body, confirm, cancel = t.common.cancel, busy, onConfirm, onCancel, children }: {
  title: string; body: string; confirm: string; cancel?: string; busy?: boolean; onConfirm: () => void; onCancel: () => void;
  /** Choices to make first. */
  children?: ReactNode;
}) {
  const safe = useRef<HTMLButtonElement>(null);
  useEffect(() => safe.current?.focus(), []);
  return (
    <div
      role="alertdialog"
      aria-label={title}
      onKeyDown={(e) => e.key === "Escape" && onCancel()}
      className="flex flex-wrap items-center gap-x-4 gap-y-3 rounded-lg bg-side p-3 text-ink"
    >
      <div className="min-w-48 flex-1">
        <p className="font-semibold">{title}</p>
        <p className="text-ink-2">{body}</p>
      </div>
      {children && <div className="w-full">{children}</div>}
      <div className={`flex gap-2 ${children ? "w-full justify-end" : ""}`}>
        <Button ref={safe} onClick={onCancel} disabled={busy}>{cancel}</Button>
        <Button look="strong" onClick={onConfirm} disabled={busy}>{confirm}</Button>
      </div>
    </div>
  );
}

export function Message({ title, body, children }: { title: string; body?: ReactNode; children?: ReactNode }) {
  return (
    <div className="max-w-md py-4">
      <h2 className="text-lg font-semibold">{title}</h2>
      {body && <p className="mt-1 text-ink-2">{body}</p>}
      {children && <div className="mt-4 flex flex-wrap gap-2">{children}</div>}
    </div>
  );
}

/** `total` null: nobody knows how much there is, so only the text tells. */
export function Progress({ label, received, total, text }: { label: string; received: number; total: number | null; text: string }) {
  return (
    <>
      {total !== null && (
        <div role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={total} aria-valuenow={received} aria-valuetext={text} className="h-2 overflow-hidden rounded bg-line">
          <div className="h-full origin-left bg-signal transition-transform duration-200 ease-out" style={{ transform: `scaleX(${total ? Math.min(1, received / total) : 0})` }} />
        </div>
      )}
      <p className="mt-2 text-ink-2 tabular-nums">{text}</p>
    </>
  );
}

export function Skeleton({ label, rows = 5 }: { label: string; rows?: number }) {
  return (
    <div role="status" aria-label={label} className="space-y-3 py-2">
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="skeleton h-4" style={{ width: `${88 - ((i * 23) % 45)}%` }} />
      ))}
    </div>
  );
}
