---
name: remotion-cuongit-video
description: >-
  Default 16:9 YouTube long-form tech-explainer video skill (1920x1080 @ 30fps) for Auto YouTube
  Studio, modeled on the Dark Engineering Whiteboard — Sentence-Synced Kinetic Micro-Scenes style
  (3–7s per micro-scene, 1–2 spoken sentences per slide). Covers flexible analytical Vietnamese
  tech-essay storytelling, exact matte-obsidian blueprint palette, phrase-synced Remotion
  choreography via slide_timings[] & subtitles[].startSecs, Clean Canvas (no bottom subtitle bar or
  header chrome), Be Vietnam Pro + JetBrains Mono typography, and SfxTrack.
---

# Remotion 16:9 Tech-Explainer Video Studio Skill (Sentence-Synced Kinetic Micro-Scenes)

Skill mặc định của **Auto YouTube Studio** cho video YouTube ngang **16:9 (`1920x1080 @ 30fps`)** tại `remotion-template/` (composition `AutoEpisodeVideo`), thiết kế theo phong cách **Dark Engineering Whiteboard — Sentence-Synced Kinetic Visual Storytelling**: **cắt cảnh nhanh 3–7 giây/micro-scene**, ít chữ — nhiều hình, **Clean Canvas tuyệt đối**, chuyển động Remotion bám sát từng câu chữ giọng đọc.

---

## 1. Hệ thống Thiết kế Visual (16:9 — 1920x1080 @ 30fps)

- **Độ phân giải & Mã hóa:** `1920x1080`, `30fps`, H.264 (`yuv420p`) + AAC (`+faststart`).
- **Nền Canvas (Matte Obsidian Blueprint):**
  - Màu nền chính: `#111318` (matte dark obsidian — **không** dùng radial glow neon sặc sỡ).
  - Lưới kỹ thuật mờ: đường kẻ `1px` màu `rgba(255, 255, 255, 0.038)` kích thước `64px × 64px` tạo cảm giác bảng vẽ kiến trúc vô tận (infinite engineering canvas), dịch chuyển chậm theo camera pan/zoom để khung hình luôn sống động.
- **Bảng màu Chuẩn (Semantic Engineering Palette):**
  - **Surface / Node Card:** `#1B1F26` / `#222730`, viền sắc nét `1.5px–2px` màu `#323946`, bo góc `16px–22px`.
  - **Chữ chính (Headings):** `#F8FAFC` / `#FFFFFF` (trắng thuần sắc nét, **không** dùng gradient cầu vồng).
  - **Chữ phụ (Body / Captions):** `#CBD5E1` và `#94A3B8`.
  - **Warm Amber (`#F5C04F`):** điểm nhấn chính, pill trạng thái, hạt dữ liệu chạy trên đường ống, khung highlight dòng code quan trọng, ô bộ nhớ đang active.
  - **Terracotta / Rust (`#D97757`):** thanh tiêu đề cổng/cơ chế, viền badge công nghệ, điểm nhấn chương.
  - **Coral Red (`#F06464`):** huy hiệu `VS` khi so sánh, viền terminal lỗi (`error[...]`), cảnh báo đánh đổi.
  - **Sage Green (`#84CC7A`):** biểu tượng xác nhận (checkmark), gợi ý sửa (`help:` / `++++`), kết luận đã kiểm chứng.
  - **Cool Slate-Blue (`#7EB6C9`):** đường nối node/connector, thanh chia cột so sánh.
- **Typography tiếng Việt (`Be Vietnam Pro` + `JetBrains Mono`):**
  - Nhúng qua `useVietnameseFont()` (`remotion-template/public/fonts/BeVietnamPro-*.ttf`).
  - Heading: `50px–60px`, `fontWeight: 900`, `color: #F8FAFC`, `letterSpacing: -0.02em`.
  - Body / Node label: `26px–30px`, `fontWeight: 600–700`, ngắn gọn để dễ đọc tức thì trong 3–7 giây.
  - Code / Terminal: `22px–24px` monospace (`JetBrains Mono`, `Cascadia Code`, `Consolas`), nền `#161920`, tô màu ngữ nghĩa (`error` đỏ san hô, `note` xanh lam, `help` xanh lá, khung hộp vàng `#F5C04F` nhấn dòng cốt lõi).
- **Quy tắc Clean Canvas (Khung hình Sạch Tuyệt đối):**
  - **KHÔNG render** thanh phụ đề (subtitle bar / captions) đè lên video — `subtitles[]` chỉ dùng làm mốc thời gian kích hoạt hiệu ứng motion graphics.
  - **KHÔNG render** thanh header, bộ đếm tập/slide (`EP 01 · 05/06`), đồng hồ thời gian, watermark tên kênh hay nhãn kicker metadata thừa.
  - **Chỉ giữ duy nhất** thanh tiến trình mỏng **`2px`** sát mép dưới cùng — nhường 100% khung hình `1920x1080` cho sơ đồ kiến trúc, biểu đồ và chuyển động kể chuyện.

---

## 2. Mạch Kể chuyện Tự nhiên & Nhịp độ Micro-Scene (`3–7 giây/scene`)

Giọng điệu **điềm tĩnh, sắc sảo, phân tích sâu, giàu ẩn dụ đời thường**, linh hoạt theo 5 giai đoạn tự nhiên (không gò bó cứng nhắc 8 nhịp dài lê thê):

1. **Hook:** Mở bằng hiện tượng thực tế hoặc câu hỏi nghịch lý gây tò mò ngay trong 5–10 giây đầu.
2. **Vấn đề:** Chỉ ra điểm nghẽn, xung đột hoặc bài toán đánh đổi (`VS`) khi hệ thống vận hành thực tế.
3. **Cơ chế lõi:** Giải thích nguyên lý/mô hình tư duy cốt lõi bằng sơ đồ kiến trúc node & luồng dữ liệu chuyển động.
4. **Minh họa trực quan:** Chứng minh bằng số liệu định lượng (`70%`, `2/3 RAM`, `10x`, `0ms`), biểu đồ so sánh hoặc `code_snippet` / terminal ngắn gọn tô sáng đúng dòng mấu chốt.
5. **Đánh đổi & Đúc kết:** Nhìn thẳng vào cái giá phải trả, giới hạn vùng tối ưu và đúc kết 1–2 tư duy cốt lõi đắt giá cho người xem.

### Quy chuẩn Viết Micro-Scene & Lời thoại cho Gemini
- **Tốc độ chuyển cảnh nhanh & liên tục (`3–7 giây/scene`, ~10–14 micro-scenes/phút):**
  - **Video 3–5 phút:** **30–55 micro-scenes** (không còn 10–15 slide tĩnh kéo dài 15–25s).
  - **Video 10–15 phút:** **80–140 micro-scenes**.
- **`slides[i].narration` (Bắt buộc):** đúng **1–2 câu nói ngắn (`15–35 từ`)** tiếng Việt tự nhiên khớp 1:1 với nội dung hiển thị trên micro-scene đó; Plain TTS tuyệt đối không chèn ký tự markdown (`**`, `#`, `` ` ``) hay chỉ dẫn sân khấu. Tổng lời thoại ghép từ tất cả micro-scene đạt ~140–155 từ/phút khớp `target_duration_mins`.
- **`heading`:** thật ngắn gọn, sắc nét (≤ 48 ký tự), không thêm số thứ tự thừa kiểu `Slide 1:`.
- **`bullets`:** 2–4 nhãn trực quan cực gọn (**≤ 6 từ/bullet**), đóng vai trò nhãn sơ đồ/node/metric/từ khóa kinetic (ví dụ: `Cache Miss`, `Write-Ahead Log`, `Latency -68%`, `Zero-Copy`).
- **`code_snippet`:** dùng cho các micro-scene kỹ thuật cần chứng minh trực quan (4–8 dòng gọn gàng, không tràn khung 16:9).

---

## 3. Quy tắc Lập trình Remotion — Phrase-Synced Choreography (`remotion-template/src/AutoEpisodeVideo/`)

1. **Cắt Cảnh 1:1 theo `slide_timings[i]`:**
   - Mỗi `<Sequence>` tương ứng chính xác 1:1 với `slide_timings[i]` (`startSecs` → `endSecs`, 3–7 giây/micro-scene) của `slides[i]`.
2. **Chuyển động Bám sát Từng Câu chữ (`subtitles[].startSecs`):**
   - Dùng `subtitles[].startSecs` và `slide_timings[]` làm **mốc kích hoạt chuyển động (timing/choreography cues)** — **không** render thanh phụ đề dưới đáy.
   - Đúng frame mà một câu/từ khóa được đọc (`frame >= Math.round(cue.startSecs * fps)`), bật ngay nhịp visual tương ứng: node sơ đồ nảy vào bằng `spring`, mũi tên SVG vẽ dần bằng `strokeDashoffset`, số liệu count-up, từ khóa kinetic typography, highlight dòng code đang nói tới, chuyển trạng thái biểu đồ so sánh hoặc dịch chuyển camera pan/zoom.
3. **Không Frame Chết (Zero Static Screens > 2–3s):**
   - Tuyệt đối không để màn hình đứng yên quá 2–3 giây.
   - Spring entrance: `spring({ frame, fps, config: { damping: 20, stiffness: 115, mass: 0.85 } })`.
   - Mọi `interpolate(...)` bắt buộc có `extrapolateLeft: "clamp", extrapolateRight: "clamp"`.
   - Luôn có chuyển động nền tinh tế (blueprint grid drift, data-packet dots chạy dọc đường nối, smooth camera pan/zoom).
   - Không lặp lại cùng một bố cục trực quan ở 2 micro-scene liên tiếp.
4. **Âm thanh (`SfxTrack` — `-18dB` đến `-22dB`):**
   - `mallet`: chuyển micro-scene chính
   - `pop` / `tick`: từng node / mục / hộp highlight xuất hiện đúng câu đọc
   - `ding`: nhấn số liệu hoặc thẻ xác nhận
   - `chime`: micro-scene kết thúc (Outro)

---

## 4. Render tự động từ Auto YouTube Studio (`AutoEpisodeVideo`)

Composition `AutoEpisodeVideo` trong `remotion-template/src/Root.tsx` nhận JSON props từ `src/services/video.rs`:

```json
{
  "channelName": "AUTO YOUTUBE STUDIO",
  "episodeIndex": 1,
  "title": "Vì Sao Phần Mềm Nào Bây Giờ Cũng Viết Lại Bằng Rust?",
  "description": "Phân tích kiến trúc và làn sóng Rust trong kỷ nguyên AI",
  "audioPath": "audio/AutoEpisode/ep_01.wav",
  "durationInSecs": 180.5,
  "narrationScript": "Lời thoại đầy đủ...",
  "slideTimings": [
    { "startSecs": 0.0, "endSecs": 4.8 }
  ],
  "subtitles": [
    { "startSecs": 0.0, "endSecs": 2.4, "text": "Cứ vài tuần lại có một công cụ quen thuộc" },
    { "startSecs": 2.4, "endSecs": 4.8, "text": "được thông báo viết lại hoàn toàn bằng Rust." }
  ],
  "slides": [
    {
      "heading": "Làn sóng viết lại bằng Rust",
      "bullets": [
        "Python: Ruff & uv 100x",
        "JS: SWC & Biome",
        "OS: Linux & Windows"
      ],
      "codeSnippet": null,
      "narration": "Cứ vài tuần lại có một công cụ quen thuộc được thông báo viết lại hoàn toàn bằng Rust."
    }
  ]
}
```

Lệnh render:
```powershell
Set-Location remotion-template
npx remotion render AutoEpisodeVideo ../output/plan_id/ep_01.mp4 --props=../output/plan_id/.tmp_ep_01/remotion_props.json --codec=h264 --pixel-format=yuv420p --audio-codec=aac --overwrite
```
