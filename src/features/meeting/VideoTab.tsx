import { useEffect, useRef, useState } from "react";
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

export function VideoTab({ detail, seek, onJump }: { detail: MeetingDetail; seek: Seek | null; onJump: (s: number) => void }) {
  const video = useRef<HTMLVideoElement>(null);
  const [failed, setFailed] = useState(false);
  const [line, setLine] = useState<number | null>(seek?.at ?? null);

  useEffect(() => {
    const el = video.current;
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

  if (!detail.videoPath) {
    const working = detail.status === "transcribing" || detail.status === "recording";
    return <div className="px-6"><Message title={working ? t.meeting.videoPendingTitle : t.meeting.noVideoTitle} body={working ? t.meeting.videoPendingBody : t.meeting.noVideoBody} /></div>;
  }
  if (failed) return <div className="px-6"><Message title={t.meeting.videoErrorTitle} body={t.meeting.videoErrorBody} /></div>;
  return (
    <div className="flex h-full flex-col">
      <video
        ref={video}
        controls
        preload="metadata"
        src={api.fileUrl(detail.videoPath)}
        aria-label={detail.title}
        onError={() => setFailed(true)}
        onTimeUpdate={(e) => {
          // On the way to a jump the time is still the old one.
          if (e.currentTarget.seeking) return;
          // Only the line matters; a value per line avoids a render on every update.
          const i = lineAt(detail.segments, e.currentTarget.currentTime);
          setLine(detail.segments[i]?.start ?? null);
        }}
        className="mx-6 aspect-video max-h-[60%] shrink-0 rounded-lg bg-black"
      />
      <div className="scroll mt-2 min-h-0 flex-1 px-6 pb-6"><Transcript segments={detail.segments} language={detail.language} focusAt={line} besideVideo onJump={onJump} /></div>
    </div>
  );
}
