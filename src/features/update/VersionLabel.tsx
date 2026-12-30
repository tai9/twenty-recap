import { Button } from "../../components/ui";
import { useUpdate } from "../../lib/update";
import { t } from "../../strings";

/** The running version, in the bottom left corner of the home screen. The row keeps its height until the version is known. */
export function VersionLabel({ disabled, onOpen }: { disabled: boolean; onOpen: () => void }) {
  const { info } = useUpdate();
  return (
    <div className="relative flex h-8 shrink-0 items-center px-4 pb-2">
      {info && (
        <Button look="bare" disabled={disabled} title={t.settings.openUpdates} className="h-6! text-[13px] font-normal! text-ink-2!" onClick={onOpen}>
          {t.settings.version(info.currentVersion)}
        </Button>
      )}
    </div>
  );
}
