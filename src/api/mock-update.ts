/** Fake updates, see `scenario` in mock.ts. */
import type { Language, UpdateInfo, UpdateState } from "./types";

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

const version = "0.4.0";
const TOTAL = 48_300_000;
const NOTES: Record<Language, string> = {
  en: "- **The transcript follows the video.** Click any line to go to that moment.\n- Meetings in 78 languages. Pick one before you record.\n- Recaps are written about a third faster.\n\n### Fixed\n\n- Recording no longer stops when a second screen is unplugged.\n- Names with accents are kept in file names.\n\nEverything that changed is in the [full list](https://example.com/changes).",
  vi: "- **Transcript đi theo video.** Bấm vào dòng nào là tới đúng lúc đó.\n- Ghi được cuộc họp bằng 78 ngôn ngữ. Chọn trước khi ghi.\n- Biên bản viết nhanh hơn khoảng một phần ba.\n\n### Đã sửa\n\n- Rút màn hình thứ hai ra không còn làm dừng ghi.\n- Tên có dấu được giữ nguyên trong tên file.\n\nXem mọi thay đổi trong [danh sách đầy đủ](https://example.com/changes).",
};

type Failure = Pick<Extract<UpdateState, { kind: "error" }>, "step" | "reason" | "message">;
const FAILURES: Record<string, Failure> = {
  "update-check-error": { step: "check", reason: "offline", message: "Could not look for updates. Check your internet connection and try again." },
  "update-download-error": { step: "download", reason: "offline", message: "The update was not downloaded completely. Check your internet connection and try again." },
  "update-signature": { step: "download", reason: "signature", message: "The update that was downloaded is not genuine or is damaged, so it was not installed. The version you have still works." },
  "update-location": { step: "install", reason: "location", message: "Twenty Recap cannot be updated where it is now. Quit it, drag it to the Applications folder, open it from there and try again." },
  "update-install-error": { step: "install", reason: "other", message: "Could not install the update. The version you have still works. You can also download the new one and install it yourself." },
};

export function createMockUpdates(scenario: string, language: () => Language, recording: () => boolean, emit: (info: UpdateInfo) => void) {
  const failure = FAILURES[scenario];
  const available = (): UpdateState => ({ kind: "available", version, notes: NOTES[language()] });
  const ready = (): UpdateState => ({ kind: "ready", version, notes: NOTES[language()] });
  const hasUpdate = scenario.startsWith("update") && scenario !== "update-check-error";
  const info: UpdateInfo = { currentVersion: "0.3.0", checkedAt: hasUpdate ? new Date().toISOString() : null, state: !hasUpdate ? { kind: "idle" } : scenario === "update-ready" ? ready() : available() };
  const show = (state: UpdateState) => {
    info.state = state;
    emit({ ...info });
  };
  const fail = ({ step, reason, message }: Failure) => show({ kind: "error", step, reason, message, version: step === "check" ? null : version });
  return {
    /** The notes follow the language. */
    refresh: () => {
      if (info.state.kind === "available") show(available());
      else if (info.state.kind === "ready") show(ready());
    },
    getUpdate: async () => ({ ...info }),
    checkForUpdate: async () => {
      show({ kind: "checking" });
      await wait(900);
      if (failure?.step === "check") fail(failure);
      else {
        info.checkedAt = new Date().toISOString();
        show(hasUpdate ? available() : { kind: "idle" });
      }
      return { ...info };
    },
    installUpdate: async () => {
      if (failure?.reason === "location") return fail(failure);
      if (info.state.kind !== "ready") {
        const total = scenario === "update-no-total" ? null : TOTAL;
        for (let received = 0; received < TOTAL; received += TOTAL / 40) {
          show({ kind: "downloading", version, received, total });
          await wait(120);
          if (failure?.step === "download" && received > TOTAL * 0.4) return fail(failure);
        }
        show(ready());
      }
      if (recording()) throw "A meeting is being recorded. Install the update when the recording has ended.";
      if (scenario === "update-busy") throw "Claude is still writing. Install the update when it is done.";
      show({ kind: "installing", version });
      await wait(2500);
      if (failure) return fail(failure);
      info.currentVersion = version;
      show({ kind: "idle" });
    },
    openDownloadPage: async () => {
      throw "The download page only opens in the real app.";
    },
  };
}
