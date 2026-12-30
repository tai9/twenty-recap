import { useEffect, useRef, useState } from "react";
import type { Settings } from "../../api";
import { errorText } from "../../lib/errors";
import { readSettings, updateSettings } from "../../lib/settings";

type Choice = Pick<Settings, "chatModel" | "chatMode">;

/** Model and permission mode, remembered between meetings. */
export function useChatOptions(onError: (message: string) => void) {
  const [choice, setChoice] = useState<Choice>({ chatModel: "default", chatMode: "edits" });
  const report = useRef(onError);
  const touched = useRef(false);

  useEffect(() => {
    readSettings().then(
      ({ chatModel, chatMode }) => {
        if (!touched.current) setChoice({ chatModel, chatMode });
      },
      (e) => report.current(errorText(e)),
    );
  }, []);

  const change = async (patch: Partial<Choice>) => {
    touched.current = true;
    setChoice({ ...choice, ...patch });
    try {
      await updateSettings(patch);
    } catch (e) {
      onError(errorText(e));
    }
  };
  return { ...choice, change };
}
