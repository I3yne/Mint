---
translationOf: start/index.md
sourceHash: ff9b25a3f914c10c
reviewed: true
---

# ติดตั้ง

Mint เป็นโปรแกรมบรรทัดคำสั่งตัวเดียวชื่อ `mint` หน้านี้พาคุณติดตั้ง `mint` กับเครื่องมืออีกสองตัวที่ใช้ร่วมกัน จากนั้น [โปรเจกต์แรกของคุณ](./first-project) ใช้เวลาประมาณสิบนาที

## สิ่งที่ต้องมี {#what-you-need}

| เครื่องมือ | ใช้ทำอะไร | เวอร์ชัน |
|---|---|---|
| **`mint`** | คอมไพเลอร์ | build จาก repository ดูด้านล่าง |
| **Rojo** | นำไฟล์ที่คอมไพล์แล้วเข้า Roblox Studio | 7.7.1 |
| **luau-lsp** | ตรวจ type (`mint check` และใน editor) | 1.70.1 |
| **Roblox Studio** | รันเกม | เวอร์ชันปัจจุบัน |
| editor | ไม่บังคับ ดู [ตั้งค่า editor](../guide/editor) | |

เวอร์ชันเหล่านี้คือเวอร์ชันที่ใช้ทดสอบ Mint คำสั่ง `mint doctor` จะเทียบสิ่งที่พบกับเวอร์ชันเหล่านี้ และบอกเมื่อไม่ตรงกัน เวอร์ชันอื่นอาจใช้ได้ดี แต่ยังไม่เคยมีการทดสอบกับเวอร์ชันอื่น

`mint build` ไม่ต้องใช้อะไรนอกจาก `mint` ส่วน `mint check` ต้องใช้ luau-lsp และ Rojo และการนำผลลัพธ์เข้า Studio ต้องใช้ Rojo

## ติดตั้ง mint {#install-mint}

ไม่มีไฟล์โปรแกรมสำเร็จรูปและไม่มีตัวติดตั้ง คุณต้อง build `mint` จากซอร์ส ซึ่งต้องใช้ชุดเครื่องมือของ Rust

1. ติดตั้ง Rust ด้วย [rustup](https://rustup.rs/)
2. ดาวน์โหลด repository แล้วติดตั้งโปรแกรม:

```sh
git clone https://github.com/I3yne/Mint
cd Mint
cargo install --path crates/mint-cli --locked
mint --version
```

`cargo install` จะวาง `mint` ไว้ในไดเรกทอรี bin ของ Cargo (`~/.cargo/bin` หรือ `%USERPROFILE%\.cargo\bin` บน Windows) ซึ่ง rustup เพิ่มเข้า `PATH` ให้แล้ว repository กำหนดเวอร์ชันของ Rust ไว้ใน `rust-toolchain.toml` และ rustup จะติดตั้งเวอร์ชันนั้นเองเมื่อ build ครั้งแรก

เมื่อต้องการอัปเดตภายหลัง ให้ `git pull` แล้วรันบรรทัด `cargo install` เดิมอีกครั้ง โมดูลของ runtime ถูกฝังอยู่ในตัวโปรแกรม ดังนั้นการได้ `mint` ตัวใหม่ก็คือการได้ runtime ตัวใหม่ด้วย

## ติดตั้ง Rojo และ luau-lsp {#install-rojo-and-luau-lsp}

ทั้งสองตัวเผยแพร่ไฟล์โปรแกรมบน GitHub: [Rojo](https://github.com/rojo-rbx/rojo/releases) และ [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp/releases) ให้วาง `rojo` และ `luau-lsp` ไว้ใน `PATH` จะทำเองด้วยมือหรือใช้ตัวจัดการเครื่องมือที่คุณใช้อยู่แล้วก็ได้ ส่วน plugin ของ Rojo ใน Roblox Studio ให้ติดตั้งตามเอกสารของ Rojo

Mint หาตัววิเคราะห์จากชื่อที่ระบุใน `analyzer` ของ `mint.config` (ในโปรเจกต์ใหม่คือ `luau-lsp`) ถ้าโปรแกรมอยู่ที่อื่นก็ระบุตำแหน่งไว้ตรงนั้นได้

## ตรวจสอบ {#check}

ในไดเรกทอรีของโปรเจกต์ หลังจาก[สร้างโปรเจกต์](./first-project)แล้ว:

```sh
mint doctor
mint setup
```

คำสั่งนี้พิมพ์เวอร์ชันที่พบ และจบด้วยรหัส 2 เมื่อสิ่งที่การ build หรือการ check ต้องใช้ขาดหายไป หรือเป็นเวอร์ชันอื่นที่ไม่ตรงกับที่กำหนดไว้ `mint setup` ตรวจเครื่องมือเดียวกัน (รวมถึงเครื่องมือเสริม) จากที่ไหนก็ได้ พิมพ์วิธีติดตั้งสิ่งที่ขาดหายจากเอกสารทางการของเครื่องมือนั้น ๆ และไม่เขียนไฟล์ใด ๆ

## แพลตฟอร์ม {#platforms}

| แพลตฟอร์ม | สถานะ |
|---|---|
| Linux | เป็นที่ที่ใช้พัฒนา Mint และเป็นที่ที่ชุดตรวจทั้งหมดทำงาน |
| Windows | คอมไพเลอร์ build ได้ และการทดสอบส่วน Rust ทำงานบน Windows ใน CI ของโปรเจกต์ การตรวจส่วนที่เหลือ (ส่วนที่ต้องใช้ Rojo, luau-lsp หรือ Lune) ไม่ได้รันบน Windows และ `mint build --watch` ยังไม่ได้รับการตรวจสอบบน Windows |
| macOS | ไม่เคยลอง |

บน Windows ควรใช้เครื่องหมายทับ (`/`) สำหรับพาธใน `mint.config`
