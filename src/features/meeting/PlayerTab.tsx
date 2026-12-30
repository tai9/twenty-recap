import { useEffect, useRef, useState, type MediaHTMLAttributes, type RefObject } from "react";
import { api, type MeetingDetail } from "../../api";
import { Transcript } from "../../components/Transcript";
import { Message } from "../../components/ui";
import { lineAt } from "../../lib/follow";
import { t } from "../../strings";

export interface Seek {
  at: number;
  /** Changes on every jump, so the same moment can be opened twice. */
  n: number;
}

/** WebKit now and then pauses by itself right after a jump. Nobody clicks a line and then pause this fast. */
const OWN_PAUSE_MS = 300;

/** The video or, when there never was one, the sound, with the transcript that follows it. */
export function PlayerTab({ detail, seek, onJump }: { detail: MeetingDetail; seek: Seek | null; onJump: (s: number) => void }) {
  const player = useRef<HTMLMediaElement>(null);
  const [failed, setFailed] = useState(false);
  const [line, setLine] = useState<number | null>(seek?.at ?? null);

  useEffect(() => {
    const el = player.current;
    if (!el || !seek) return;
    // At once, also while the video is still loading.
    setLine(seek.at);
    // Playback can be refused without a click; the user still has the controls.
    const play = () => void el.play().catch(() => {});
    let jumpedAt = 0;
    let stopped = false;
    const paused = () => void (stopped ||= performance.now() - jumpedAt < OWN_PAUSE_MS);
    const landed = () => {
      // Of the jump before this one.
      if (el.seeking) return;
      el.removeEventListener("seeked", landed);
      el.removeEventListener("pause", paused);
      if (stopped && el.paused) play();
    };
    const go = () => {
      jumpedAt = performance.now();
      el.addEventListener("pause", paused);
      el.addEventListener("seeked", landed);
      el.currentTime = seek.at;
      play();
    };
    if (el.readyState >= 1) go();
    else el.addEventListener("loadedmetadata", go, { once: true });
    return () => {
      el.removeEventListener("loadedmetadata", go);
      el.removeEventListener("seeked", landed);
      el.removeEventListener("pause", paused);
    };
  }, [seek]);

  const text = t.meeting.player[detail.mediaKind];
  const path = detail.videoPath ?? detail.audioPath;
  if (!path) {
    const working = detail.status === "transcribing" || detail.status === "recording";
    return <div className="px-6"><Message title={working ? text.pendingTitle : text.noneTitle} body={working ? text.pendingBody : text.noneBody} /></div>;
  }
  if (failed) return <div className="px-6"><Message title={text.errorTitle} body={text.errorBody} /></div>;
  const props: MediaHTMLAttributes<HTMLMediaElement> = {
    controls: true,
    preload: "metadata",
    src: api.fileUrl(path),
    "aria-label": detail.title,
    onError: () => setFailed(true),
    onTimeUpdate: (e) => {
      // On the way to a jump the time is still the old one.
      if (e.currentTarget.seeking) return;
      // Only the line matters; a value per line avoids a render on every update.
      const i = lineAt(detail.segments, e.currentTarget.currentTime);
      setLine(detail.segments[i]?.start ?? null);
    },
  };
  return (
    <div className="flex h-full flex-col">
      {detail.videoPath ? (
        <video ref={player as RefObject<HTMLVideoElement | null>} {...props} className="mx-6 aspect-video max-h-[60%] shrink-0 rounded-lg bg-black" />
      ) : (
        // Dark, as the video is: the light controls of WebKit are white on grey, and hide how far it got.
        <div className="shrink-0 px-6"><audio ref={player as RefObject<HTMLAudioElement | null>} {...props} className="block w-full rounded-lg bg-black scheme-dark" /></div>
      )}
      <div className="scroll mt-2 min-h-0 flex-1 px-6 pb-6"><Transcript segments={detail.segments} language={detail.language} focusAt={line} besideVideo onJump={onJump} /></div>
    </div>
  );
}
