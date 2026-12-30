import { useEffect, useRef, useState } from "react";
import { api, type MeetingDetail } from "../../api";
import { Transcript } from "../../components/Transcript";
import { Message } from "../../components/ui";
import { segmentIndexAt } from "../../lib/segments";
import { t } from "../../strings";

export interface Seek {
  at: number;
  /** Changes on every jump, so the same moment can be opened twice. */
  n: number;
}

export function VideoTab({ detail, seek, onJump }: { detail: MeetingDetail; seek: Seek | null; onJump: (s: number) => void }) {
  const video = useRef<HTMLVideoElement>(null);
  const [failed, setFailed] = useState(false);
  const [line, setLine] = useState<number | null>(seek?.at ?? null);

  useEffect(() => {
    const el = video.current;
    if (!el || !seek) return;
    const go = () => {
      el.currentTime = seek.at;
      // Playback can be refused without a click; the user still has the controls.
      el.play().catch(() => {});
    };
    if (el.readyState >= 1) {
      go();
      return;
    }
    el.addEventListener("loadedmetadata", go, { once: true });
    return () => el.removeEventListener("loadedmetadata", go);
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
          // Only the line matters; a value per line avoids a render on every update.
          const i = segmentIndexAt(detail.segments, e.currentTarget.currentTime);
          setLine(detail.segments[i]?.start ?? null);
        }}
        className="mx-6 aspect-video max-h-[60%] shrink-0 rounded-lg bg-black"
      />
      <div className="scroll mt-2 min-h-0 flex-1 px-6 pb-6"><Transcript segments={detail.segments} language={detail.language} focusAt={line} onJump={onJump} /></div>
    </div>
  );
}
