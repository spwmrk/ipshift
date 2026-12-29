# IPShift

เครื่องมือขนาดเล็กบน Windows เขียนด้วย Rust + Tauri v2 (`React` / `Tailwind CSS` / `Framer Motion`) สำหรับขอ Public IP ใหม่จาก ISP ด้วยการตัดต่อ PPPoE WAN บนเราเตอร์โดยไม่ต้องรีบูตเครื่อง และไม่เก็บข้อมูลส่งออกภายนอก

พัฒนาและทดสอบหลักบน **Huawei HG8045X6-12 (AIS, firmware `V5R022C00S181`)** รองรับปุ่มลัด `Ctrl+Alt+I`, โหมดสว่าง/มืด, ประวัติการเปลี่ยน IP และควบคุม/ติดตั้ง Cloudflare WARP (`warp-cli.exe`) ได้จากในแอป

หากต้องการปรับใช้หลักการกับเราเตอร์รุ่นอื่นหรือภาษาอื่น ดูบันทึกแนวทางได้ที่ [`docs/router-guide.md`](docs/router-guide.md)

## โหมดที่รองรับ

| โหมด | การทำงาน | สถานะ |
|---|---|---|
| `huawei_wan` | ตัดและต่อ PPPoE WAN ผ่านหน้าเว็บ Huawei HG8045X6-12 | ทดสอบบนเราเตอร์จริง (~13–19 วินาที) + mock tests |
| `huawei_reboot` | สั่งรีบูตเราเตอร์ Huawei ผ่านหน้าเว็บ | ทดสอบกับ mock router |
| `zte_wan` / `zte_reboot` | ไดรเวอร์ ZTE F6107A (โหมดเข้ากันได้เดิม) | Reconnect ผ่าน mock test / Reboot ยังไม่ได้ทดสอบ |
| `upnp` | UPnP-IGD `ForceTermination` / `RequestConnection` | Unit test เท่านั้น (HG8045X6-12 ไม่ทำตามคำสั่งนี้) |
| `dhcp` | `ipconfig /release` และ `/renew` | ยังไม่ได้ทดสอบ |
| `http` | ส่งคำขอ HTTP ไปยัง URL ของเราเตอร์ที่กำหนดเอง | Unit test เท่านั้น |

## โหมด Huawei WAN ทำงานอย่างไร

1. ถ้ายังไม่มี session แอปจะเช็กจำนวนครั้งที่ล็อกอินผิดและเวลารอล็อกก่อน แล้วอ่าน Validate Code (`192×40` 1-bpp BMP) เพื่อล็อกอินอัตโนมัติ (ถ้าอ่านไม่ได้จะขึ้นหน้าต่างให้กรอกเอง)
2. อ่านข้อมูล WAN จาก `wan_list_cache_wan.asp` เพื่อยืนยันว่าเป็น PPPoE WAN ที่รองรับ โดยข้าม field บัญชี PPPoE ไม่เก็บหรือ log
3. ส่ง `x.X_HW_ConnectionControl=0`, ตรวจการหลุดจริง, เว้นระยะ `500 ms`, แล้วส่ง `x.X_HW_ConnectionControl=1` ภายใต้ guard ที่รับประกันว่าจะส่งคำสั่งต่อกลับเสมอ
4. ตรวจ Public IP ใหม่ผ่าน `1.1.1.1/cdn-cgi/trace` (fallback `1.0.0.1`) ถ้า ISP ยังจ่าย IP เดิมจะลองซ้ำสูงสุด 3 รอบ และถ้าเน็ตไม่กลับจะต่อซ้ำก่อนใช้ Reboot กู้การเชื่อมต่อเป็นทางเลือกสุดท้าย

### ข้อกันพลาดและข้อมูลในเครื่อง

- หยุดล็อกอินอัตโนมัติทันทีหากถูกปฏิเสธ 1 ครั้ง และไม่ใช้โอกาสครั้งสุดท้ายก่อนเราเตอร์ล็อก (`errloginlockNum - LoginTimes <= 1`)
- ไม่ retry คำขอ `POST /login.cgi` และห้ามสั่ง `login` / `logout` / เปลี่ยน host ระหว่างกำลังเปลี่ยน IP
- ปิดหน้าต่างระหว่างเปลี่ยน IP ได้ โปรแกรมจะซ่อนหน้าต่าง รอจน WAN ต่อกลับและบันทึกประวัติเสร็จก่อน logout
- ข้อมูลทั้งหมดเก็บไว้ในเครื่องที่ `%LOCALAPPDATA%\CleanChangeIP`:
  - `settings.json` — รหัสผ่านเข้ารหัสด้วย Windows DPAPI (`dpapi:...`)
  - `history.db` — ประวัติ IP (SQLite)
  - `changeip.log` — log สำหรับไล่ปัญหา (ไม่มีรหัสผ่าน, token หรือ cookie แต่มี IP ที่ได้รับ)

## วิธี Build และรันทดสอบ

ต้องใช้ Windows 10/11, Node.js 22+ และ Rust stable (MSVC toolchain, edition 2024)

```powershell
# build frontend, รันเทสต์ทั้งหมด แล้วสร้าง dist\IPShift.exe พร้อม SHA-256
powershell -ExecutionPolicy Bypass -File .\scripts\build.ps1
```

หรือรันแยกทีละขั้น:

```powershell
npm --prefix ui ci
npm --prefix ui run build
cargo fmt --check
cargo check --no-default-features
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo build --release
```

เครื่องมือเสริมใน `examples/`:

```powershell
cargo run --example bench_captcha --release   # วัดความเร็วตัวอ่าน BMP Validate Code และ CRC-32
cargo run --example router_check              # ตรวจการล็อกอินและสถานะ WAN แบบอ่านอย่างเดียว (ไม่ตัดเน็ต)
```

## โครงสร้างโค้ด

```text
.
├── assets/icon.ico
├── capabilities/default.json   # Tauri v2 window/IPC permissions
├── docs/router-guide.md        # แนวทางสำรวจและปรับใช้กับเราเตอร์รุ่นอื่น (ไม่ผูกภาษา)
├── examples/                   # bench_captcha, router_check
├── scripts/build.ps1           # build dist\IPShift.exe
├── tauri.conf.json             # Tauri v2 app/window configuration
├── src/
│   ├── main.rs                 # Tauri v2 host (Mica/Acrylic, IPC commands, safe shutdown)
│   ├── lib.rs                  # crate root และ slicing-by-4 CRC-32
│   ├── app.rs                  # state machine หลัก, pre-login, recovery, safe shutdown
│   ├── api.rs                  # JSON command router สำหรับ integration tests
│   ├── router.rs               # RouterSession trait และ type กลาง
│   ├── drivers/
│   │   ├── huawei/             # client, parser, 1-bpp BMP decoder, session keep-alive
│   │   └── zte.rs              # ZTE F6107A driver
│   ├── net/                    # HTTP/1.1 client, Cloudflare trace, UPnP, fallback, WARP CLI
│   └── platform/               # Windows DPAPI/autostart/route, hotkey, SQLite storage, log
├── ui/                         # React + TypeScript + Tailwind CSS + Framer Motion frontend
└── tests/                      # offline mock router และ storage tests
```

## หมายเหตุ

- ใช้สำหรับจัดการเราเตอร์ในเครือข่ายของตัวเองเท่านั้น และไม่มีความเกี่ยวข้องกับ Huawei, AIS หรือ Cloudflare
- หากต้องการร่วมพัฒนาหรือรายงานช่องโหว่ ดูที่ [`.github/CONTRIBUTING.md`](.github/CONTRIBUTING.md) และ [`.github/SECURITY.md`](.github/SECURITY.md)
- เผยแพร่ภายใต้สัญญาอนุญาต [MIT](LICENSE)
