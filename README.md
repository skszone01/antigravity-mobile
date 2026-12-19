# Antigravity Mobile (Rust + iOS PWA)

แอปเสริมสำหรับใช้งาน Google Antigravity บน iPhone (iOS) ที่เขียนแบ็กเอนด์ด้วย **Rust (`axum` + `tokio` + `image`)** และคอมไพล์เป็นไฟล์ `.exe` ตัวเดียว (ฝังหน้าเว็บ PWA ทั้งหมดไว้ในตัว) ออกแบบมาเพื่อแก้ปัญหา Antigravity Remote บนเว็บผ่าน iOS ทั้ง 3 ข้อ:

1. **ไม่โหลดข้อความเก่าวนลูปไม่หยุด** — เปลี่ยนเป็นปุ่มกดทีละขั้น (`โหลดข้อความเก่าเพิ่ม (N จากเหลือ M)`) พร้อมล็อกกันกดซ้ำและคืนตำแหน่ง `scrollTop` แบบแม่นยำ (ปิด `overflow-anchor`) ทำให้ไม่เด้งและไม่วนโหลดซ้ำ
2. **ดูรูปได้ครบเหมือนบน PC** — ดึงรูปจากทั้ง `media[]` (แก้ path `file:///C:/Users/...%20...` และชื่อไฟล์ภาษาไทย), Markdown, HTML `<img>`, Artifact ในโฟลเดอร์แชท และไฟล์ `.bmp/.tif/.svg/.gif` โดยเซิร์ฟเวอร์ Rust แปลง/ปรับขนาดและหมุน EXIF ให้อัตโนมัติ พร้อมเช็กสิทธิ์ path อย่างปลอดภัย
3. **ซูมรูปแรง ๆ แล้วไม่รีเฟรชหน้าเว็บ** — ตัวดูรูป Lightbox แยก Touch Gesture ออกจาก Safari ด้วย `touch-action: none` และ `preventDefault()` ซูมด้วย 2 นิ้วได้ `1×–8×` / แตะสองครั้ง / เลื่อนซ้ายขวาเปลี่ยนรูป / ปัดลงเพื่อปิด พร้อมโหมด **ปรับแต่ง iOS** (ไม่เกิน `1800px` เพื่อลด RAM ไม่ให้ WebKit Crash) และปุ่ม **HD** สำหรับโหลดต้นฉบับเมื่อต้องการ

> **หมายเหตุสำคัญเรื่องการใช้งาน API อย่างเป็นทางการ:** แอปนี้ใช้เฉพาะเส้นทางที่มีเอกสารรองรับอย่างเป็นทางการ ได้แก่ ไฟล์ transcript/artifact ใน `~/.gemini/antigravity/brain/` และคำสั่ง `agy.exe` (`--input-format stream-json --output-format stream-json`, `--conversation <id>`, `models`) เท่านั้น

## ติดตั้งเป็นแอป Native บน iPhone (`.ipa`) + อัปเดตแพทช์ผ่าน GitHub

โปรเจกต์นี้มีทั้ง:
- **Native SwiftUI iOS App** (`ios/`) — สร้างด้วย XcodeGen (`project.yml`) และคอมไพล์เป็น `AntigravityMobile.ipa` อัตโนมัติผ่าน **GitHub Actions (`macos-latest`)** โดยไม่ต้องมีเครื่อง Mac จริง
- **SideStore / AltStore Source** (`altstore-source.json`) — เพิ่ม URL นี้ลงใน SideStore หรือ AltStore บน iPhone เพื่ออัปเดตแพทช์ได้ใน 1 แตะทุกครั้งที่ปล่อยแท็กใหม่ (เช่น `v0.1.1`)
- **PWA** — ยังเปิดผ่าน Safari -> Add to Home Screen ได้เหมือนเดิม

### วิธีติดตั้ง `.ipa` บน iPhone
> หน้าติดตั้งสำหรับ iPhone (วิธีฟรีทั้งหมด: PWA / SideStore / TrollStore / Sideloadly):
> **https://skszone01.github.io/antigravity-mobile/**
>
> *ติดตั้งจากเว็บแบบ OTA (`itms-services://`) แล้วกด Trust ต้องมีบัญชี Apple Developer แบบชำระเงิน ($99–$299/ปี) — บัญชีฟรีใช้ได้เฉพาะ SideStore/AltStore/Sideloadly (รีเฟรชทุก 7 วัน) และ IPA ปัจจุบันเป็น unsigned*

1. เพิ่ม Source URL นี้ใน **SideStore** หรือ **AltStore**:
   `https://raw.githubusercontent.com/skszone01/antigravity-mobile/main/altstore-source.json`
2. หรือดาวน์โหลด `AntigravityMobile.ipa` จาก **GitHub Releases** ไปติดตั้งผ่าน **Sideloadly** / **TrollStore**
3. เปิดแอป **AG Remote** กรอก URL เซิร์ฟเวอร์ (เช่น `http://192.168.1.100:8787`, Tailscale หรือ Cloudflare Tunnel) + รหัส PIN จากหน้าต่าง PC

### วิธีปล่อยแพทช์ใหม่
```powershell
git add -A
git commit -m "fix: describe patch"
git push origin main
git tag v0.1.1
git push origin v0.1.1
```
GitHub Actions จะคอมไพล์ทั้ง `AntigravityMobile.ipa` (macOS) และ `antigravity-mobile-windows.exe` (Windows) ขึ้น Releases และอัปเดต `altstore-source.json` ให้อัตโนมัติ

## วิธีรันใช้งานบน Windows

```powershell
powershell -ExecutionPolicy Bypass -File "d:\DEV\antigravity-mobile\scripts\start-server.ps1"
```

- ครั้งแรกโปรแกรมจะสุ่ม **รหัส PIN 6 หลัก** ด้วย CSPRNG บันทึกไว้ที่ `%USERPROFILE%\.gemini\antigravity-mobile\config.json` และแสดง **QR Code** บนหน้าต่างเทอร์มินัล
- สแกน QR ด้วยกล้อง iPhone -> เปิดใน **Safari** -> กรอก PIN -> กด **แชร์ -> เพิ่มไปยังหน้าจอโฮม**

### พารามิเตอร์เสริม
- `--host 127.0.0.1` — ผูกเฉพาะเครื่อง (เหมาะเมื่อใช้คู่ Cloudflare Tunnel / Tailscale Serve)
- `--port 8787` — เปลี่ยนพอร์ต
- `--pin <รหัส>` — กำหนด PIN เฉพาะรอบนี้
- `--regen-pin` — สุ่ม PIN ใหม่และบันทึกลง `config.json`

## วิธีเข้าใช้งานผ่านเน็ตมือถือ 4G/5G นอกบ้าน

### วิธีที่ 1: Tailscale (แนะนำ — ปลอดภัยสุด ไม่เปิดพอร์ตสาธารณะ)
1. ติดตั้งบน PC: `winget install --id Tailscale.Tailscale`
2. ติดตั้งแอป **Tailscale** บน iPhone จาก App Store และล็อกอินบัญชีเดียวกัน
3. รันสคริปต์ช่วยตั้งค่า:
   ```powershell
   powershell -ExecutionPolicy Bypass -File "d:\DEV\antigravity-mobile\scripts\setup-tailscale.ps1"
   ```
4. เปิด URL `http://<tailscale-ip>:8787` หรือใช้ `tailscale serve --bg http://127.0.0.1:8787` เพื่อได้ HTTPS ส่วนตัว

### วิธีที่ 2: Cloudflare Tunnel (HTTPS ทันที ไม่ต้องลงแอป VPN บน iPhone)
1. ติดตั้งบน PC: `winget install --id Cloudflare.cloudflared`
2. รันสคริปต์:
   ```powershell
   powershell -ExecutionPolicy Bypass -File "d:\DEV\antigravity-mobile\scripts\start-cloudflare-tunnel.ps1"
   ```
3. คัดลอกลิงก์ `https://*.trycloudflare.com` ไปเปิดใน Safari บน iPhone และใส่ PIN
   *(แนะนำให้เปลี่ยน PIN ใน `config.json` เป็น 8+ หลักหากเปิดผ่านลิงก์สาธารณะ)*

## ความปลอดภัย
- ล็อกรหัส PIN แบบ Constant-Time Comparison (`subtle`) + Rate Limit ป้องกันเดารหัส (ผิด 5 ครั้งล็อก 5 นาที)
- Session Cookie แบบ HMAC-SHA256 (`HttpOnly`, `SameSite=Lax`, และ `Secure` อัตโนมัติเมื่อผ่าน HTTPS)
- Service Worker (`sw.js`) แคชเฉพาะไฟล์หน้าเว็บ static — ไม่แคช `/api/*`
- บังคับ canonical path allowlist เฉพาะโฟลเดอร์ `brain/` และ `extra_media_roots` (ค่าเริ่มต้น `D:\DEV`) และจำกัดเฉพาะนามสกุลรูปภาพ
- ส่งคำสั่งให้ `agy.exe` โดยไม่ใช้ `--dangerously-skip-permissions` และไม่ผ่าน shell (กัน command injection)

## ไฟล์ตั้งค่า (`config.json`)
อยู่ที่ `%USERPROFILE%\.gemini\antigravity-mobile\config.json` สามารถแก้ `pin`, `port`, `default_workdir`, `extra_media_roots` (เพิ่มโฟลเดอร์รูปอื่น ๆ ได้), และ `default_page_size` ได้ตามต้องการ

## คอมไพล์เอง
```powershell
cd d:\DEV\antigravity-mobile
cargo build --release
```
ไฟล์ที่ได้: `target\release\antigravity-mobile.exe`
