import { useLayoutEffect, useRef, useState } from "react";
import type { LanguageCode, Segment } from "../../api";
import { Icon } from "../../components/Icon";
import { Transcript } from "../../components/Transcript";
import { Button, Message } from "../../components/ui";
import { t } from "../../strings";

export function LiveTranscript({ segments, language }: { segments: Segment[]; language: LanguageCode }) {
  const box = useRef<HTMLDivElement>(null);
  const [following, setFollowing] = useState(true);

  useLayoutEffect(() => {
    if (following && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [segments, following]);

  return (
    <div className="relative min-h-0 flex-1">
      <div
        ref={box}
        tabIndex={0}
        role="region"
        aria-label={t.recording.transcript}
        onScroll={(e) => {
          const el = e.currentTarget;
          setFollowing(el.scrollHeight - el.scrollTop - el.clientHeight < 60);
        }}
        className="scroll h-full px-6 pb-8 focus-visible:outline-offset-[-2px]"
      >
        {segments.length === 0 ? <Message title={t.recording.waitingTitle} body={t.recording.waitingBody} /> : <Transcript segments={segments} language={language} />}
      </div>
      {!following && (
        <Button look="strong" className="absolute bottom-4 left-1/2 -translate-x-1/2" onClick={() => setFollowing(true)}>
          <Icon name="down" size={16} />{t.recording.toLatest}
        </Button>
      )}
    </div>
  );
}
