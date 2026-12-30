/**
 * Fake backend for `pnpm dev` in a plain browser. Pick a case with ?scenario=
 * In the chat: "excel" asks to run a command and makes a file, "email" asks a question, "sửa" edits the recap.
 * empty | no-permission | no-mic | no-claude | logged-out | setup-error | failed | low-disk | load-error | saves | save-error
 * Connecting Claude succeeds by itself after a few seconds; the code "sai" is refused.
 */
import type {
  Api, AppStatus, ChatAnswer, ChatFile, ChatMessage, ChatOptions, ChatRequest, ChatStep, Events, Meeting, MeetingDetail, Segment,
  Settings, Shot, ClaudeSetup,
} from "./types";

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
    chatRequests: [], chatSteps: [], chatText: "", saved: null,
    ...extra,
  };
}

const message = (role: ChatMessage["role"], text: string, extra: Partial<ChatMessage> = {}): ChatMessage => ({
  role, text, at: new Date().toISOString(), attachments: [], steps: [], files: [], ...extra,
});

const EXPORT_COMMAND = `python3 - <<'PY'
from openpyxl import Workbook
from openpyxl.styles import Font

book = Workbook()
sheet = book.active
sheet.title = "Việc cần làm"
sheet.append(["Việc", "Người làm", "Hạn"])
for cell in sheet[1]:
    cell.font = Font(bold=True)
sheet.append(["Lọc lại event trùng trên Android", "Linh", "31/12"])
sheet.append(["Sửa prototype checkout", "Thảo", "2/1"])
sheet.append(["Cache phí ship, đo lại p95", "Huy", "6/1"])
sheet.append(["Viết kịch bản tắt flag", "Tôi", "9/1"])
book.save("viec-can-lam.xlsx")
PY`;

const CLAUDE_ERROR = "Claude báo đã hết hạn mức sử dụng. Thử lại sau 15:00.";

function seed(): MeetingDetail[] {
  return [
    makeMeeting("m1", "Sprint planning 2.4: checkout mới", daysAgo(0, 9, 32), 2832, {
      chat: [
        { role: "user", text: "Tôi phải làm gì, hạn khi nào?", at: daysAgo(0, 10, 30), attachments: [], steps: [], files: [] },
        { role: "assistant", text: "Bạn có **hai việc**:\n\n- Viết kịch bản tắt flag và phân người trực, hạn thứ Sáu 9/1 [36:45].\n- Hỏi team support ai trả lời CSKH trong hai ngày rollout đầu [41:15]. Việc này chưa có hạn.", at: daysAgo(0, 10, 31), attachments: [], steps: [], files: [] },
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
  /** Open requests, by request id; null means the turn was stopped. */
  const waiting = new Map<string, (answer: ChatAnswer | null) => void>();
  const always = new Set<string>();
  let settings: Settings = { glossary: "PostHog\nLotus Logistics\ncheckout_v2, MoMo, CSKH", videoRetentionDays: 30, chatModel: "default", chatMode: "edits", saveFolder: scenario === "saves" || scenario === "save-error" ? "/Users/demo/Documents/Cuộc họp" : null };
  let active: MeetingDetail | null = null;
  let timer = 0;

  const status: AppStatus = {
    screen: scenario === "no-permission" ? "undetermined" : "granted",
    mic: scenario === "no-permission" || scenario === "no-mic" ? "undetermined" : "granted",
    claude: scenario === "no-claude" || scenario === "setup-error" ? "missing" : scenario === "logged-out" ? "logged_out" : "ready",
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

  let setup: ClaudeSetup = { phase: "idle", message: null, canReopen: false };
  /** A newer run or a cancel makes older timers give up. */
  let setupRun = 0;
  const show = (phase: ClaudeSetup["phase"], extra: Partial<ClaudeSetup> = {}) => {
    setup = { phase, message: null, canReopen: false, ...extra };
    emit("claude:setup", { ...setup });
  };
  const connected = () => {
    status.claude = "ready";
    show("done");
  };

  async function connect() {
    const run = ++setupRun;
    const stale = () => run !== setupRun;
    show("checking");
    await wait(300);
    if (status.claude === "missing") {
      if (stale()) return;
      show("installing");
      await wait(2500);
      if (scenario === "setup-error" && !stale()) return show("error", { message: "Không kết nối được tới Claude. Kiểm tra mạng rồi thử lại." });
    }
    if (stale()) return;
    show("signing_in");
    await wait(600);
    if (stale()) return;
    show("signing_in", { canReopen: true });
    await wait(9000);
    if (!stale()) connected();
  }

  async function stream(id: string, kind: "recap" | "chat", text: string): Promise<string> {
    let sent = "";
    for (const piece of text.match(/\S+\s*/g) ?? []) {
      if (cancelled.has(id)) break;
      await wait(45);
      sent += piece;
      if (kind === "chat") find(id).chatText += piece;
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

  function saveCopy(meeting: MeetingDetail) {
    if (!settings.saveFolder) return;
    if (scenario === "save-error") return update(meeting, { saved: { path: settings.saveFolder, pending: false, error: `Không thấy thư mục ${settings.saveFolder}.` } });
    const pending = meeting.status === "transcribing" || meeting.status === "recapping";
    const path = `${settings.saveFolder}/2026-12-30 09-32 ${meeting.title.replace(/[:/]/g, "_")}`;
    update(meeting, { saved: { path, pending, error: null } });
    if (pending) void wait(6000).then(() => update(meeting, { saved: { path, pending: false, error: null } }));
  }

  function putStep(meeting: MeetingDetail, step: ChatStep) {
    meeting.chatSteps = [...meeting.chatSteps.filter((s) => s.id !== step.id), step];
    emit("chat:step", { meetingId: meeting.id, step });
  }
  async function doStep(meeting: MeetingDetail, label: string, detail: string, ms = 900) {
    if (cancelled.has(meeting.id)) return;
    const step = { id: crypto.randomUUID(), label, detail };
    putStep(meeting, { ...step, status: "running" });
    await wait(ms);
    putStep(meeting, { ...step, status: cancelled.has(meeting.id) ? "error" : "ok" });
  }
  async function ask(meeting: MeetingDetail, request: ChatRequest): Promise<ChatAnswer | null> {
    if (cancelled.has(meeting.id)) return null;
    meeting.chatRequests = [...meeting.chatRequests, request];
    emit("chat:request", { meetingId: meeting.id, request });
    const answer = await new Promise<ChatAnswer | null>((resolve) => waiting.set(request.id, resolve));
    waiting.delete(request.id);
    meeting.chatRequests = meeting.chatRequests.filter((r) => r.id !== request.id);
    emit("chat:request-closed", { meetingId: meeting.id, requestId: request.id });
    return answer;
  }

  async function runTurn(meeting: MeetingDetail, text: string, options: ChatOptions) {
    const { id } = meeting;
    const files: ChatFile[] = [];
    const say = (words: string) => stream(id, "chat", words);
    let recap = meeting.recap;
    await wait(700);
    if (/excel|xlsx/i.test(text)) {
      await doStep(meeting, "Đọc file", "recap.md", 600);
      await doStep(meeting, "Đọc file", "transcript.md", 600);
      const step = { id: crypto.randomUUID(), label: "Chạy lệnh", detail: EXPORT_COMMAND };
      if (!cancelled.has(id)) putStep(meeting, { ...step, status: "running" });
      const free = options.mode === "auto" || always.has(id);
      const answer: ChatAnswer | null = free
        ? { kind: "permission", decision: "allow" }
        : await ask(meeting, { id: crypto.randomUUID(), kind: "permission", title: "Chạy lệnh", detail: EXPORT_COMMAND, canAlways: true });
      const allowed = answer?.kind === "permission" && answer.decision !== "deny" && !cancelled.has(id);
      if (allowed) await wait(900);
      if (answer) putStep(meeting, { ...step, status: allowed ? "ok" : "error" });
      if (allowed) {
        await doStep(meeting, "Kiểm tra file", "viec-can-lam.xlsx", 600);
        files.push({ name: "viec-can-lam.xlsx", path: "/Users/demo/meeting/viec-can-lam.xlsx", bytes: 8_640 });
        await say("Đã xuất **4 việc** ra file Excel.\n\n| Việc | Người làm | Hạn |\n| --- | --- | --- |\n| Lọc event trùng | Linh | 31/12 |\n| Sửa prototype | Thảo | 2/1 |\n| Cache phí ship | Huy | 6/1 |\n| Kịch bản tắt flag | Tôi | 9/1 |\n\nMuốn đưa vào Google Sheets thì dán công thức này:\n\n```\n=IMPORTRANGE(\"viec-can-lam\"; \"A1:C5\")\n```\n");
      } else if (answer) {
        await say("Bạn đã từ chối chạy lệnh nên tôi chưa tạo file. Tôi có thể ghi danh sách việc thành bảng ngay trong biên bản, không cần chạy lệnh.");
      }
    } else if (/email/i.test(text)) {
      await doStep(meeting, "Đọc file", "recap.md");
      const answer = await ask(meeting, {
        id: crypto.randomUUID(),
        kind: "question",
        questions: [
          { question: "Email này gửi cho ai?", header: "Người nhận", multiSelect: false, options: [
            { label: "Cả nhóm dự án", description: "Linh, Huy, Thảo" },
            { label: "Ban giám đốc", description: "Ngắn hơn, tập trung vào ngày phát hành và rủi ro" },
          ] },
          { question: "Cần có những phần nào?", header: "Nội dung", multiSelect: true, options: [
            { label: "Quyết định", description: "" },
            { label: "Việc cần làm", description: "" },
            { label: "Điểm chưa chốt", description: "" },
          ] },
        ],
      });
      if (answer?.kind === "question") {
        const [to, parts] = Object.values(answer.answers);
        await say(`**Tiêu đề:** Kết quả họp sprint 2.4\n\nGửi ${to},\n\nCheckout một trang sẽ ra ngày 15/1, rollout 20% trong hai ngày đầu [33:20]. Email gồm: ${parts}.`);
      }
    } else if (/sửa|rút|thêm|đổi/i.test(text)) {
      await doStep(meeting, "Đọc file", "recap.md");
      await doStep(meeting, "Sửa file", "recap.md");
      await say("Đã sửa biên bản: ngày phát hành ghi rõ là **thứ Năm 15/1 lúc 10:00**, và thêm bạn là người chốt lịch trực CSKH [41:15].");
      recap = recap
        ?.replace("**thứ Năm 15/1**", "**thứ Năm 15/1 lúc 10:00**")
        .replace("- Ai trả lời CSKH trong hai ngày rollout đầu tiên [41:15].", "- Ai trả lời CSKH trong hai ngày rollout đầu tiên. Bạn là người chốt [41:15].") ?? null;
    } else {
      await say("Còn **hai điều** chưa chốt:\n\n- Người trả lời CSKH trong hai ngày rollout đầu [41:15].\n- Có gửi push báo tính năng mới hay không [43:00].\n\nNgoài ra, cache phí ship chưa xử lý trường hợp đổi bảng giá giữa ngày [21:48].");
    }
    const steps = meeting.chatSteps.map((s): ChatStep => (s.status === "running" ? { ...s, status: "error" } : s));
    if (meeting.chatText || steps.length > 0) meeting.chat.push(message("assistant", meeting.chatText, { steps, files }));
    Object.assign(meeting, { busy: false, chatText: "", chatSteps: [], chatRequests: [] });
    if (recap !== meeting.recap && !cancelled.has(id)) update(meeting, { recap });
    emit("claude:done", { meetingId: id, kind: "chat", error: null });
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
      void wait(300).then(() => saveCopy(meeting));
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

    pickSaveFolder: async () => {
      await wait(400);
      return (settings.saveFolder = "/Users/demo/Documents/Cuộc họp");
    },
    saveMeeting: async (id) => {
      await wait(900);
      settings.saveFolder ??= "/Users/demo/Documents/Cuộc họp";
      saveCopy(find(id));
      return true;
    },
    revealSaved: async () => {
      throw "Chỉ mở được thư mục trong app thật.";
    },

    runRecap: async (id) => void writeRecap(find(id)),
    sendChat: async (id, text, options) => {
      const meeting = find(id);
      if (meeting.busy) throw "Claude đang trả lời. Chờ xong hoặc bấm dừng.";
      cancelled.delete(id);
      Object.assign(meeting, { busy: true, chatText: "", chatSteps: [], chatRequests: [] });
      meeting.chat.push(message("user", text, { attachments: options.attachments.map((path) => path.split("/").pop() ?? path) }));
      void runTurn(meeting, text, options);
    },
    answerChat: async (id, requestId, answer) => {
      await wait(200);
      const settle = waiting.get(requestId);
      if (!settle) throw "Yêu cầu này đã đóng.";
      if (answer.kind === "permission" && answer.decision === "always") always.add(id);
      settle(answer);
    },
    cancelClaude: async (id) => {
      cancelled.add(id);
      for (const request of [...find(id).chatRequests]) waiting.get(request.id)?.(null);
    },
    pickFiles: async () => {
      await wait(200);
      return ["/Users/demo/Documents/bang-gia-ship-2026.pdf"];
    },
    saveAttachment: async (_id, name) => {
      await wait(400);
      return `/Users/demo/meeting/attachments/${name}`;
    },
    openFile: async () => {
      throw "Chỉ mở được file trong app thật.";
    },
    getClaudeSetup: async () => ({ ...setup }),
    setupClaude: async () => {
      if (!["checking", "installing", "signing_in"].includes(setup.phase)) void connect();
    },
    cancelClaudeSetup: async () => {
      setupRun += 1;
      show("idle");
    },
    submitClaudeCode: async (code) => {
      await wait(500);
      setupRun += 1;
      if (code.trim() === "sai") show("error", { message: "Mã chưa đúng. Hãy thử lại, rồi chép toàn bộ mã trên trang web." });
      else connected();
    },
    reopenClaudeLogin: async () => {},
    openDesktopDownload: async () => {
      window.open("https://claude.com/download", "_blank", "noopener");
    },

    openInClaude: async (id) => {
      await wait(900);
      if (find(id).busy) throw "Claude đang trả lời trong app. Chờ xong rồi mở tiếp.";
      throw "Không mở được Claude Desktop. Hãy cài Claude Desktop rồi thử lại.";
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
