import { useId, type ReactNode } from "react";

/** A few choices side by side. `small`: part of a bigger group, with no space of its own above. */
export function Radios<T extends string | number | null>({ title, body, value, options, small = false, onChange, children }: {
  title: string; body?: string; value: T; options: { value: T; label: string; lang?: string }[]; small?: boolean; onChange: (value: T) => void; children?: ReactNode;
}) {
  const id = useId();
  return (
    <fieldset className={small ? "" : "mt-8 first:mt-4"} aria-describedby={body && id}>
      <legend className={small ? "font-medium" : "text-base font-semibold"}>{title}</legend>
      {body && <p id={id} className="text-pretty text-ink-2">{body}</p>}
      <div className={`flex flex-wrap gap-2 ${small ? "mt-2" : "mt-3"}`}>
        {options.map((option) => {
          const checked = option.value === value;
          return (
            <label key={String(option.value)} lang={option.lang} className={`rounded-lg px-4 py-2 font-medium has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-signal ${checked ? "bg-ink text-on-ink" : "bg-side hover:bg-hover in-[[role=alertdialog]]:bg-hover in-[[role=alertdialog]]:hover:bg-line"}`}>
              <input type="radio" name={id} className="sr-only" checked={checked} onChange={() => onChange(option.value)} />
              {option.label}
            </label>
          );
        })}
        {children}
      </div>
    </fieldset>
  );
}
