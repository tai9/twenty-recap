import { useState, type ReactNode } from "react";
import type { AppStatus } from "../api";
import { useCopy } from "../lib/hooks";
import { isMac } from "../lib/platform";
import { t } from "../strings";
import { Icon } from "./Icon";
import { Button } from "./ui";

export function Steps({ children }: { children: ReactNode }) {
  return <ol className="list-decimal space-y-2 pl-5 marker:text-ink-2">{children}</ol>;
}

function Command({ text }: { text: string }) {
  const [error, setError] = useState("");
  const { copied, copy } = useCopy(setError);
  return (
    <span className="mt-1 flex items-center gap-1 rounded-md bg-hover py-1 pr-1 pl-2.5">
      <code className="selectable min-w-0 flex-1 text-xs break-all">{text}</code>
      <Button look="bare" aria-label={t.claude.copyCommand} title={error || t.claude.copyCommand} onClick={() => void copy(text)}>
        <Icon name={copied ? "check" : "copy"} size={16} />
      </Button>
    </span>
  );
}

export function ClaudeSteps({ state }: { state: AppStatus["claude"] }) {
  const terminal = isMac ? "Terminal" : "PowerShell";
  if (state === "logged_out") {
    return (
      <Steps>
        <li>{t.claude.openStep(terminal)}<Command text="claude" /></li>
        <li>{t.claude.loginStep}</li>
        <li>{t.claude.backStep}</li>
      </Steps>
    );
  }
  return (
    <Steps>
      <li>
        {t.claude.installStep(terminal)}
        <Command text={isMac ? "curl -fsSL https://claude.ai/install.sh | bash" : "irm https://claude.ai/install.ps1 | iex"} />
      </li>
      <li>{t.claude.loginAfterInstall}<Command text="claude" /></li>
      <li>{t.claude.backStep}</li>
    </Steps>
  );
}
