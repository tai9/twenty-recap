<p align="right"><a href="README.md">English</a> · <b>Tiếng Việt</b></p>

<p align="center">
  <img src="docs/images/vi/hero.png" alt="Twenty Recap: bấm ghi, có biên bản. Trong app đang mở một biên bản đã viết xong." width="100%">
</p>

<h1 align="center">Twenty Recap</h1>

<p align="center">
  <b>Bấm ghi. Họp. Bấm dừng. Đọc biên bản.</b><br>
  App ghi cuộc họp cho Mac và Windows, miễn phí, mã nguồn mở. Họp được bằng hơn 70 thứ tiếng.
</p>

<p align="center">
  <a href="https://github.com/tai9/twenty-recap/releases/latest/download/TwentyRecap.dmg"><img src="docs/images/vi/download-mac.png" alt="Tải cho Mac: macOS 15 trở lên, chip Apple" width="324"></a>
  <a href="https://github.com/tai9/twenty-recap/releases/latest/download/TwentyRecap-Setup.exe"><img src="docs/images/vi/download-windows.png" alt="Tải cho Windows: Windows 10 hoặc 11, 64-bit" width="324"></a>
</p>

<p align="center">
  Tải xong: <a href="#trên-mac">2 bước trên Mac</a> · <a href="#trên-windows">2 bước trên Windows</a>
</p>

<p align="center">
  <a href="#app-làm-được-gì">App làm được gì</a> ·
  <a href="#cài-đặt">Cài đặt</a> ·
  <a href="#dữ-liệu-của-bạn">Dữ liệu của bạn</a> ·
  <a href="#hỏi-đáp">Hỏi đáp</a> ·
  <a href="#tự-build-từ-mã-nguồn">Tự build</a>
</p>

---

Không có bot nào vào phòng họp, người khác cũng không phải cài gì. Twenty Recap ghi những gì hiện trên màn hình và những
gì bạn nghe, nên dùng được với Zoom, Meet, Teams hay bất cứ thứ gì phát trên máy. Lời nói được chuyển thành chữ ngay trên
máy bạn, rồi Claude của chính bạn viết biên bản.

> [!NOTE]
> **Bản dùng thử sớm.** Chúng tôi mới thử tiếng Việt và tiếng Anh, và chưa dùng nhiều trong họp thật; riêng tiếng Anh mới
> chỉ thử với giọng đọc máy. Bản Windows đã chạy thử trên máy thật, nhưng cũng chưa dùng nhiều. Hãy ghi thử một phút trước
> khi dùng cho cuộc họp quan trọng.

## App làm được gì

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/vi/language-dark.png">
  <img src="docs/images/vi/language-light.png" alt="Sau khi bấm ghi, app hỏi cuộc họp nói tiếng gì: English, Tiếng Việt, hoặc một tiếng khác trong danh sách dài có ô tìm kiếm">
</picture></p>

- **Chỉ một nút.** Màn hình, mic và tiếng máy được ghi cùng lúc.
- **Theo đúng tiếng bạn họp.** Khi bạn bấm **Bắt đầu ghi**, app hỏi cuộc họp nói tiếng gì, transcript và biên bản sẽ theo
  tiếng đó. Nếu lúc nào cũng họp một thứ tiếng, hãy chọn **Không hỏi lại**. Muốn đổi thì đổi ở màn hình chính hoặc trong
  Cài đặt.
- **Hơn 70 thứ tiếng.** Tiếng Việt và tiếng Anh có sẵn trong app. Tiếng Tây Ban Nha, Ý và Bồ Đào Nha cũng không cần tải
  thêm. Các tiếng khác được tải về một lần, khoảng 30 đến 40 MB, khi bạn chọn lần đầu; sau đó dùng được cả khi không có
  mạng. Nút và menu của app có tiếng Việt và tiếng Anh.

<details>
<summary><b>Danh sách ngôn ngữ và độ chính xác</b></summary><br>

Tiếng Việt, Anh, Afrikaans, Albania, Amharic, Ả Rập, Armenia, Assam, Azerbaijan, Ba Lan, Ba Tư, Bashkir, Belarus,
Bengal, Bosnia, Bồ Đào Nha, Bulgaria, Croatia, Do Thái, Đan Mạch, Đức, Estonia, Georgia, Gujarati, Hà Lan, Hàn, Hindi,
Hungary, Hy Lạp, Iceland, Indonesia, Kannada, Kazakh, Khmer, Kurd (Kurmanji và Sorani), Kyrgyz, Lào, Latvia, Litva,
Macedonia, Mã Lai, Malayalam, Marathi, Miến Điện, Mông Cổ, Na Uy (Bokmål và Nynorsk), Nga, Nhật, Odia, Pháp, Phần Lan,
Punjab, Quảng Đông, Romania, Séc, Serbia (chữ Kirin và Latin), Sinhala, Slovak, Slovenia, Tajik, Tamil, Tatar, Tây Ban
Nha, Telugu, Thái, Thổ Nhĩ Kỳ, Thụy Điển, Trung (giản thể và phồn thể), Turkmen, Ukraina, Urdu, Uzbek (chữ Kirin và
Latin), Ý.

Độ chính xác mỗi thứ tiếng một khác, có khi chênh nhau nhiều. Tác giả của tinyasr, phần nhận dạng giọng nói trong app, có
công bố [tỉ lệ sai của từng thứ tiếng](https://dkaraush.github.io/tinyasr/benchmark.html).
</details>

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/vi/record-dark.png">
  <img src="docs/images/vi/record-light.png" alt="Đang ghi: đồng hồ, mức âm thanh của bạn và của người khác, transcript hiện ra từng câu">
</picture></p>

- **Transcript hiện ngay khi đang họp**, tách riêng lời *bạn* (từ mic) và lời *người khác* (từ tiếng máy). Tất cả được làm
  trên máy bạn.
- **Dùng được cả bản ghi có sẵn.** Bấm **Nhập file có sẵn** ở màn hình chính, hoặc thả file âm thanh hay video vào đó. Bạn
  cũng có transcript, biên bản và khung chat như thường, nhưng transcript không ghi ai đang nói. Dùng được MP4, MOV, M4A,
  MP3, WAV và nhiều loại khác; trên Mac thì không mở được WebM và MKV. Một giờ âm thanh mất khoảng 25 giây để thành
  transcript trên máy M4 Pro.

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/vi/recap-dark.png">
  <img src="docs/images/vi/recap-light.png" alt="Biên bản có các mốc giờ mở được video, bên cạnh là khung chat với Claude">
</picture></p>

- **Biên bản đầy đủ, viết sẵn.** Tóm tắt, nội dung theo từng chủ đề, việc cần làm kèm người làm và hạn, các quyết định,
  những điều còn bỏ ngỏ.
- **Mốc giờ bấm được.** Bấm vào là video phát từ đúng chỗ đó. Slide và demo được chụp lại mỗi khi màn hình đổi, đặt ngay
  cạnh đoạn nói về nó.
- **Hỏi, sửa, nhờ làm tiếp.** "Tôi phải làm gì, hạn khi nào?" "Xuất việc cần làm ra file Excel." Khung chat là một phiên
  Claude Code đầy đủ, dùng được skill và các công cụ bạn đã nối. Bấm một nút là tiếp tục trong Claude Desktop.
- **Đúng tên, đúng thuật ngữ.** Nhập tên người, tên dự án, từ chuyên môn một lần ở mục **Từ riêng** trong Cài đặt để chúng
  ít bị viết sai hơn.
- **Chọn model viết biên bản.** Trong Cài đặt, bạn chọn model Claude và mức suy nghĩ, hoặc cứ để **Tự động**. Bấm **Viết
  lại** ở một cuộc họp để có biên bản mới, đổi model khác cũng được.
- **Biết tốn bao nhiêu.** Dòng phía trên biên bản cho biết viết mất bao lâu và model nào viết. Bấm vào để xem số token, thời
  gian làm transcript, dung lượng đã dùng và, với cuộc họp được ghi, bạn và người khác nói bao nhiêu. Các số này được lưu
  trên máy bạn.
- **Lưu vào chỗ bạn chọn.** Chọn thư mục một lần, từ đó mọi bản ghi đều được chép vào: video, transcript, biên bản, ảnh
  màn hình.
- **Cập nhật bằng một nút.** Có bản mới thì app báo, và chỉ cài khi bạn bấm.

## Cài đặt

Chỉ nên tải app từ trang này. Muốn kiểm tra file đã tải, hãy so mã SHA-256 của nó với mã trong
[ghi chú phát hành](https://github.com/tai9/twenty-recap/releases/latest).
Các hình dưới đây là hình vẽ đơn giản hoá.

### Trên Mac

Cần macOS 15 trở lên và chip Apple (M1 trở đi).
**[Tải TwentyRecap.dmg](https://github.com/tai9/twenty-recap/releases/latest/download/TwentyRecap.dmg)** (khoảng 75 MB).

**1. Mở file vừa tải, kéo Twenty Recap vào Applications.**

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/vi/install-mac-1-drag-dark.png">
  <img src="docs/images/vi/install-mac-1-drag-light.png" alt="Hình vẽ: biểu tượng Twenty Recap và mũi tên chỉ sang thư mục Applications" width="560">
</picture></p>

**2. Mở app trong Applications.** Lần đầu, macOS hỏi có muốn mở ứng dụng tải về từ internet không: bấm **Mở** (Open).

### Trên Windows

Cần Windows 10 (bản 2004 trở lên) hoặc Windows 11, 64-bit (x64).
**[Tải TwentyRecap-Setup.exe](https://github.com/tai9/twenty-recap/releases/latest/download/TwentyRecap-Setup.exe)**.

Trình duyệt và Windows đều có thể cảnh báo, vì bộ cài chưa được ký bằng chứng chỉ trả phí và chưa có nhiều người tải.

**1. Nếu Microsoft Edge chặn file, bấm … cạnh file rồi bấm Keep.** Ở khung hiện ra sau đó, bấm mũi tên cạnh **Delete** rồi bấm
**Keep anyway**. Trình duyệt khác cũng có lựa chọn tương tự. Sau đó mở file. Không cần quyền quản trị.

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/vi/install-windows-keep-anyway-dark.png">
  <img src="docs/images/vi/install-windows-keep-anyway-light.png" alt="Hình vẽ hai thông báo của Microsoft Edge. Ở thông báo đầu, khoanh đỏ nút … rồi Keep. Ở thông báo sau, khoanh đỏ mũi tên cạnh Delete rồi Keep anyway" width="560">
</picture></p>

**2. Nếu Windows hiện "Windows protected your PC", bấm More info rồi bấm Run anyway.** Sau đó làm theo trình cài đặt. Máy
dùng tiếng Việt sẽ hiện các dòng này bằng tiếng Việt.

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/vi/install-windows-run-anyway-dark.png">
  <img src="docs/images/vi/install-windows-run-anyway-light.png" alt="Hình vẽ thông báo Windows protected your PC: khoanh đỏ More info trước, rồi Run anyway" width="560">
</picture></p>

### Lần đầu dùng app

- **Trên Mac, cho phép ghi.** App sẽ chỉ chỗ bật. Bắt buộc phải có quyền **Bản ghi âm thanh hệ thống & màn hình** (Screen &
  System Audio Recording): bật lên, thoát hẳn app rồi mở lại. Quyền **Micrô** dùng để thu giọng của bạn.
- **Kết nối Claude.** Bấm **Cài và kết nối Claude**, rồi đăng nhập khi trình duyệt mở ra. Bạn cần tài khoản Claude có gói
  dùng được Claude Code. Không có thì vẫn ghi được video và có transcript.

<p><picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/vi/connect-claude-dark.png">
  <img src="docs/images/vi/connect-claude-light.png" alt="Khung trong app có nút Cài và kết nối Claude" width="560">
</picture></p>

- **Bấm Bắt đầu ghi.** Nên đeo tai nghe: khi đó mic chỉ thu tiếng bạn, lời hai bên được tách rõ.

## Cách hoạt động

| | Bước | Chạy ở đâu |
| --- | --- | --- |
| **1** | Màn hình, mic và tiếng máy được ghi thành video, kèm ảnh chụp mỗi khi hình thay đổi. | Máy của bạn |
| **2** | Lời nói thành transcript ngay trong lúc họp. | Máy của bạn |
| **3** | Claude đọc transcript và những ảnh nó cần, rồi viết biên bản. | Claude Code, tài khoản của bạn |
| **4** | Bạn đọc, hỏi, sửa và xuất file. | Claude Code, tài khoản của bạn |

Phần nhận dạng giọng nói dùng [tinyasr](https://github.com/dkaraush/tinyasr), gồm các model nhỏ chạy bằng CPU, không cần card đồ hoạ.
Biên bản và khung chat chạy qua [Claude Code](https://claude.com/claude-code) trên máy bạn, bằng tài khoản của bạn. Twenty
Recap không có máy chủ, không cần tạo tài khoản, không thu phí.

## Dữ liệu của bạn

**Hãy hỏi trước khi ghi.** Nhiều nơi yêu cầu mọi người trong cuộc họp đều đồng ý.

| Dữ liệu | Đi đâu |
| --- | --- |
| Video và âm thanh | Ở lại máy bạn. File bạn nhập chỉ được đọc; app giữ một bản chép riêng cùng cuộc họp. |
| Transcript | Làm trên máy bạn. Được gửi tới Anthropic khi Claude viết biên bản hoặc trả lời trong khung chat. |
| Ảnh màn hình | Chụp toàn bộ màn hình đang ghi, nên có thể dính cả thông báo hiện lên. Claude mở những ảnh nó cần, và ảnh đó được gửi tới Anthropic. |
| File ngôn ngữ | Tải từ GitHub khi bạn chọn lần đầu một thứ tiếng chưa có sẵn trong app. Không gửi đi thông tin gì về cuộc họp. |
| Kiểm tra bản mới | Sau khi mở ít giây, rồi khoảng mỗi ngày một lần, app hỏi GitHub xem có bản mới không. Không gửi gì về cuộc họp của bạn. Muốn tắt, hãy tắt **Tự động kiểm tra** trong Cài đặt. |
| Nhật ký lỗi | Ở lại máy bạn. Chỉ có mã lỗi, không có nội dung cuộc họp. |

- Khi bạn bấm dừng, hoặc khi nhập file xong, việc viết biên bản tự bắt đầu. Nếu chưa kết nối Claude thì không có gì về
  cuộc họp được gửi đi.
- App không thu thập số liệu sử dụng. Những gì Claude nhận được sẽ theo
  [điều khoản của Anthropic](https://www.anthropic.com/legal) cho gói bạn dùng.
- Mọi thứ nằm trong `~/Library/Application Support/com.twentylabs.recap/` trên Mac và `%APPDATA%\com.twentylabs.recap\`
  trên Windows. Claude Code cũng tự lưu lại từng cuộc trò chuyện trong `~/.claude/projects/`.
- Xoá một cuộc họp là chuyển thư mục của nó và phần Claude Code đã lưu vào Thùng rác. Bản chép trong thư mục bạn chọn vẫn
  còn.
- Video tự xoá sau 14 ngày, đổi được trong Cài đặt. Âm thanh đã nhập, bản chép trong thư mục của bạn và file gốc
  thì không bị xoá.

### Claude được làm gì

Lời người khác nói trong cuộc họp sẽ được đưa cho Claude đọc, vì vậy đừng coi đó là nội dung đáng tin.

- Khi **viết biên bản**, Claude chỉ được đọc và sửa file, không dùng được công cụ nào bạn đã nối. Mọi file khác ngoài biên
  bản đều được trả về như cũ.
- Trong **khung chat**, Claude làm được những gì Claude Code của bạn làm được. Bạn chọn mức nó được tự làm mà không cần hỏi.
  Mặc định, Claude tự sửa file của cuộc họp và hỏi trước với hầu hết việc khác; những gì bạn đã cho phép sẵn trong cài đặt
  Claude Code thì không hỏi lại. Hãy đọc kỹ trước khi cho phép.

Phát hiện lỗ hổng bảo mật? Hãy [báo riêng](https://github.com/tai9/twenty-recap/security/advisories/new), đừng mở issue
công khai.

## Hỏi đáp

<details>
<summary><b>Người khác có biết tôi đang ghi không?</b></summary><br>

Không. Không có bot vào phòng và app họp cũng không được báo. Vì vậy bạn nên tự nói với mọi người.
</details>

<details>
<summary><b>Transcript chính xác đến đâu?</b></summary><br>

Tác giả tinyasr công bố tỉ lệ sai từ khoảng 6 đến 7% với tiếng Việt và 7,8% với tiếng Anh trên các bộ dữ liệu công khai;
[các tiếng khác](https://dkaraush.github.io/tinyasr/benchmark.html) có tiếng tốt hơn, có tiếng kém hơn nhiều. Họp thật khó hơn, và tên riêng hay bị nghe nhầm. Claude sửa lại dựa vào ngữ cảnh và danh sách **Từ riêng** của bạn. Cần
chắc chắn thì xem lại video.
</details>

<details>
<summary><b>Họp tiếng Việt chen tiếng Anh thì sao?</b></summary><br>

Hãy chọn thứ tiếng được nói nhiều nhất. Mỗi lần ghi chỉ nhận dạng theo một ngôn ngữ, nên từ tiếng Anh chen vào hay bị nghe
nhầm.
</details>

<details>
<summary><b>Cập nhật thế nào?</b></summary><br>

Khi có bản mới, một thông báo hiện ở cuối danh sách cuộc họp. Bấm **Có gì mới** để xem thay đổi, bấm **Cập nhật và mở lại**
để cài. App không cài gì trước khi bạn bấm, và không bao giờ cài khi đang ghi. Bạn cũng có thể bấm **Kiểm tra bản mới**
trong Cài đặt. Các cuộc họp vẫn còn.

Bản 0.2.1 trở về trước không tự cập nhật được: hãy tải 0.3.0 và cài đè lên bản cũ, chỉ một lần này. Trên Mac, sau đó bạn
phải cấp lại quyền ghi.
</details>

<details>
<summary><b>Dùng AI khác được không?</b></summary><br>

Hiện chưa. Transcript và biên bản là file Markdown thường, bạn mang đi đâu cũng được.
</details>

<details>
<summary><b>App lỗi trên Windows, tôi cần gửi gì?</b></summary><br>

Mở một [issue](https://github.com/tai9/twenty-recap/issues) kèm file `%APPDATA%\com.twentylabs.recap\logs\app.log`. Nếu
không bắt đầu ghi được, gửi thêm `capture-last.log` trong cùng thư mục. Cả hai file đều không chứa nội dung cuộc họp.
</details>

## Tự build từ mã nguồn

Phần này dành cho lập trình viên. Cần [Rust](https://rustup.rs) và [pnpm](https://pnpm.io). Trên Mac cần thêm Xcode và
[uv](https://docs.astral.sh/uv/); trên Windows cần Visual Studio C++ build tools và Git Bash.

```sh
git clone https://github.com/tai9/twenty-recap && cd twenty-recap
pnpm install
scripts/build-mac.sh                  # trên Mac: TwentyRecap.dmg
pnpm models && pnpm tauri build       # trên Windows: bộ cài
```

File cho Mac nằm trong `src-tauri/target/release/bundle/dmg/`. Bạn không cần khoá nào: không có khoá của
người bảo trì thì file được ký ad-hoc, nên sau mỗi lần build macOS sẽ hỏi quyền lại. Cách ký và notarize bằng chứng chỉ của
bạn được ghi ở đầu script.

Muốn sửa app, hoặc chỉ sửa giao diện với dữ liệu mẫu, hãy xem [CONTRIBUTING.md](CONTRIBUTING.md) (tiếng Anh): các lệnh
khác, cấu trúc thư mục và những việc cần làm trước khi gửi pull request. Rất hoan nghênh issue và pull request.

## Ghi công và giấy phép

[MIT](LICENSE). Làm bằng [Tauri](https://tauri.app), [tinyasr](https://github.com/dkaraush/tinyasr) (Apache-2.0),
[Silero VAD](https://github.com/snakers4/silero-vad) (MIT) và [Archivo](https://github.com/Omnibus-Type/Archivo) (OFL).
[Giấy phép của mọi thành phần đi kèm](src-tauri/resources/licenses/THIRD_PARTY.txt).

Twenty Recap là dự án độc lập, không do Anthropic làm ra hay bảo trợ. Claude là nhãn hiệu của Anthropic.
