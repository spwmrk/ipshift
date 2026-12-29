# แนวทางการปรับใช้กับเราเตอร์รุ่นอื่น

บันทึกหลักการและข้อควรระวังที่ได้จากการทำไดรเวอร์ Huawei HG8045X6-12 ใน **IPShift** เพื่อนำไปปรับใช้กับเราเตอร์รุ่นอื่นด้วยภาษาอะไรก็ได้ (Python, Go, TypeScript, C#, Rust ฯลฯ)

> ดำเนินการเฉพาะเราเตอร์ของตัวเองใน LAN เท่านั้น และตัดรหัสผ่าน, PPPoE credentials, cookie, CSRF token, MAC address, serial number และ Public IP จริงออกทุกครั้งก่อนเซฟตัวอย่างหรือแชร์ log

## 1. เริ่มจาก Read-Only ก่อนเสมอ

- เปิด DevTools (Network tab) หรือยิงเฉพาะ `GET` เพื่อดูหน้า HTML/JS และรูปแบบ response ก่อน หลีกเลี่ยง endpoint พวก `set`, `apply`, `cgi`, `reboot`, `reset` จนกว่าจะรู้พารามิเตอร์ชัด
- แยกสิ่งที่เห็นจริงจาก Network capture ออกจากสิ่งที่คาดเดา อย่าเดาพฤติกรรมที่ยังไม่เคยเห็น response
- วัดระยะห่างระหว่างคำขอ (pacing): web server ในเราเตอร์บ้านหลายรุ่นตัดการเชื่อมต่อทันทีถ้ายิงคำขอติดกัน ให้ลองเว้นระยะ (เช่น `150–250 ms`) จนไม่เกิด connection drop

## 2. Authentication, Session และกันเราเตอร์ล็อก

- **อ่านตัวนับก่อนส่งล็อกอิน:** เราเตอร์ส่วนใหญ่มักแสดงจำนวนครั้งที่ผิดและเวลารอล็อกในหน้า login (เช่น `LoginTimes`, `errloginlockNum`, `LockLeftTime`)
- **ห้ามใช้โอกาสครั้งสุดท้ายก่อนล็อก:** หยุดทันทีเมื่อเหลือโอกาส `<= 1` ครั้ง
- **ห้าม retry `POST` ล็อกอิน:** token และ captcha มักใช้ได้ครั้งเดียว การส่งซ้ำอาจนับเป็นล็อกอินผิดเพิ่ม
- **หยุด auto-login เมื่อพลาด 1 ครั้ง:** ล็อกไม่ให้ลองซ้ำอัตโนมัติจนกว่าผู้ใช้จะแก้บัญชีหรือกรอกรหัสเอง
- **อย่าเชื่อ HTTP 200 อย่างเดียว:** หน้า login หรือ heartbeat ของหลายรุ่นคืน `200 OK` แม้ session หมดแล้ว ให้ตรวจจาก body หรือหน้าที่คืน `403` จริง และแยก `5xx`/network glitch ออกจาก session หมดอายุ
- **เก็บรหัสผ่านผ่าน OS keystore:** ใช้ Windows DPAPI / macOS Keychain / Linux Secret Service และห้ามเขียนความลับลง log

## 3. เลือกวิธีรับมือ CAPTCHA ให้เหมาะกับแต่ละรุ่น

| รูปแบบที่พบ | แนวทางที่เหมาะ | ข้อควรระวัง |
|---|---|---|
| ไม่มี CAPTCHA | จัดการ auth/session โดยตรง | ยังต้องมี anti-lockout เหมือนเดิม |
| ฟอนต์คงที่ ตำแหน่งคงที่ ไม่มี noise (เช่น 1-bpp BMP) | ตัดเป็น cell แล้วเทียบ hash/CRC-32 กับตารางตัวอักษร | ถ้า header/ขนาด/pixel ผิดปกติแม้จุดเดียว ให้คืน `None`/`null` ทันที |
| ภาพสีเรียบ ตัวอักษรแยกชัด | ทำ threshold → แยกตัวอักษร → เทียบ template พร้อม confidence margin | ถ้าค่าความมั่นใจก้ำกึ่ง ให้ตกกลับไปให้คนกรอก |
| เส้นทับหนัก / noise เยอะ / ฟอนต์บิดซ้อน | **แสดงรูปให้ผู้ใช้กรอกเองเป็นค่าเริ่มต้น** (หรือทำเป็น plugin เสริม) | อย่าเดาส่งมั่วเพราะจะเผาโควตา lockout |
| โจทย์เลข / SVG / DOM | parse จาก HTML/SVG โดยตรง | ถ้า obfuscate หรือเปลี่ยนบ่อย ให้ fallback เป็นกรอกเอง |

**หลักสำคัญ:** โมดูลอ่าน CAPTCHA ควรเป็น pure function (`bytes -> Option<String>`) แยกขาดจาก network/login และต้อง fail closed (อ่านไม่ชัวร์ = คืนว่างเพื่อให้คนกรอก)

## 4. WAN Reconnect, Timeout และ CGNAT

- **PPPoE Reconnect vs Reboot:** หา action ตัด/ต่อ WAN จากหน้าเว็บของเราเตอร์จะเร็วกว่าการรีบูตทั้งเครื่องมาก (บน HG8045X6-12 ใช้ราว 13–19 วินาที)
- **ไม่เก็บ PPPoE account:** หน้าข้อมูล WAN มักส่ง username/password ของ PPPoE มาด้วย ให้ parse เฉพาะ field ที่ต้องใช้ (`status`, `trigger`, `wan_ip`, `control`) แล้วข้ามส่วนความลับไปเลย
- **รับประกันว่าเน็ตไม่ค้างดับ:**
  1. เมื่อส่งคำสั่งตัด WAN แล้ว (หรือหลุดระหว่างส่งจนไม่แน่ใจ) ต้องตามด้วยคำสั่งต่อกลับเสมอ (`defer` / `finally` / RAII guard)
  2. ถ้าเน็ตไม่กลับ ให้สั่งต่อซ้ำ แล้วค่อยใช้ Reboot กู้การเชื่อมต่อเป็นทางเลือกสุดท้าย
  3. หลังเน็ตกลับมา ตรวจซ้ำว่าสถานะไม่ได้ค้างอยู่ที่ disconnect
  4. ถ้าระหว่างทำงานผู้ใช้ปิดโปรแกรม ให้รอ recovery เสร็จก่อนแล้วค่อย logout
- **คุม timeout และ polling:** จำกัด timeout ของการเช็ก WAN drop ด้วยเวลาที่เหลือจริงแบบไม่ retry และใช้ deadline รวมข้าม fallback IP-check endpoints (เช่น `1.1.1.1` / `1.0.0.1`) เพื่อไม่ให้ timeout เบิ้ล
- **CGNAT กับ WARP:** หาก WAN IP อยู่ในช่วง `10.x.x.x` หรือ `100.64.0.0/10` แปลว่าอยู่หลัง CGNAT บาง ISP/pool เปลี่ยน Public IP ให้เมื่อต่อ PPPoE ใหม่ แต่บางค่ายอาจคืน IP เดิม ส่วน Cloudflare WARP ไม่ได้เปลี่ยน IP ของสายเน็ตบ้าน แต่สลับทางออกของทราฟฟิกผ่าน Cloudflare (ควรตรวจเรื่อง IPv6 routing ด้วยเพื่อกัน IPv6 หลุด)

## 5. แยกชั้นโค้ดและเทสต์

```text
[UI]              แสดงสถานะ/ฟอร์ม โดยไม่บล็อก Main Thread
  │
[Orchestrator]    เช็ก IP -> ล็อกอิน -> ตัดต่อ WAN -> รอเน็ตกลับ -> บันทึกประวัติ
  │
[Router Driver]   status(), captcha(), login(), reconnect(wan|reboot), logout()
  │
[Net & Platform]  HTTP client (แยก connection dropped ออกจาก partial body), IP check, storage
```

เขียนเทสต์ 2 ระดับ:
1. **Mock Router Tests (offline):** จำลอง login, `403` กลางคำสั่ง, anti-lockout, การไม่ใช้โอกาสสุดท้าย, connection drop, การได้ IP เดิม, fallback reboot และการปิดแอประหว่างทำงาน
2. **Live Check (กับเราเตอร์ตัวเอง):** เริ่มจากสคริปต์ read-only (ล็อกอิน → อ่าน WAN → heartbeat → logout) ก่อนทดสอบตัดต่อจริง

## 6. การแจกจ่ายไฟล์ Windows

โปรแกรมที่ไม่มี Code Signing และใช้ Windows DPAPI, auto-start registry หรือเรียก subprocess มักถูก ML AV บางตัวแจ้ง false positive:
- ใส่ PE `VersionInfo` ให้ครบ (`ProductName`, `FileDescription`, `InternalName`, `OriginalFilename`, `CompanyName`, `LegalCopyright`, `FileVersion`, `ProductVersion`)
- หลีกเลี่ยงการ pack/obfuscate หรือ strip symbols เกินจำเป็น (profile มาตรฐานเช่น `opt-level = 3`, `lto = "thin"` แบบไม่ strip ช่วยลด false positive ได้มาก)
- แนบ SHA-256 และวิธี build จาก source ให้ตรวจสอบได้ และพิจารณาทำ Code Signing (เช่น SignPath Foundation สำหรับโปรเจกต์ OSS) หากแจกจ่ายวงกว้าง
