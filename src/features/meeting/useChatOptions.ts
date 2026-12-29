import { useEffect, useRef, useState } from "react";
import { api, type Settings } from "../../api";
import { errorText } from "../../lib/errors";

type Choice = Pick<Settings, "chatModel" | "chatMode">;

/** Model and permission mode, remembered between meetings. */
export function useChatOptions(onError: (message: string) => void) {
  const [choice, setChoice] = useState<Choice>({ chatModel: "default", chatMode: "edits" });
  const report = useRef(onError);
  const touched = useRef(false);

  useEffect(() => {
    api.getSettings().then(
      ({ chatModel, chatMode }) => {
        if (!touched.current) setChoice({ chatModel, chatMode });
      },
      (e) => report.current(errorText(e)),
    );
  }, []);

  const change = async (patch: Partial<Choice>) => {
    touched.current = true;
    const next = { ...choice, ...patch };
    setChoice(next);
    try {
      await api.saveSettings({ ...(await api.getSettings()), ...next });
    } catch (e) {
      onError(errorText(e));
    }
  };
  return { ...choice, change };
}
