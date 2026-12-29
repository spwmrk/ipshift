---
name: Router support
about: เสนอหรือแชร์ข้อมูลการรองรับเราเตอร์รุ่นอื่น / Request or propose support for another router
labels: enhancement
---

> อ่าน [`docs/router-guide.md`](../../docs/router-guide.md) ก่อน เพื่อดูแนวทางสำรวจแบบ Read-Only และวิธี redact ข้อมูล

## ข้อมูลเราเตอร์
- **ยี่ห้อ / รุ่น:**
- **ISP:**
- **Firmware version:**

## ข้อมูลจากการสำรวจ (Read-Only)
- **วิธีล็อกอิน:** (เช่น plain / base64 / hash / RSA, มี CAPTCHA หรือไม่)
- **รูปแบบ CAPTCHA (ถ้ามี):** (ขนาด, ชนิดไฟล์ เช่น BMP / PNG / SVG, มี noise หรือไม่)
- **Endpoint ตัดต่อ WAN / Reboot (ถ้าทราบ):**
- **เงื่อนไขล็อกบัญชี:** (จำนวนครั้งที่ผิดได้ / เวลารอล็อก)

## Privacy Checklist
- [ ] สำรวจเฉพาะเราเตอร์ของตัวเองใน LAN เท่านั้น
- [ ] ลบ/เบลอ Password, PPPoE credentials, Cookie, Token, MAC, Serial และ Public IP จริงออกหมดแล้ว
