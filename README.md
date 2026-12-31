# Moxni 0.6.0 • Windows x64

Thanh lệnh tiếng Việt viết bằng Rust 2024. Chạy `dist/Moxni.exe` cho tính năng Windows. AI cần bộ tệp riêng trên máy. Sau khi cài, cả hai chế độ chạy ngoại tuyến, không cần tài khoản hoặc API trả phí.

## Giao việc cho Agent

Nhấn **Alt + Space**, nhập yêu cầu rồi nhấn **Enter**. Agent dùng Qwen trên máy, kể cả khi mở ứng dụng. Để yên chuột khi Agent thao tác. **Esc** dừng các bước tiếp theo. Windows hoặc Excel có thể hoàn tất thao tác đã nhận.

- Thử `mở Excel, tạo bảng lớp 23CNTT2 gồm STT, MSSV, Họ tên` với Excel desktop.
- Thử `agent nhập "Xin chào" vào "Tên" rồi bật "Ghi nhớ"` trên biểu mẫu có nhãn tương ứng. Dùng `agent list` để xem nhãn.
- Dùng tiền tố `agent` nếu câu lệnh bị hiểu là câu hỏi. Dùng `ai` khi chỉ muốn hỏi cách làm.

### Bảng Excel

Moxni tạo workbook mới, đặt tên sheet theo lớp và dùng COM để ghi cả vùng từ A1. Với ví dụ trên, Excel Table `Moxni_23CNTT2` có tiêu đề tại `A1:C1` và một dòng trống để nhập sinh viên. Moxni đọc lại `Range.Value2` và hàng tiêu đề của Table trước khi báo kết quả. Bạn chọn nơi lưu trong Excel. Phiên thông thường không tự lưu hoặc sửa tệp đang mở.

Giai đoạn này hỗ trợ mẫu `tạo bảng lớp <tên> gồm <cột>, <cột>` với tối đa 26 cột. Có thể thêm hàng bằng dấu chấm phẩy và phân cách các ô bằng dấu phẩy. Khi thiếu thông tin, Agent hỏi lại và dừng. Gửi lại yêu cầu đầy đủ để bắt đầu phiên mới.

## Thanh Moxni

![Pet Moxni](docs/pet.png)

Khi mở ứng dụng, bông hoa hiện ở giữa mép trên màn hình đang chứa chuột. Pet ở giữa giữ nguyên hướng, tám cánh xoay một vòng trong 16 giây và quầng sáng thay đổi nhịp nhàng. Nhấp pet hoặc nhấn **Alt + Space** để mở thanh lệnh. Nhấp phải pet để mở menu. Moxni không bật micro khi khởi động.

![Thanh nhập](docs/island.png)

Nhấp avatar bên trái để về bông hoa, hoặc mũi tên bên phải để mở và thu danh sách. Gõ lệnh sẽ mở kết quả. Nhấp micro hoặc nhấn F6 để nói một câu. Sóng âm thay avatar khi đang nghe.

Chuyển ứng dụng sẽ thu bảng về bông hoa, riêng Live giữ thanh điều khiển trên màn hình. Esc đóng kết quả hoặc thu danh sách và xóa lệnh. Esc ở thanh nhập trở về bông hoa. Hiệu ứng xoay và nhịp sáng tôn trọng cài đặt chuyển động của Windows.

Logo gốc nằm tại `assets/moxni.png`. Nếu thay logo, chạy `./scripts/pack-pet.ps1` trước khi build để tạo lại bản PNG 64 px nhúng trong EXE.

## Moxni Live

![Thanh lệnh Moxni](docs/home.png)

1. Mở thanh lệnh từ pet, nhấn **F9**, nhấp **Live** hoặc gõ `live`. Màn hình lựa chọn chưa bắt đầu thu.
2. Chọn **Mic + màn hình** bằng chuột hoặc Enter để nói tiếng Việt. Chọn **Chỉ màn hình** để hỏi bằng bàn phím. Cả hai dùng bộ AI cục bộ. Trên máy mới, cài bằng `./scripts/setup-ai.ps1` và thêm `./scripts/setup-voice.ps1` nếu dùng micro.
3. Mở ứng dụng cần xem và hỏi “Thông báo này có nghĩa gì?”. Khi giao diện thay đổi, hỏi tiếp “Bây giờ tôi bấm đâu?”. Nhấp mũi tên để xem trạng thái hoặc thu bảng. Phiên vẫn xem toàn bộ màn hình chứa tâm bảng lúc bắt đầu, kể cả khi chuyển sang ứng dụng khác. Dừng rồi mở lại để đổi màn hình.
4. **F6** khi đang ở bảng hoặc **Ctrl + Shift + Space** nếu phím tắt khả dụng sẽ bật hay tắt micro. Tắt mic vẫn tiếp tục lấy ảnh. **Esc** giữ tác dụng trên toàn hệ thống trong phiên. Nhấn Esc, nút **Dừng**, ẩn bảng hoặc nói “dừng phiên” để kết thúc. Phiên tự dừng sau 10 phút.

![Chọn chế độ Live](docs/live.png)

Whisper xử lý từng câu sau khoảng 0,6 giây im lặng. Nói mỗi câu dưới 15 giây. Bắt đầu câu mới sẽ ngắt câu trả lời trước. Tiếng ồn có thể gây ngắt nhầm. Khi không nghe rõ, Moxni đề nghị hỏi lại. Câu trả lời hiện dần bằng chữ. Trong Live, yêu cầu hành động đi qua Agent. Micro tạm tắt, bảng ẩn khi thao tác và hiện lại sau đó. Nhấn F6 để nghe tiếp. Esc dừng cả Agent và Live.

Moxni chờ khoảng 320 ms trước lượt đầu, sau đó khoảng 180 ms giữa các lần lấy ảnh, giữ khung mới nhất trong RAM và bỏ qua ảnh đã cũ từ 950 ms. Mỗi câu hỏi dùng một ảnh tại lúc gửi hoặc khi phát hiện hết câu, cùng tối đa hai lượt văn bản gần nhất. Khi cần AI chọn phần tử trong Live, mô hình nhận ảnh mới và các lựa chọn từ Windows UI Automation. Moxni không chạy suy luận ở mỗi khung hình. Bảng được yêu cầu loại khỏi ảnh qua Windows. Đóng nội dung nhạy cảm trên màn hình trước khi bắt đầu. Ứng dụng không ghi phiên ra tệp. Model có thể vẫn ở trong VRAM sau khi dừng, dùng menu khay để giải phóng ngay.

## Điều khiển bằng giọng nói tiếng Việt ngoài phiên Live

Nhấn **Ctrl + Shift + Space** để mở thanh lệnh và bắt đầu nghe. Nếu phím tắt bị chiếm, mở Moxni rồi nhấn **F6** hoặc nhấp **biểu tượng micro**. Bạn cũng có thể dùng menu khay hệ thống. Khi thanh lệnh hiện “Đang nghe”, nói một câu rồi ngừng khoảng một giây. F6 hoặc Enter kết thúc thu sớm. Esc, đổi cửa sổ, ẩn bảng hoặc sửa nội dung ô nhập sẽ hủy phiên.

| Câu nói mẫu | Hành vi khi nhận diện đủ rõ |
|---|---|
| Mở máy tính | Mở Calculator |
| Mở cài đặt âm thanh | Mở trang cài đặt âm thanh |
| Hỏi trí tuệ nhân tạo là gì | Gửi câu hỏi văn bản cho Qwen local |
| Xem màn hình, lỗi này là gì | Điền lệnh Vision, cần Enter trước khi chụp |
| Nhập xin chào Việt Nam | Nhập vào một ô trống duy nhất của cửa sổ trước |
| Bật ghi nhớ | Bật hộp kiểm mang nhãn Ghi nhớ |

Agent tự chạy khi nhận lệnh. Nếu điểm nhận diện thấp hoặc không có lệnh phù hợp, hãy kiểm tra và sửa nội dung hiển thị trước khi nhấn Enter. Có thể nghe sai khi câu quá ngắn, có tiếng ồn hoặc giọng địa phương. Điểm token chỉ là tín hiệu tham khảo. Không đọc mật khẩu hoặc nội dung bí mật.

Mỗi lần kích hoạt thu tối đa 15 giây qua thiết bị mặc định của Windows, tự dừng khi im lặng khoảng 0,9 giây hoặc không thấy giọng nói trong 5 giây. Không có chế độ nghe nền. Bộ phát hiện khoảng lặng dùng năng lượng âm thanh. Nếu thu không được, kiểm tra micro mặc định và quyền truy cập micro cho ứng dụng desktop. Moxni truyền âm thanh mono 16 kHz trực tiếp qua pipe trong RAM, không tạo tệp ghi âm. Whisper chạy trên CPU khi cần rồi thoát sau mỗi câu, không giữ VRAM.

Trên máy mới, chạy `./scripts/setup-voice.ps1` bằng PowerShell 7 để cài [whisper.cpp b5907](https://github.com/ggml-org/whisper.cpp/releases/tag/b5907) cùng [Whisper Small đa ngôn ngữ Q5_1](https://huggingface.co/ggerganov/whisper.cpp) vào `%LOCALAPPDATA%\Moxni\voice`. Script kiểm tra SHA-256 trước khi dùng. Agent, Vision và hỏi đáp cần bộ AI bên dưới.

## Cách Agent làm việc

Mỗi lượt, Rust quan sát cửa sổ bằng UI Automation hoặc đọc workbook qua COM. Qwen chọn đúng một JSON trong tập hành động hợp lệ do GBNF giới hạn. Rust kiểm tra lại lựa chọn, thực thi, đọc kết quả và cập nhật quan sát. Giới hạn 16 lượt, kiểm tra thời hạn 180 giây ở đầu mỗi lượt.

- `open_app` chờ tối đa 10 giây để nhận diện cửa sổ Windows. Excel có đường mở riêng qua COM.
- `click` dùng ID hiện tại. Con trỏ di chuyển khoảng 380 ms, kèm nhãn và vòng sáng khi bấm. `type` dùng nội dung người dùng cung cấp.
- `hotkey` hỗ trợ Ctrl+F, Tab, Enter, Alt+Tab, Ctrl+S và Delete. `scroll` cuộn theo hướng yêu cầu. `wait` chờ 500 ms.
- `excel_write` ghi vùng và tạo Table. `done` yêu cầu kiểm chứng của Rust. `ask_user` trả câu hỏi khi thiếu thông tin.

Agent xem chữ trên màn hình là dữ liệu. Nhãn trùng, mục bị che hoặc không có thông tin UI Automation có thể khiến Agent dừng. Thay đổi tiêu đề, nhãn hoặc focus chỉ cho thấy giao diện đã phản hồi. Hãy kiểm tra kết quả cuối trong ứng dụng.

Moxni yêu cầu xác nhận khi nhận diện thao tác xóa, gửi, ghi đè hoặc thanh toán. Việc nhận diện dựa một phần vào từ khóa, có thể bỏ sót nút có tên khác. Tránh giao tác vụ nhạy cảm khi chưa kiểm tra hành vi trong ứng dụng cụ thể.

Nhật ký từng lượt nằm ở `%LOCALAPPDATA%\Moxni\logs\agent-*.jsonl`. Nội dung nhập được ẩn trong hành động `type`. Log vẫn có thể chứa tên cửa sổ, tên bảng và tiêu đề cột. Kiểm tra trước khi chia sẻ.

## Hỏi AI

| Cách gọi | Dữ liệu được xử lý trên máy |
|---|---|
| `ai Phím tắt đổi tên tệp trong Windows là gì?` | Chỉ câu hỏi |
| `vision Hộp thoại này đang báo lỗi gì?` | Câu hỏi và một ảnh màn hình chứa chuột sau khi ẩn thanh lệnh |
| `inspect` → trỏ chuột → F7 | Vùng đang đánh dấu và nhãn UI Automation của phần tử |

Nhấn Enter để gửi. Gõ riêng `ai` hay `vision` sẽ mở gợi ý, không chụp ảnh. Câu trả lời hiện dần, có thể cuộn và chọn chữ. Mỗi câu hỏi độc lập. Esc khi đang xử lý sẽ hủy và dừng tiến trình AI. Khi đã có câu trả lời, Esc đóng kết quả. Sửa câu hỏi trong khi chờ cũng hủy yêu cầu. Nhấp ra ngoài sẽ thu gọn bảng. Dùng menu khay → **Dừng AI và giải phóng VRAM** để dỡ ngay model.

F7 chỉ khả dụng khi đăng ký được phím và có khung hợp lệ. Nếu tên, vị trí hay tiến trình thay đổi trong khi xác minh, Moxni hủy thao tác. Không hỏi AI về vùng có thông tin riêng tư. Ảnh toàn màn hình không tự che mật khẩu và có thể chứa thông báo. Moxni không ghi ảnh vào tệp hoặc clipboard khi dùng Vision. Chữ nhỏ, ảnh mờ hay vùng quá hẹp có thể cho kết quả sai. Trong chế độ hỏi đáp, AI chỉ trả lời, không tự nhấn nút hoặc thực thi lệnh.

## Cài thêm AI trên máy khác

Thoát Moxni và chạy `./scripts/setup-ai.ps1` trong PowerShell 7. Cần kết nối mạng khi tải và khoảng 6 GB trống trên ổ chứa `%LOCALAPPDATA%`. Script xác minh SHA-256, đặt model và các thư viện cần thiết tại `%LOCALAPPDATA%\Moxni\ai` rồi kiểm tra thiết bị CUDA. Chạy lại nếu tải dở. Không cài driver hoặc CUDA Toolkit. Bản này yêu cầu GPU NVIDIA hoạt động được với các thư viện CUDA 12.4 của gói, không tự gửi câu hỏi sang dịch vụ khác khi GPU lỗi.

| Thành phần | Cấu hình |
|---|---|
| [Qwen3-VL 2B Instruct](https://huggingface.co/ggml-org/Qwen3-VL-2B-Instruct-GGUF) | GGUF Q8_0 và mmproj Q8_0 |
| [llama.cpp b13852](https://github.com/ggml-org/llama.cpp/releases/tag/b13852) | llama-server Windows x64, CUDA0, Flash Attention, một yêu cầu mỗi lần |
| Bộ nhớ | Ngữ cảnh 4096 token, batch 512, microbatch 256, tự ngủ sau 120 giây |
| Vision | GDI thu nhỏ cạnh dài tối đa 1440 px, giữ tỉ lệ, giới hạn 1024 token ảnh |
| Đầu ra | Tối đa 384 token, nhiệt độ 0,1, không lưu hội thoại lâu dài |

Moxni khởi chạy llama-server ẩn theo yêu cầu, kết nối qua địa chỉ loopback 127.0.0.1 ở cổng động với khóa phiên ngẫu nhiên. Không mở giao diện web. Tiến trình được quản lý bởi Windows Job Object. Moxni không cài dịch vụ nền. Thoát ứng dụng để kết thúc tiến trình. Khi chuyển máy cần cài riêng các tệp AI, không chỉ sao chép EXE.

## Sử dụng

- Mở Moxni để hiện thanh lệnh. Nhấn Alt + Space để ẩn hoặc hiện. Nếu tổ hợp này đã được đăng ký, thử Ctrl + Alt + Space. Thanh tiêu đề hiển thị phím đang dùng. Luôn có thể nhấp biểu tượng M trong khay hệ thống.
- Gõ `mở ghi chú`, `may tinh`, `wifi` hoặc `task manager`. Xem kỹ mục đang chọn, dùng ↑ ↓ để chuyển, Enter hoặc nhấp chuột để mở. Khi ô tìm kiếm trống, Enter mở Máy tính.
- Esc khi đã thu gọn để về bông hoa. Alt + F4 hoặc chuột phải biểu tượng khay → Thoát để đóng. Alt + Space sẽ thay thế phím mở menu cửa sổ Windows trong khi Moxni giữ tổ hợp này.
- Cài đặt chỉ mở trang tương ứng. Chụp màn hình gọi công cụ chọn vùng của Windows. 
- Ngoài danh mục, lệnh mở có thể dùng lối tắt trong Start Menu. Tìm kiếm có hỗ trợ chuỗi con. Ứng dụng tùy chọn hoặc liên kết Settings có thể không có trên một số phiên bản Windows.

## Kiểm tra và chụp ảnh

1. Gõ **inspect** hoặc **kiểm tra phần tử** rồi nhấn Enter. Có thể chọn cùng lệnh từ menu chuột phải ở khay hệ thống.
2. Dừng chuột trên phần tử để xem khung, loại, tên và kích thước pixel. Khung không chặn chuột. Phiên tự kết thúc sau 60 giây. Esc hủy. Nếu F8 hoặc Esc đã bị chiếm, Moxni không bắt đầu phiên.
3. Nhấn **F8** khi thấy khung, giữ yên chuột trong lúc kiểm tra lại. Moxni đóng khung và chép ảnh vùng hiển thị vào clipboard. Dán bằng Ctrl + V. Đổi vị trí chuột, tên, tiến trình, loại hoặc tọa độ có thể khiến thao tác bị hủy. Trường được UI Automation đánh dấu mật khẩu bị chặn trong chế độ này.
4. Để chụp cả màn hình chứa chuột, chọn **sao chép màn hình** (capture). Để khoanh vùng bằng tay, chọn **chụp màn hình** (snip) để mở công cụ Windows.

Ảnh chép vào clipboard thay thế nội dung hiện tại. Moxni không tự lưu tệp, không gửi dữ liệu lên mạng. Windows có thể lưu lịch sử hoặc đồng bộ clipboard theo cài đặt của bạn. Chụp toàn màn hình hoặc vùng chứa nhiều phần tử có thể bao gồm thông tin riêng tư. Kiểm tra nội dung trước khi dán.

UI Automation phụ thuộc vào thông tin ứng dụng cung cấp. Canvas, ứng dụng chạy quyền cao hoặc nội dung được bảo vệ có thể thiếu nhãn, chỉ hiện khung lớn hoặc cho ảnh đen. Ảnh lấy các pixel đang hiển thị, bao gồm cửa sổ che phía trên, giới hạn trong màn hình chứa chuột và tối đa 40 triệu pixel. Không quay video nền.

## Phát triển

Dùng Rust stable x64 MSVC có hỗ trợ edition 2024 và Windows SDK. Chạy từ thư mục gốc trong PowerShell.

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace --locked
cargo test -p moxni -- --ignored --skip cuda_text_and_image --skip agent:: --skip voice:: --test-threads=1
cargo build --profile compact --locked
./scripts/smoke.ps1
New-Item -ItemType Directory -Force dist
Copy-Item target/compact/moxni.exe dist/Moxni.exe
```

Các bài test desktop yêu cầu phiên Windows tương tác, tạo nút mẫu và kiểm tra bitmap trong RAM, không ghi clipboard. Đóng Moxni trước khi chạy kiểm thử giao diện. Script chỉ gửi thông điệp đến cửa sổ của tiến trình vừa tạo. VisibleMs đo thời gian từ trước Start-Process tới khi Windows báo cửa sổ visible, gồm chi phí PowerShell và lấy mẫu. Đây không phải phép đo khung hình đầu tiên. PetCpuMs đo thời gian CPU tích lũy trong hai giây khi bông hoa hiện. Để so sánh, chạy `cargo build --release` rồi `./scripts/smoke.ps1 release`.

Sau khi cài AI, chạy `cargo test -p moxni cuda_text_and_image -- --ignored --nocapture` để kiểm tra văn bản và ảnh tạo trong RAM. Chạy `./scripts/smoke.ps1 -WithAI` để kiểm tra gửi câu hỏi tiếng Việt và hủy yêu cầu trong giao diện.

Chạy `./scripts/agent-smoke.ps1 -Live` để kiểm tra luồng Live với cửa sổ mẫu, gồm nhập tiếng Việt, bật hộp kiểm và quay lại Live. Bài này di chuyển chuột thật và lấy ảnh trong RAM. Không mở mic. Để yên máy trong khi chạy.

Hai bài kiểm thử `cargo test -p moxni agent::tests::form -- --ignored` và `./scripts/agent-smoke.ps1` sử dụng **chuột và bàn phím thật** trên cửa sổ mẫu. Để yên máy trong lúc chạy. Dùng `./scripts/agent-smoke.ps1 -RiskTest` để thử nút Gửi giả và hủy bằng Esc.

Chạy `./scripts/smoke.ps1 -WithExcel` với bản compact để gửi câu mẫu qua ô nhập. Bài thử mở workbook thật và để lại trong Excel. Để kiểm tra lưu và đọc lại, đặt `MOXNI_EXCEL_TEST_PATH` thành đường dẫn tuyệt đối đến tệp .xlsx chưa tồn tại rồi chạy `cargo test -p moxni excel_roundtrip -- --ignored --nocapture`.

`cargo test -p moxni device_support -- --ignored` chỉ kiểm tra khả năng hỗ trợ định dạng âm thanh bằng WAVE_FORMAT_QUERY. Bài thử `cargo test -p moxni voice::tests::vietnamese -- --ignored --nocapture` dùng biến môi trường `MOXNI_VOICE_TEST` trỏ đến thư mục chứa 8 mẫu WAV PCM 16-bit mono 16 kHz với header 44 byte, từ cmd0.wav đến cmd7.wav. Thứ tự câu thử là “Mở máy tính”, “Mở ghi chú”, “Mở cài đặt âm thanh”, “Hỏi trí tuệ nhân tạo là gì”, “Nhập xin chào Việt Nam”, “Xem màn hình tôi đang mở ứng dụng gì”, “Bật ghi nhớ”, “Mở cài đặt”. Bài thử không kích hoạt micro và không thực thi các lệnh.

## Phạm vi

Chạy `./scripts/smoke.ps1 -WithLive` để thử F9, khởi động chia sẻ màn hình, kiểm tra cờ loại trừ chụp ảnh và dừng phiên. Bài thử này lấy ảnh trong RAM, không mở micro hay gửi ảnh cho AI. Bài `cargo test -p moxni live_voice_and_screen -- --ignored --nocapture` cần mẫu cmd5.wav ở thư mục MOXNI_VOICE_TEST và cả hai bộ model. Bài thử kết hợp tách câu, Whisper và nhận diện tên ứng dụng trên ảnh tạo trong RAM.

- `live.rs` quản lý phiên, thời hạn, ảnh mới, tắt micro, lịch sử và loại kết quả cũ. `view.rs` vẽ bảng bo góc và sóng âm bằng GDI/GDI+ có sẵn trên Windows.

- `crates/core` chứa danh mục đích, chuẩn hóa tiếng Việt và xếp hạng. Không phụ thuộc Win32.
- `crates/app` dùng windows-sys, vòng lặp thông điệp Win32, ô Edit gốc, GDI vẽ khi có WM_PAINT và ShellExecuteExW mở đích. Tọa độ dùng Per Monitor V2, kích thước chữ theo DPI hệ thống.
- `inspect.rs` chỉ khởi tạo COM MTA khi bật kiểm tra. Tối đa một truy vấn UIA đang chạy trong mỗi phiên. Kiểm tra vị trí mỗi 50 ms, truy vấn lại sau 250 ms nếu chuột đứng yên.
- `overlay.rs` dùng hai cửa sổ không lấy focus. `capture.rs` dùng GDI BitBlt theo yêu cầu sau khi đồng bộ DWM.
- `ai.rs` quản lý giao diện và hủy yêu cầu, `engine.rs` quản lý llama.cpp và luồng phản hồi, `vision.rs` tạo ảnh trong RAM.
- `agent/driver.rs` điều phối vòng lặp, GBNF và log. `agent/plan.rs` giới hạn hành động, `agent/desktop.rs` đọc UI Automation, `agent/pointer.rs` vẽ con trỏ và `agent/excel.rs` quản lý COM.
- `voice/audio.rs` quản lý WinMM, `voice/mod.rs` chạy Whisper và kiểm soát vòng đời phiên, `crates/core/src/voice.rs` chuyển lời nói thành lệnh.




