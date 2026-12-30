import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { ChatAnswer, ChatQuestion, ChatRequest } from "../../api";
import { Button, ErrorNote } from "../../components/ui";
import { isSendKey, showHidden } from "../../lib/chat";
import { errorText } from "../../lib/errors";
import { t } from "../../strings";

type Answer = (requestId: string, answer: ChatAnswer) => Promise<void>;

/** Render with the request id as key: a new request must never inherit focus or choices from the last one. */
export function RequestCard({ request, onAnswer }: { request: ChatRequest; onAnswer: Answer }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // The card slides in under the pointer: a click already on its way must not approve it.
  const armed = useRef(false);
  useEffect(() => {
    const timer = window.setTimeout(() => (armed.current = true), 500);
    return () => window.clearTimeout(timer);
  }, []);

  /** Allowing is possible once the end of what is asked has been on screen. */
  const [seen, setSeen] = useState(request.kind !== "permission" || !request.detail);
  const box = useRef<HTMLPreElement>(null);
  const look = useCallback(() => {
    const el = box.current;
    if (el && el.clientHeight > 0 && el.scrollTop + el.clientHeight >= el.scrollHeight - 2) setSeen(true);
  }, []);
  useLayoutEffect(() => {
    if (!box.current) return;
    look();
    // Fonts and the width of the panel change how much fits.
    const observer = new ResizeObserver(look);
    observer.observe(box.current);
    return () => observer.disconnect();
  }, [look]);

  const answer = async (value: ChatAnswer) => {
    if (busy || !armed.current) return;
    setBusy(true);
    setError(null);
    try {
      await onAnswer(request.id, value);
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };

  return request.kind === "permission" ? (
    <Card title={t.chat.permissionTitle(request.title)} error={error}>
      {request.detail && (
        <pre ref={box} onScroll={look} tabIndex={0} aria-label={request.title} className="scroll selectable mt-2 max-h-56 rounded-md bg-side p-2.5 font-mono text-xs leading-5 break-words whitespace-pre-wrap">{showHidden(request.detail)}</pre>
      )}
      {!seen && <p className="mt-1 text-xs text-ink-2">{t.chat.permissionLong}</p>}
      <div className="mt-3 flex flex-wrap gap-2">
        <Button look="strong" disabled={busy || !seen} onClick={() => void answer({ kind: "permission", decision: "allow" })}>{t.chat.allow}</Button>
        <Button disabled={busy} onClick={() => void answer({ kind: "permission", decision: "deny" })}>{t.chat.deny}</Button>
        {request.canAlways && <Button disabled={busy || !seen} onClick={() => void answer({ kind: "permission", decision: "always" })}>{t.chat.allowAlways}</Button>}
      </div>
    </Card>
  ) : (
    <Questions questions={request.questions} busy={busy} error={error} onAnswer={(answers) => void answer({ kind: "question", answers })} />
  );
}

function Card({ title, error, children }: { title: string; error: string | null; children: ReactNode }) {
  return (
    <section role="group" aria-label={title} className="rounded-xl border-[1.5px] border-signal bg-page p-3">
      <h3 role="status" className="font-semibold">{title}</h3>
      {children}
      {error && <div className="mt-3"><ErrorNote message={error} /></div>}
    </section>
  );
}

function Questions({ questions, busy, error, onAnswer }: {
  questions: ChatQuestion[]; busy: boolean; error: string | null; onAnswer: (answers: Record<string, string>) => void;
}) {
  const [picked, setPicked] = useState<Record<string, string[]>>({});
  const [typed, setTyped] = useState<Record<string, string>>({});

  // Labels go out in the order they were offered. Typed text is added to several choices, or replaces a single one.
  const answers = Object.fromEntries(
    questions.map((q) => {
      const own = (typed[q.question] ?? "").trim();
      const labels = q.options.map((o) => o.label).filter((label) => picked[q.question]?.includes(label));
      return [q.question, (own ? [...(q.multiSelect ? labels : []), own] : labels).join(", ")];
    }),
  );
  const complete = questions.every((q) => answers[q.question]);

  const pick = (q: ChatQuestion, label: string) => {
    const now = picked[q.question] ?? [];
    setPicked({ ...picked, [q.question]: !q.multiSelect ? [label] : now.includes(label) ? now.filter((l) => l !== label) : [...now, label] });
    if (!q.multiSelect) setTyped({ ...typed, [q.question]: "" });
  };

  return (
    <Card title={t.chat.questionTitle} error={error}>
      {questions.map((q, i) => (
        <fieldset key={q.question} disabled={busy} className="mt-3">
          <legend dir="auto" className="mb-1.5">{q.question}</legend>
          <div className="space-y-1">
            {q.options.map((option) => {
              const checked = picked[q.question]?.includes(option.label) ?? false;
              return (
                <label key={option.label} className={`flex gap-2.5 rounded-lg px-2.5 py-2 has-focus-visible:outline-2 has-focus-visible:outline-signal ${checked ? "bg-hover" : "bg-side hover:bg-hover"}`}>
                  <input type={q.multiSelect ? "checkbox" : "radio"} name={`question-${i}`} checked={checked} onChange={() => pick(q, option.label)} className="mt-0.5 size-4 shrink-0 accent-(--c-signal) outline-none" />
                  <span className="min-w-0">
                    <span dir="auto" className="block leading-5 font-medium">{option.label}</span>
                    {option.description && <span dir="auto" className="block text-[13px] leading-5 text-ink-2">{option.description}</span>}
                  </span>
                </label>
              );
            })}
          </div>
          <input
            type="text"
            aria-label={`${q.question} ${t.chat.otherAnswer}`}
            placeholder={t.chat.otherAnswer}
            value={typed[q.question] ?? ""}
            onChange={(e) => {
              setTyped({ ...typed, [q.question]: e.target.value });
              if (!q.multiSelect && e.target.value) setPicked({ ...picked, [q.question]: [] });
            }}
            onKeyDown={(e) => {
              if (isSendKey(e) && complete) onAnswer(answers);
            }}
            className="mt-1.5 h-9 w-full rounded-lg border border-control bg-transparent px-2.5 focus-visible:outline-offset-0"
          />
        </fieldset>
      ))}
      <Button look="strong" className="mt-3" disabled={busy || !complete} onClick={() => onAnswer(answers)}>{t.chat.answer}</Button>
    </Card>
  );
}
