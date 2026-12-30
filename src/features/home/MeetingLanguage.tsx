import type { LanguageCode, Settings } from "../../api";
import { Icon } from "../../components/Icon";
import { Button } from "../../components/ui";
import { useMenu } from "../../components/useMenu";
import { fixedLanguage } from "../../lib/settings";
import { htmlLang, nativeName, useLanguages } from "../../lib/languages";
import { LANGUAGES, t } from "../../strings";

/** The language the next recording uses, and the place to change it without recording. */
export function MeetingLanguage({ settings, disabled, onChange, onOther }: {
  settings: Pick<Settings, "askLanguage" | "meetingLanguage">;
  disabled: boolean;
  /** Null: ask every time. */
  onChange: (language: LanguageCode | null) => void;
  /** Opens the whole list. */
  onOther: () => void;
}) {
  const { open, setOpen, close, menuRef, root } = useMenu();
  const fixed = fixedLanguage(settings);
  const { meetingLanguage } = settings;
  const { languages } = useLanguages();
  const listed = meetingLanguage === null || LANGUAGES.some((l) => l.id === meetingLanguage);
  const options: { id?: LanguageCode | null; name: string }[] = [
    ...LANGUAGES,
    ...(listed ? [] : [{ id: meetingLanguage, name: nativeName(languages, meetingLanguage) }]),
    { name: t.meetingLanguage.other },
    { id: null, name: t.meetingLanguage.ask },
  ];
  return (
    <div className="flex flex-col items-center">
      <div {...root} className="relative">
        <Button look="bare" className="!h-9" disabled={disabled} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
          <span className="font-normal text-ink-2">{t.meetingLanguage.label}</span>
          <span dir="auto" lang={meetingLanguage ? htmlLang(meetingLanguage) : undefined} className="text-base font-semibold">{meetingLanguage ? nativeName(languages, meetingLanguage) : t.meetingLanguage.ask}</span>
          <span className="-ml-1 text-ink-2"><Icon name="chevron" size={16} /></span>
        </Button>
        {open && (
          <div ref={menuRef} role="menu" aria-label={t.meetingLanguage.label} className="absolute top-full right-0 z-20 mt-1 w-52 rounded-xl bg-raised p-1 shadow-float">
            {options.map(({ id, name }) => (
              <button
                key={name}
                type="button"
                role={id === undefined ? "menuitem" : "menuitemradio"}
                aria-checked={id === undefined ? undefined : id === fixed}
                lang={id ? htmlLang(id) : undefined}
                onClick={() => {
                  close();
                  if (id === undefined) onOther();
                  else onChange(id);
                }}
                className="flex h-9 w-full items-center rounded-lg px-3 text-left hover:bg-hover"
              >
                <span className="flex-1"><bdi>{name}</bdi></span>
                {id === fixed && <Icon name="check" size={16} />}
              </button>
            ))}
          </div>
        )}
      </div>
      {!fixed && meetingLanguage && <p className="text-center text-[13px] text-ink-2">{t.meetingLanguage.lastAsks}</p>}
    </div>
  );
}
