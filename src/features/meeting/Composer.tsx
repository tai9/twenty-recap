import { useLayoutEffect, useRef, useState, type ClipboardEvent } from "react";
import { api, type ChatMode, type ChatModel, type ChatOptions } from "../../api";
import { Icon } from "../../components/Icon";
import { Button } from "../../components/ui";
import { useMenu } from "../../components/useMenu";
import { baseName, isSendKey, readBase64 } from "../../lib/chat";
import { errorText } from "../../lib/errors";
import { t } from "../../strings";
import { useChatOptions } from "./useChatOptions";

const MODELS: ChatModel[] = ["default", "opus", "sonnet", "haiku"];
const MODES: ChatMode[] = ["ask", "edits", "auto"];

export function Composer({ meetingId, options, answering, canSend, onSend, onStop, onError }: {
  meetingId: string;
  options: ReturnType<typeof useChatOptions>;
  answering: boolean;
  canSend: boolean;
  /** False gives the message back. */
  onSend: (text: string, options: ChatOptions) => Promise<boolean>;
  onStop: () => void;
  onError: (message: string) => void;
}) {
  const [draft, setDraft] = useState("");
  const [files, setFiles] = useState<string[]>([]);
  const [saving, setSaving] = useState(0);
  const input = useRef<HTMLTextAreaElement>(null);
  const ready = canSend && draft.trim() !== "" && saving === 0;

  useLayoutEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 168)}px`;
  }, [draft]);

  const add = (paths: string[]) => setFiles((now) => [...new Set([...now, ...paths])]);

  const pick = async () => {
    try {
      add(await api.pickFiles());
      input.current?.focus();
    } catch (e) {
      onError(errorText(e));
    }
  };

  const paste = async (e: ClipboardEvent) => {
    const images = [...e.clipboardData.files].filter((f) => f.type.startsWith("image/"));
    // Office apps put a picture of the text next to the text; the text is what was meant.
    if (images.length === 0 || e.clipboardData.getData("text/plain")) return;
    e.preventDefault();
    setSaving((n) => n + images.length);
    const stamp = new Date().toTimeString().slice(0, 8).replaceAll(":", "");
    await Promise.all(
      images.map(async (image, i) => {
        try {
          const kind = image.type.slice("image/".length).replace("jpeg", "jpg").replace("svg+xml", "svg");
          add([await api.saveAttachment(meetingId, `${t.chat.pastedImage}-${stamp}${i ? `-${i + 1}` : ""}.${kind}`, await readBase64(image))]);
        } catch (error) {
          onError(errorText(error));
        } finally {
          setSaving((n) => n - 1);
        }
      }),
    );
  };

  const send = async () => {
    if (!ready) return;
    const sent = { draft, files };
    setDraft("");
    setFiles([]);
    const ok = await onSend(draft.trim(), { model: options.chatModel, mode: options.chatMode, attachments: files });
    if (ok) return;
    setDraft((now) => now || sent.draft);
    setFiles((now) => [...new Set([...sent.files, ...now])]);
  };

  return (
    <form
      className="m-3 mt-0 rounded-xl border border-control bg-page p-1.5 focus-within:border-ink"
      onSubmit={(e) => {
        e.preventDefault();
        void send();
      }}
    >
      {(files.length > 0 || saving > 0) && (
        <ul className="scroll flex max-h-24 flex-wrap gap-1.5 p-1">
          {files.map((path) => (
            <li key={path} title={path} className="flex max-w-full items-center gap-1.5 rounded-lg bg-hover pl-2 text-[13px]">
              <Icon name="file" size={15} />
              <span className="min-w-0 truncate">{baseName(path)}</span>
              <button type="button" aria-label={t.chat.removeAttachment(baseName(path))} onClick={() => setFiles((now) => now.filter((f) => f !== path))} className="grid size-7 shrink-0 place-items-center rounded-lg text-ink-2 hover:text-ink"><Icon name="close" size={13} /></button>
            </li>
          ))}
          {saving > 0 && <li role="status" className="skeleton rounded-lg px-2 py-1 text-[13px]">{t.chat.savingImage}</li>}
        </ul>
      )}
      <textarea
        ref={input}
        rows={1}
        dir="auto"
        aria-label={t.chat.label}
        placeholder={t.chat.placeholder}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onPaste={(e) => void paste(e)}
        onKeyDown={(e) => {
          if (!isSendKey(e)) return;
          e.preventDefault();
          void send();
        }}
        className="scroll block w-full resize-none bg-transparent px-2 py-1.5 leading-5 outline-none"
      />
      <div className="relative mt-1 flex items-center gap-0.5">
        <Button look="bare" className="!px-1.5 text-ink-2" aria-label={t.chat.attach} title={t.chat.attach} onClick={() => void pick()}><Icon name="attach" /></Button>
        <Choice label={t.chat.model} value={options.chatModel} values={MODELS} text={t.chat.models} onChange={(chatModel) => void options.change({ chatModel })} />
        <Choice label={t.chat.mode} value={options.chatMode} values={MODES} text={t.chat.modes} onChange={(chatMode) => void options.change({ chatMode })} />
        <span className="flex-1" />
        {answering ? (
          <Button look="strong" className="w-9 !px-0" aria-label={t.chat.stop} title={t.chat.stop} onClick={onStop}><Icon name="stop" size={16} /></Button>
        ) : (
          <Button type="submit" look="primary" className="w-9 !px-0" aria-label={t.chat.send} title={t.chat.send} disabled={!ready}><Icon name="send" /></Button>
        )}
      </div>
    </form>
  );
}

/** Opens upwards from the toolbar's left edge, so it fits the narrowest panel. */
function Choice<T extends string>({ label, value, values, text, onChange }: {
  label: string; value: T; values: readonly T[]; text: Record<T, { label: string; hint: string }>; onChange: (value: T) => void;
}) {
  const { open, setOpen, close, menuRef, root } = useMenu();
  return (
    <div {...root}>
      <Button look="bare" className="!gap-1 !px-1.5 text-[13px] text-ink-2" title={label} aria-label={`${label}: ${text[value].label}`} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
        {text[value].label}<Icon name="chevron" size={14} />
      </Button>
      {open && (
        <div ref={menuRef} role="menu" aria-label={label} className="absolute bottom-full left-0 z-20 mb-1 w-72 rounded-xl bg-raised p-1 shadow-float">
          {values.map((v) => (
            <button
              key={v}
              type="button"
              role="menuitemradio"
              aria-checked={v === value}
              onClick={() => {
                close();
                onChange(v);
              }}
              className="flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left hover:bg-hover"
            >
              <span className="flex-1">
                <span className="block leading-5 font-medium">{text[v].label}</span>
                <span className="block text-[13px] leading-5 text-ink-2">{text[v].hint}</span>
              </span>
              {v === value && <Icon name="check" size={16} />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
