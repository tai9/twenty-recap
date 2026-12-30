import { memo, useState } from "react";
import { api, type ChatFile, type ChatMessage, type ChatStep, type ClaudeRun, type Shot } from "../../api";
import { Bars, Icon } from "../../components/Icon";
import { Markdown } from "../../components/Markdown";
import { Button } from "../../components/ui";
import { formatBytes } from "../../lib/chat";
import { errorText } from "../../lib/errors";
import { useCopy } from "../../lib/hooks";
import { formatSeconds, modelName } from "../../lib/measure";
import { t } from "../../strings";

export const UserTurn = memo(function UserTurn({ text, attachments }: Pick<ChatMessage, "text" | "attachments">) {
  return (
    <div className="flex flex-col items-end gap-1.5">
      {attachments.length > 0 && (
        <ul className="flex max-w-[88%] flex-wrap justify-end gap-1.5">
          {attachments.map((name, i) => (
            <li key={i} className="flex max-w-full items-center gap-1.5 rounded-lg bg-hover px-2 py-1 text-[13px]"><Icon name="file" size={15} /><span className="truncate">{name}</span></li>
          ))}
        </ul>
      )}
      <p dir="auto" className="selectable max-w-[88%] rounded-xl bg-ink px-3 py-2 break-words whitespace-pre-wrap text-on-ink"><bdi className="sr-only">{t.chat.you}: </bdi>{text}</p>
    </div>
  );
});

interface AssistantProps {
  meetingId: string;
  text: string;
  steps: ChatStep[];
  files?: ChatFile[];
  run?: ClaudeRun | null;
  shots: Shot[];
  running?: boolean;
  onJump: (seconds: number) => void;
  onError: (message: string) => void;
}

const NO_FILES: ChatFile[] = [];

export const AssistantTurn = memo(function AssistantTurn({ meetingId, text, steps, files = NO_FILES, run = null, shots, running = false, onJump, onError }: AssistantProps) {
  const { copied, copy } = useCopy(onError);
  return (
    <div className="space-y-2.5">
      <span className="sr-only">{t.chat.claude}: </span>
      {steps.length > 0 && <Steps steps={steps} running={running} />}
      {text && <Markdown text={text} shots={shots} onJump={onJump} />}
      {files.map((file) => (
        <button
          key={file.path}
          type="button"
          aria-label={t.chat.openFile(file.name)}
          onClick={() => void api.openFile(meetingId, file.path).catch((e) => onError(errorText(e)))}
          className="flex w-full items-center gap-3 rounded-lg border border-line bg-page p-2.5 text-left transition-colors hover:border-control"
        >
          <span className="text-ink-2"><Icon name="file" size={26} /></span>
          <span className="min-w-0 flex-1">
            <span className="block truncate font-semibold">{file.name}</span>
            <span className="text-[13px] text-ink-2">{formatBytes(file.bytes)}</span>
          </span>
          <span className="text-ink-2"><Icon name="external" size={16} /></span>
        </button>
      ))}
      {(text || run) && !running && (
        <div className="flex items-center gap-1 text-[13px] text-ink-2">
          {text && (
            <Button look="bare" className="-ml-2 !h-7 text-ink-2" aria-label={copied ? t.common.copied : t.chat.copyAnswer} title={t.chat.copyAnswer} onClick={() => void copy(text)}>
              <Icon name={copied ? "check" : "copy"} size={15} />
            </Button>
          )}
          {run && <p className="min-w-0 break-words tabular-nums"><span className="sr-only">{t.measure.answeredIn} </span>{[formatSeconds(run.seconds), run.model && modelName(run.model)].filter(Boolean).join(", ")}</p>}
        </div>
      )}
    </div>
  );
});

/** While Claude works only the newest lines show; afterwards they fold into one. */
const RECENT = 4;

function Steps({ steps, running }: { steps: ChatStep[]; running: boolean }) {
  const [open, setOpen] = useState(false);
  const failed = steps.filter((s) => s.status === "error").length;
  const hidden = running ? Math.max(0, steps.length - RECENT) : steps.length;
  const shown = open ? steps : steps.slice(hidden);
  return (
    <div className="text-[13px] text-ink-2">
      {hidden > 0 && (
        <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="-ml-1.5 flex items-center gap-1 rounded-md px-1.5 py-1 font-medium hover:bg-hover hover:text-ink">
          <span className={open ? "" : "-rotate-90"}><Icon name="chevron" size={15} /></span>
          <span>
            {running ? t.chat.stepsHidden(hidden) : t.chat.stepsDone(steps.length)}
            {!running && failed > 0 && <span className="text-signal-text">, {t.chat.stepsFailed(failed)}</span>}
          </span>
        </button>
      )}
      {shown.length > 0 && (
        <ul className="space-y-1 pt-0.5">
          {shown.map((step) => (
            <li key={step.id} className="flex items-center gap-2" title={step.detail}>
              <span className={`grid w-4 shrink-0 place-items-center ${step.status === "ok" ? "" : "text-signal-text"}`}>
                {step.status === "running" ? <Bars /> : <Icon name={step.status === "ok" ? "check" : "close"} size={14} />}
              </span>
              <span className="shrink-0 text-ink">{step.label}</span>
              {step.status === "error" && <span className="sr-only">{t.chat.stepFailed}</span>}
              <code className="min-w-0 truncate text-xs">{step.detail.split("\n", 1)[0]}</code>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
