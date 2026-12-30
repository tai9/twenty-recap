/** What was said and written in the demo meetings, see mock.ts. */
import type { Speaker } from "./types";

export type Line = [start: number, speaker: Speaker, text: string];

const RECAP_EN = `# Sprint planning 2.4: new checkout

## Summary

The team settled the scope of **2.4**: ship the one-page checkout, keep card and PayPal as they are, and move Apple Pay to 2.5. The main reason is the address step, where 38% of shoppers leave, twice as many as at payment [4:05]. The release is planned for **Thursday, January 14**, starting with 20% of users for the first two days [33:20].

## Why shoppers leave the cart [4:05]

Priya went through the December numbers from PostHog. The address step takes 74 seconds on average, mostly because country, state, and city are three separate dropdowns [4:05]. Returning customers type everything again, since the app only remembers an address when they tap "Save".

![Checkout funnel, December](shots/00-04-10.jpg)

Mateo pointed out that the Android numbers may be counted twice, because \`checkout_started\` fires again when the phone is rotated [6:50]. Priya will filter them, but everyone agreed the conclusion stands.

## The one-page design [9:30]

Ingrid demoed the prototype: address at the top, payment in the middle, and the order button always at the bottom [9:30]. Two changes came out of it:

1. Shipping cost has to show before the payment choice, because it is what people ask support about most [12:40].
2. The discount code should be folded away, so people without one don't leave to look for it [13:55].

## Technical risk [21:30]

The shipping rate API is slow, with a p95 of about 2.1 seconds. Mateo proposed caching rates per warehouse and region for 10 minutes [21:30]. That does not yet cover rates that change during the day.

![Rollout plan](shots/00-33-25.jpg)

## Action items

| Task | Owner | Due |
| --- | --- | --- |
| Filter the duplicate Android events and send new numbers | Priya | Thu, Dec 31 |
| Update the prototype: shipping cost first, discount code folded | Ingrid | Mon, Jan 4 |
| Cache shipping rates and measure p95 again | Mateo | Wed, Jan 6 |
| Write the plan for turning the flag off, and who is on call | Me | Fri, Jan 8 |

## Decisions

- Checkout goes from three steps to one page, with the address filled in from the last order [9:30].
- Apple Pay is not in 2.4. The contract with the payment provider is not signed yet [15:10].
- The \`checkout_v2\` flag is rolled out by percentage of users, not by region [33:20].
- If the crash rate passes 0.5% in the first 24 hours, the flag goes off without another meeting [36:45].

## Open questions

- Who answers support tickets during the first two days of the rollout [41:15].
- Whether to announce the new checkout with a push notification. Ingrid leans towards no [43:00].
`;

const LINES_EN: Line[] = [
  [4, "me", "Morning, everyone. Let's lock the scope for 2.4 today, and try to be done in 45 minutes."],
  [16, "others", "Sounds good. I pulled the December checkout numbers, I'll share my screen."],
  [28, "me", "Yes, go ahead."],
  [245, "others", "This is the funnel from PostHog. We lose 38% at the address step, and only about 19% at payment."],
  [262, "others", "They spend 74 seconds on this screen on average, mostly picking country, state, and city."],
  [281, "me", "What about people who've bought before? Do they have to type it all again?"],
  [289, "others", "They do. We only remember it when they tap Save, and almost nobody does."],
  [410, "others", "One thing, the Android numbers might be counted twice. Checkout started fires again when you rotate the phone."],
  [424, "others", "I'll filter those out, but I don't think it changes the conclusion."],
  [570, "others", "Let me demo the prototype. Everything's on one page, and the address comes from the last order."],
  [588, "me", "That's a lot cleaner. So the order button always stays at the bottom?"],
  [596, "others", "Right, it's sticky, and it moves up when the keyboard opens."],
  [760, "me", "Shipping cost has to come before payment. Support says it's the question they get most."],
  [774, "others", "Okay, I'll move it right under the address."],
  [835, "others", "And I'd like to fold the discount code away. If you have one, you open it."],
  [910, "others", "On Apple Pay, the provider still hasn't signed the contract. I'm worried we won't make it."],
  [925, "me", "Then it moves to 2.5. This release stays with card and PayPal."],
  [1290, "others", "The shipping rate API is at 2.1 seconds, p95. I want to cache it per warehouse and region, for 10 minutes."],
  [1308, "me", "What happens if the rates change in the middle of the day?"],
  [1315, "others", "I haven't handled that yet. Let me think about how we clear the cache."],
  [2000, "me", "Let's start with 20% for the first two days, by percentage of users and not by region."],
  [2015, "others", "Okay, I'll put it behind the checkout v2 flag."],
  [2205, "me", "If crashes go over 0.5% in the first 24 hours, just turn the flag off. No meeting needed."],
  [2475, "others", "Who's answering support tickets on those two days?"],
  [2483, "me", "Let me check with the support team and get back to you."],
  [2580, "others", "I don't think we need a push notification. People will find it on their own."],
  [2790, "me", "Great, thanks, everyone. I'll send the recap after this."],
];

const RECAP_VI = `# Review thiết kế màn theo dõi đơn

## Tóm tắt

Nhóm chọn phương án **dòng thời gian** cho màn theo dõi đơn, bỏ bản đồ ở bản đầu vì vị trí shipper cập nhật quá chậm [3:10]. Bản thiết kế cuối gửi cho dev vào **thứ Hai 4/1** [18:20].

## Dòng thời gian thay cho bản đồ [3:10]

Vị trí shipper chỉ cập nhật 5 phút một lần, nên bản đồ dễ làm người dùng tưởng đơn bị kẹt [3:10]. Thảo đề xuất bốn mốc: đã nhận đơn, đang chuẩn bị, đang giao, đã giao. Mốc hiện tại luôn kèm giờ dự kiến [5:45].

## Khi đơn bị trễ [11:30]

Thông báo trễ cần nói rõ giờ mới và lý do, không chỉ đổi màu [11:30]. Nút gọi shipper chỉ hiện khi đơn đang giao.

## Việc cần làm

| Việc | Người làm | Hạn |
| --- | --- | --- |
| Vẽ lại trạng thái trễ, thêm giờ dự kiến mới | Thảo | Thứ Năm 31/12 |
| Kiểm tra API có trả lý do trễ không | Huy | Thứ Hai 4/1 |

## Quyết định

- Bản đầu dùng dòng thời gian bốn mốc, không có bản đồ [5:45].

## Còn bỏ ngỏ

- Có cho đổi địa chỉ khi đơn đang giao hay không [16:40].
`;

const LINES_VI: Line[] = [
  [6, "me", "Chào mọi người, hôm nay mình xem hai phương án cho màn theo dõi đơn nhé."],
  [18, "others", "Dạ, em share màn hình luôn. Bên trái là bản đồ, bên phải là dòng thời gian."],
  [190, "others", "Vị trí shipper 5 phút mới cập nhật một lần, nhìn bản đồ dễ tưởng đơn bị kẹt."],
  [214, "me", "Vậy bản đầu mình bỏ bản đồ đi, làm dòng thời gian cho chắc."],
  [345, "others", "Em chia bốn mốc, mốc hiện tại luôn có giờ dự kiến."],
  [690, "me", "Lúc trễ thì phải nói giờ mới và lý do, chứ đổi màu thôi thì không ai hiểu."],
  [712, "others", "Để em kiểm tra API có trả lý do không."],
  [1000, "others", "Đang giao mà khách muốn đổi địa chỉ thì sao ạ?"],
  [1012, "me", "Cái đó mình chưa chốt được, để hỏi bên vận chuyển đã."],
  [1100, "me", "Vậy thứ Hai tuần sau gửi bản cuối cho dev nhé."],
];

export const EN = { untitled: "Meeting", lines: LINES_EN, recap: RECAP_EN };
export const VI = { title: "Review thiết kế màn theo dõi đơn", untitled: "Cuộc họp", lines: LINES_VI, recap: RECAP_VI };

export const EXPORT_COMMAND = `python3 - <<'PY'
from openpyxl import Workbook
from openpyxl.styles import Font

book = Workbook()
sheet = book.active
sheet.title = "Action items"
sheet.append(["Task", "Owner", "Due"])
for cell in sheet[1]:
    cell.font = Font(bold=True)
sheet.append(["Filter duplicate Android events", "Priya", "Dec 31"])
sheet.append(["Update the checkout prototype", "Ingrid", "Jan 4"])
sheet.append(["Cache shipping rates, measure p95", "Mateo", "Jan 6"])
sheet.append(["Plan for turning the flag off", "Me", "Jan 8"])
book.save("action-items.xlsx")
PY`;

/** ?scenario=scripts: one short meeting per writing system, to check direction, fonts and wrapping. */
export const SCRIPTS: { language: string; title: string; lines: Line[]; recap: string }[] = [
  {
    language: "ar",
    title: "اجتماع التخطيط للإصدار 2.4",
    lines: [
      [4, "me", "صباح الخير جميعًا، نريد اليوم تحديد نطاق الإصدار 2.4 خلال نصف ساعة."],
      [15, "others", "لدي أرقام صفحة الدفع من PostHog، سأشارك الشاشة الآن."],
    ],
    recap: "## الملخص\n\nاتفق الفريق على إطلاق صفحة **checkout** الجديدة يوم الخميس 14 يناير [0:15].\n\n## المهام\n\n- مراجعة أرقام Android مع PostHog [0:15].\n- تحديث النموذج الأولي.\n\n| المهمة | المسؤول | الموعد |\n| --- | --- | --- |\n| مراجعة الأرقام | Priya | 31/12 |\n",
  },
  {
    language: "ur",
    title: "نئے ورژن کی منصوبہ بندی",
    lines: [[4, "me", "آج ہم نئے ورژن کے بارے میں فیصلہ کریں گے۔"], [12, "others", "ٹھیک ہے، میں اپنی اسکرین دکھاتا ہوں۔"]],
    recap: "## خلاصہ\n\nٹیم نے نیا ورژن جمعرات کو جاری کرنے کا فیصلہ کیا [0:12].\n",
  },
  {
    language: "ja",
    title: "スプリント計画 2.4：新しいチェックアウト画面の仕様と公開日程の確認",
    lines: [
      [4, "me", "おはようございます。今日は2.4の範囲を決めましょう。四十五分以内に終わらせたいと思います。"],
      [16, "others", "十二月のチェックアウトの数字を用意しました。画面を共有しますので、少々お待ちください。住所入力の画面で三十八パーセントの方が離脱しています。"],
    ],
    recap: "## 概要\n\nチームは **2.4** の範囲を決定しました。一ページのチェックアウトを公開し、Apple Pay は 2.5 に延期します [0:16]。\n\n## タスク\n\n- Android の重複イベントを除外する [0:16]\n",
  },
  {
    language: "zh-Hans",
    title: "2.4 版本规划会议：新的结账页面",
    lines: [[4, "me", "大家早上好，今天我们确定2.4版本的范围，争取四十五分钟内结束。"], [16, "others", "好的，我准备了十二月的结账数据，现在共享屏幕。地址这一步有百分之三十八的用户离开，是支付步骤的两倍。"]],
    recap: "## 摘要\n\n团队确定了 **2.4** 的范围：上线单页结账，Apple Pay 推迟到 2.5 [0:16]。\n",
  },
  {
    language: "th",
    title: "วางแผนสปรินต์ 2.4 หน้าชำระเงินใหม่",
    lines: [[4, "me", "สวัสดีทุกคน วันนี้เรามาสรุปขอบเขตของเวอร์ชันสองจุดสี่กัน พยายามให้เสร็จภายในสี่สิบห้านาที"], [16, "others", "ได้เลย ฉันเตรียมตัวเลขหน้าชำระเงินของเดือนธันวาคมไว้แล้ว ขอแชร์หน้าจอเลยนะ ผู้ใช้สามสิบแปดเปอร์เซ็นต์ออกจากหน้าที่อยู่"]],
    recap: "## สรุป\n\nทีมตกลงขอบเขตของ **2.4** และเลื่อน Apple Pay ไปเวอร์ชัน 2.5 [0:16]\n",
  },
];
