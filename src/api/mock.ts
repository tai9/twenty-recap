/**
 * Fake backend for `pnpm dev` in a plain browser. Pick a case with ?scenario=
 * empty | no-permission | no-mic | no-claude | logged-out | failed | low-disk | load-error
 */
import type { Api, AppStatus, ChatMessage, Events, Meeting, MeetingDetail, Segment, Settings, Shot } from "./types";

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

const RECAP = `# Sprint planning 2.4: checkout mới

## Tóm tắt

Nhóm chốt phạm vi bản **2.4**: ra mắt checkout một trang, giữ nguyên COD và ví MoMo, dời Apple Pay sang 2.5. Lý do chính là tỉ lệ rớt ở bước địa chỉ đang 38%, cao gấp đôi bước thanh toán [4:05]. Ngày phát hành dự kiến là **thứ Năm 15/1**, rollout 20% trong hai ngày đầu [33:20].

## Quyết định

- Checkout gộp ba bước thành một trang, địa chỉ tự điền từ đơn gần nhất [9:30].
- Apple Pay không nằm trong 2.4. Hợp đồng với cổng thanh toán chưa ký xong [15:10].
- Bật feature flag \`checkout_v2\` theo phần trăm user, không theo khu vực [33:20].
- Nếu crash rate vượt 0,5% trong 24 giờ đầu thì tắt flag, không cần họp lại [36:45].

## Nội dung thảo luận

### Vì sao người dùng bỏ giỏ hàng

Linh trình bày số liệu tháng 12 từ PostHog. Bước nhập địa chỉ mất trung bình 74 giây, phần lớn do phải chọn tỉnh, quận, phường từ ba dropdown riêng [4:05]. Người dùng quay lại vẫn phải nhập lại từ đầu vì app chỉ nhớ địa chỉ khi họ bấm "Lưu".

![Phễu checkout tháng 12](shots/00-04-10.jpg)

Huy lưu ý số liệu Android có thể bị đếm trùng vì event \`checkout_started\` bắn hai lần khi xoay màn hình [6:50]. Linh sẽ lọc lại, nhưng cả nhóm đồng ý kết luận không đổi.

### Thiết kế một trang

Thảo demo prototype: địa chỉ ở trên, cách thanh toán ở giữa, nút đặt hàng luôn nằm ở đáy [9:30]. Có hai góp ý:

1. Phí ship phải hiện trước khi chọn cách thanh toán, vì đây là lý do gọi CSKH nhiều nhất [12:40].
2. Mã giảm giá nên thu gọn, tránh khiến người không có mã đi tìm rồi bỏ dở [13:55].

### Rủi ro kỹ thuật

API tính phí ship trả về chậm, p95 khoảng 2,1 giây. Huy đề xuất cache theo cặp kho và quận trong 10 phút [21:30]. Phương án này chưa xử lý trường hợp đổi bảng giá giữa ngày.

![Kế hoạch phát hành](shots/00-33-25.jpg)

## Việc cần làm

| Việc | Người làm | Hạn |
| --- | --- | --- |
| Lọc lại event trùng trên Android, gửi số mới | Linh | Thứ Tư 31/12 |
| Sửa prototype: phí ship lên trên, thu gọn mã giảm giá | Thảo | Thứ Sáu 2/1 |
| Cache phí ship, đo lại p95 | Huy | Thứ Ba 6/1 |
| Viết kịch bản tắt flag và người trực | Tôi | Thứ Sáu 9/1 |

## Chưa chốt

- Ai trả lời CSKH trong hai ngày rollout đầu tiên [41:15].
- Có gửi push báo tính năng mới hay không. Thảo nghiêng về không [43:00].
`;

const LINES: [number, "me" | "others", string][] = [
  [4, "me", "Chào mọi người, hôm nay mình chốt scope cho bản 2.4 nhé, cố gắng xong trong 45 phút."],
  [16, "others", "Ok anh. Em có chuẩn bị số liệu checkout tháng 12, em share màn hình luôn."],
  [28, "me", "Ừ em share đi."],
  [245, "others", "Đây là funnel từ PostHog. Bước địa chỉ rớt 38%, trong khi bước thanh toán chỉ khoảng 19%."],
  [262, "others", "Trung bình họ mất 74 giây ở màn này, chủ yếu là chọn tỉnh, quận, phường."],
  [281, "me", "Người đã mua rồi thì sao, có phải nhập lại không?"],
  [289, "others", "Có ạ. App chỉ nhớ khi họ bấm Lưu, mà gần như không ai bấm."],
  [410, "others", "Khoan, số Android có thể bị đếm trùng. Event checkout started bắn hai lần khi xoay màn hình."],
  [424, "others", "Để em lọc lại, nhưng em nghĩ kết luận vẫn vậy."],
  [570, "others", "Em demo prototype nhé. Tất cả nằm trên một trang, địa chỉ tự điền từ đơn gần nhất."],
  [588, "me", "Nhìn gọn đấy. Nút đặt hàng luôn ở đáy à?"],
  [596, "others", "Dạ, sticky ở đáy, bàn phím mở lên thì nó đẩy theo."],
  [760, "me", "Phí ship phải hiện trước phần thanh toán. CSKH nói đây là câu hỏi nhiều nhất."],
  [774, "others", "Vậy em đưa lên ngay dưới địa chỉ."],
  [835, "others", "Còn mã giảm giá thì em muốn thu gọn lại, ai có mã thì mở ra."],
  [910, "others", "Về Apple Pay, bên cổng thanh toán chưa ký xong hợp đồng, em sợ không kịp."],
  [925, "me", "Vậy dời sang 2.5. Bản này giữ COD với MoMo thôi."],
  [1290, "others", "API phí ship p95 đang khoảng 2,1 giây. Em định cache theo kho và quận, 10 phút."],
  [1308, "me", "Nếu giữa ngày đổi bảng giá thì sao?"],
  [1315, "others", "Chỗ đó em chưa xử lý, để em nghĩ thêm cách clear cache."],
  [2000, "me", "Mình rollout 20% trong hai ngày đầu, theo phần trăm user chứ đừng theo khu vực."],
  [2015, "others", "Ok, em dùng feature flag checkout v2."],
  [2205, "me", "Crash rate quá 0,5% trong 24 giờ đầu thì tắt flag luôn, khỏi họp."],
  [2475, "others", "Hai ngày đó ai trả lời CSKH ạ?"],
  [2483, "me", "Để anh hỏi lại team support rồi báo."],
  [2580, "others", "Em nghĩ không cần push notification, để người dùng tự gặp."],
  [2790, "me", "Rồi, cảm ơn mọi người. Mình gửi biên bản sau nhé."],
];

const toSegments = (lines: typeof LINES): Segment[] =>
  lines.map(([start, speaker, text]) => ({ start, end: start + Math.max(3, text.length / 14), speaker, text }));

const slide = (title: string, rows: [string, number][]) =>
  "data:image/svg+xml," +
  encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" font-family="Helvetica, Arial"><rect width="1280" height="720" fill="#12263f"/><text x="80" y="120" font-size="48" font-weight="700" fill="#fff">${title}</text>${rows
      .map(
        ([label, value], i) =>
          `<text x="80" y="${222 + i * 110}" font-size="26" fill="#c9d6e6">${label}</text><rect x="400" y="${190 + i * 110}" width="${value * 7}" height="46" fill="#35b5a2"/><text x="${416 + value * 7}" y="${223 + i * 110}" font-size="26" fill="#fff">${value}%</text>`,
      )
      .join("")}</svg>`,
  );

const FILES: Record<string, string> = {
  "mock/a.jpg": slide("Checkout tháng 12", [["Giỏ hàng", 100], ["Địa chỉ", 62], ["Thanh toán", 50], ["Đặt hàng", 46]]),
  "mock/b.jpg": slide("Rollout checkout_v2", [["15/1", 20], ["17/1", 50], ["20/1", 100]]),
  // Served by the dev server only, so it never ships with the app.
  "mock/video.mp4": "/src/api/mock-assets/demo.mp4",
};
const SHOTS: Shot[] = [
  { at: 250, file: "shots/00-04-10.jpg", path: "mock/a.jpg" },
  { at: 2005, file: "shots/00-33-25.jpg", path: "mock/b.jpg" },
];

function daysAgo(days: number, hour: number, minute: number): string {
  const date = new Date();
  date.setDate(date.getDate() - days);
  date.setHours(hour, minute, 0, 0);
  return date.toISOString();
}

function makeMeeting(id: string, title: string, startedAt: string, durationSec: number, extra: Partial<MeetingDetail> = {}): MeetingDetail {
  return {
    id, title, startedAt, durationSec,
    status: "ready", error: null, hasVideo: true,
    segments: toSegments(LINES), recap: RECAP, chat: [], shots: SHOTS,
    videoPath: "mock/video.mp4", busy: false,
    ...extra,
  };
}

const CLAUDE_ERROR = "Claude báo đã hết hạn mức sử dụng. Thử lại sau 15:00.";

function seed(): MeetingDetail[] {
  return [
    makeMeeting("m1", "Sprint planning 2.4: checkout mới", daysAgo(0, 9, 32), 2832, {
      chat: [
        { role: "user", text: "Tôi phải làm gì, hạn khi nào?", at: daysAgo(0, 10, 30) },
        { role: "assistant", text: "Bạn có **hai việc**:\n\n- Viết kịch bản tắt flag và phân người trực, hạn thứ Sáu 9/1 [36:45].\n- Hỏi team support ai trả lời CSKH trong hai ngày rollout đầu [41:15]. Việc này chưa có hạn.", at: daysAgo(0, 10, 31) },
      ],
    }),
    makeMeeting("m2", "1:1 với Thảo", daysAgo(1, 16, 0), 1710),
    makeMeeting("m3", "Demo khách hàng Lotus Logistics", daysAgo(1, 10, 5), 4380, { status: "recap_failed", error: CLAUDE_ERROR, recap: null }),
    makeMeeting("m4", "Review thiết kế màn theo dõi đơn", daysAgo(4, 14, 0), 3120),
    makeMeeting("m5", "Phỏng vấn Senior Flutter: Nguyễn Hoàng Anh Khoa, vòng kỹ thuật", daysAgo(6, 9, 0), 3660),
    makeMeeting("m6", "Họp với cổng thanh toán về Apple Pay", daysAgo(38, 15, 30), 2460, { hasVideo: false, videoPath: null }),
    makeMeeting("m7", "Retro tháng 11", daysAgo(40, 17, 0), 2940, { hasVideo: false, videoPath: null }),
  ];
}

export function createMockApi(): Api {
  const scenario = new URLSearchParams(window.location.search).get("scenario") ?? "";
  const store = new Map((scenario === "empty" ? [] : seed()).map((m) => [m.id, m]));
  const listeners = new Map<string, Set<(payload: never) => void>>();
  const cancelled = new Set<string>();
  let settings: Settings = { glossary: "PostHog\nLotus Logistics\ncheckout_v2, MoMo, CSKH", videoRetentionDays: 30 };
  let active: MeetingDetail | null = null;
  let timer = 0;

  const status: AppStatus = {
    screen: scenario === "no-permission" ? "undetermined" : "granted",
    mic: scenario === "no-permission" || scenario === "no-mic" ? "undetermined" : "granted",
    claude: scenario === "no-claude" ? "missing" : scenario === "logged-out" ? "logged_out" : "ready",
    displays: [
      { id: 1, name: "Màn hình MacBook", width: 1512, height: 982, isMain: true },
      { id: 2, name: "DELL U2723QE", width: 2560, height: 1440, isMain: false },
    ],
    activeMeetingId: null,
    freeDiskBytes: scenario === "low-disk" ? 1.8e9 : 84e9,
  };

  function emit<K extends keyof Events>(event: K, payload: Events[K]) {
    listeners.get(event)?.forEach((handler) => handler(payload as never));
  }
  const summary = ({ id, title, startedAt, durationSec, status, error, hasVideo }: MeetingDetail): Meeting => ({
    id, title, startedAt, durationSec, status, error, hasVideo,
  });
  const find = (id: string) => {
    const meeting = store.get(id);
    if (!meeting) throw "Không tìm thấy cuộc họp này.";
    return meeting;
  };
  const update = (meeting: MeetingDetail, patch: Partial<MeetingDetail>) => {
    Object.assign(meeting, patch);
    emit("meeting:updated", summary(meeting));
  };

  async function stream(id: string, kind: "recap" | "chat", text: string): Promise<string> {
    let sent = "";
    for (const piece of text.match(/\S+\s*/g) ?? []) {
      if (cancelled.has(id)) break;
      await wait(45);
      sent += piece;
      emit("claude:delta", { meetingId: id, kind, text: piece });
    }
    return sent;
  }

  async function writeRecap(meeting: MeetingDetail) {
    cancelled.delete(meeting.id);
    update(meeting, { status: "recapping", busy: true, error: null });
    await wait(600);
    await stream(meeting.id, "recap", "Đang đọc transcript. Có ba chủ đề chính: phễu checkout, thiết kế một trang và kế hoạch rollout. Đang xem hai ảnh chụp màn hình để lấy số liệu. Đang đối chiếu mốc giờ rồi viết biên bản.");
    const error = cancelled.has(meeting.id)
      ? "Đã dừng theo yêu cầu."
      : status.claude === "missing"
        ? "Chưa tìm thấy Claude Code trên máy."
        : scenario === "failed" || status.claude === "logged_out"
          ? CLAUDE_ERROR
          : null;
    update(meeting, error
      ? { status: "recap_failed", error, busy: false }
      : { status: "ready", recap: RECAP.replace(/^# .*$/m, `# ${meeting.title}`), busy: false });
    emit("claude:done", { meetingId: meeting.id, kind: "recap", error });
  }

  return {
    getStatus: async () => {
      await wait(150);
      return { ...status, activeMeetingId: active?.id ?? null };
    },
    requestPermission: async (kind) => {
      await wait(500);
      status[kind] = kind === "screen" ? "denied" : "granted";
      return status[kind];
    },
    openPrivacySettings: async (kind) => {
      await wait(800);
      status[kind] = "granted";
    },

    startRecording: async () => {
      await wait(500);
      const now = new Date();
      const meeting = makeMeeting(`r${now.getTime()}`, `Cuộc họp ${now.getHours()}:${String(now.getMinutes()).padStart(2, "0")}`, now.toISOString(), 0, {
        status: "recording", segments: [], recap: null, shots: [], videoPath: null, hasVideo: false,
      });
      store.set(meeting.id, meeting);
      active = meeting;
      const started = performance.now();
      let next = 0;
      timer = window.setInterval(() => {
        const elapsedSec = (performance.now() - started) / 1000;
        meeting.durationSec = elapsedSec;
        const mine = LINES[next % LINES.length]![1] === "me";
        const voice = () => 0.04 + Math.random() * 0.3;
        emit("recording:tick", { meetingId: meeting.id, elapsedSec, micLevel: mine ? voice() : 0.002, systemLevel: mine ? 0.002 : voice() });
        if (elapsedSec > 2 + next * 2.4) {
          const [, speaker, text] = LINES[next % LINES.length]!;
          const segment: Segment = { start: Math.max(0, elapsedSec - 2), end: elapsedSec, speaker, text };
          meeting.segments.push(segment);
          emit("transcript:segment", { meetingId: meeting.id, segment });
          next += 1;
        }
      }, 200);
      return summary(meeting);
    },
    stopRecording: async () => {
      if (!active) throw "Không có bản ghi nào đang chạy.";
      const meeting = active;
      window.clearInterval(timer);
      await wait(700);
      active = null;
      update(meeting, { status: "transcribing", hasVideo: true, videoPath: "mock/video.mp4" });
      void wait(2500).then(() => writeRecap(Object.assign(meeting, { shots: SHOTS })));
      return summary(meeting);
    },
    discardRecording: async () => {
      window.clearInterval(timer);
      await wait(300);
      if (active) store.delete(active.id);
      active = null;
    },

    listMeetings: async () => {
      await wait(250);
      if (scenario === "load-error") throw "Không đọc được thư mục cuộc họp.";
      return [...store.values()].map(summary);
    },
    getMeeting: async (id) => {
      await wait(150);
      return structuredClone(find(id));
    },
    renameMeeting: async (id, title) => {
      update(find(id), { title });
      return summary(find(id));
    },
    deleteMeeting: async (id) => {
      await wait(200);
      store.delete(id);
    },
    revealMeeting: async () => {
      throw "Chỉ mở được thư mục trong app thật.";
    },

    runRecap: async (id) => void writeRecap(find(id)),
    sendChat: async (id, text) => {
      const meeting = find(id);
      cancelled.delete(id);
      meeting.busy = true;
      const message = (role: ChatMessage["role"], body: string): ChatMessage => ({ role, text: body, at: new Date().toISOString() });
      meeting.chat.push(message("user", text));
      await wait(900);
      const edits = /sửa|rút|thêm|đổi/i.test(text);
      const answer = await stream(id, "chat", edits
        ? "Đã sửa biên bản: ngày phát hành ghi rõ là **thứ Năm 15/1 lúc 10:00**, và thêm bạn là người chốt lịch trực CSKH [41:15]."
        : "Còn **hai điều** chưa chốt:\n\n- Người trả lời CSKH trong hai ngày rollout đầu [41:15].\n- Có gửi push báo tính năng mới hay không [43:00].\n\nNgoài ra, cache phí ship chưa xử lý trường hợp đổi bảng giá giữa ngày [21:48].");
      meeting.chat.push(message("assistant", answer));
      meeting.busy = false;
      if (edits && !cancelled.has(id) && meeting.recap) {
        update(meeting, {
          recap: meeting.recap
            .replace("**thứ Năm 15/1**", "**thứ Năm 15/1 lúc 10:00**")
            .replace("- Ai trả lời CSKH trong hai ngày rollout đầu tiên [41:15].", "- Ai trả lời CSKH trong hai ngày rollout đầu tiên. Bạn là người chốt [41:15]."),
        });
      }
      emit("claude:done", { meetingId: id, kind: "chat", error: null });
    },
    cancelClaude: async (id) => void cancelled.add(id),
    continueInClaude: async (id) => {
      await wait(300);
      find(id);
      if (status.claude === "missing") throw "Không tìm thấy Claude Code trên máy này. Hãy cài Claude Code rồi thử lại.";
      if (status.claude === "logged_out") throw "Claude chưa đăng nhập. Mở Claude Code và đăng nhập lại.";
    },

    getSettings: async () => {
      await wait(150);
      return { ...settings };
    },
    saveSettings: async (value) => {
      await wait(250);
      settings = { ...value };
    },

    fileUrl: (path) => FILES[path] ?? path,
    on: (event, handler) => {
      const set = listeners.get(event) ?? new Set();
      listeners.set(event, set);
      set.add(handler as (payload: never) => void);
      return () => void set.delete(handler as (payload: never) => void);
    },
  };
}
