---
translationOf: start/layout.md
sourceHash: 9d2118bc92de67e9
reviewed: false
---

# โครงสร้างโปรเจกต์และการ build

โปรเจกต์ Mint มีอะไรบ้าง การ build เขียนอะไรออกมา และวิธี build ใหม่โดยไม่ต้องคอยสั่งเอง

## ไดเรกทอรีของโปรเจกต์ {#the-project-directory}

```text
my-game/
  mint.config             settings
  default.project.json    the Rojo project
  src/                    your .mint files (and .luau files, copied as they are)
  out/                    written by mint build; do not edit
    shared/               goes to ReplicatedStorage
    server/               goes to ServerScriptService
    client/               goes to StarterPlayerScripts
  definitions/            Roblox type definitions for luau-lsp
  .mint/                  Mint's cache: source maps, schemas, manifest
```

- **`src/`** จะมีไดเรกทอรีย่อยอย่างไรก็ได้ ตำแหน่งของไฟล์ไม่ได้กำหนดฝั่ง สิ่งที่กำหนดคือ `@server` และ `@client` ในไฟล์ ไดเรกทอรีย่อยจะคงอยู่ในผลลัพธ์: `src/enemies/Slime.mint` ที่มี `@server` จะกลายเป็น `out/server/enemies/Slime.luau`
- **`out/`** ถูกสร้างใหม่จาก `src/` สิ่งที่คุณแก้ในนี้จะหายไปเมื่อ build ครั้งถัดไป `mint init` ใส่ไดเรกทอรีนี้ไว้ใน `.gitignore` ให้แล้ว ยกเว้น `out/.luaurc` ไฟล์นั้นเป็นของคุณ: การ build ไม่เปลี่ยนไฟล์ที่มีอยู่แล้ว เมื่อไฟล์หายไปและ `mint.config` ระบุ `typeStrict = true` อย่างที่ config ของโปรเจกต์ใหม่ระบุไว้ การ build จะเขียนให้ใหม่และแจ้งในบรรทัด `note:`
- **`.mint/`** เป็นแคช ถ้าลบทิ้ง ผลเสียมีเพียงต้อง build เต็มใหม่หนึ่งครั้ง

ชื่อทั้งหมดนี้เปลี่ยนได้ใน [`mint.config`](../reference/config)

## การ build เขียนอะไรออกมา {#what-a-build-writes}

| ใน `out/` | คืออะไร |
|---|---|
| `<side>/<Class>.luau` | หนึ่งโมดูลต่อหนึ่ง class |
| `<side>/Classes.luau` | ทะเบียนของ class ในฝั่งนั้น |
| `server/MintBootstrap.server.luau`, `client/MintBootstrap.client.luau` | สคริปต์ที่โหลด class และรัน[ลำดับการเริ่มต้น](../concepts/lifecycle) |
| `shared/Mint/` | โมดูลของ runtime ที่โปรเจกต์นี้ใช้ และใน `vendor/` คือไลบรารีภายนอกที่โปรเจกต์ต้องใช้ แต่ละตัวมาพร้อมไฟล์สัญญาอนุญาต |
| `shared/MintBuildInfo.luau` | บอกว่าผลลัพธ์นี้เป็น debug build หรือ release build |
| `shared/<Class>Remotes.luau`, `<side>/MintRemotes.luau` | มีเฉพาะเมื่อใช้ `@remote` หรือ `@replicated`: facade และตัวโหลดของมัน |

การ build ที่พบข้อผิดพลาดจะไม่เขียนอะไรเลย `out/` จะยังเป็นผลของการ build ครั้งล่าสุดที่สำเร็จ

## การ build ใหม่ {#rebuilding}

```sh
mint build            # once
mint build --watch    # stay running, rebuild when a file under src/ changes
```

การ build เป็นแบบ incremental: ไฟล์ที่ไม่เปลี่ยน และสิ่งที่ไฟล์นั้นพึ่งพาก็ไม่เปลี่ยน จะถูกนำมาจากแคช

`--watch` เคยใช้บน Linux แล้ว บน Windows ยังไม่ได้รับการตรวจสอบ ถ้าดูเหมือนว่าการเปลี่ยนแปลงถูกมองข้ามบน Windows ให้หยุดแล้วรัน `mint build`

## debug และ release {#debug-and-release}

```sh
mint build --mode debug
mint build --mode release
```

โปรเจกต์ใหม่มี `mode = debug` ใน `mint.config` และ `--mode` ใช้แทนค่านั้นสำหรับการ build หนึ่งครั้ง **debug** build ตรวจมากกว่าขณะเกมทำงานและอธิบายข้อผิดพลาด ดู[การ debug](../guide/debugging) ส่วน **release** build ไม่มีสิ่งเหล่านั้น และเป็นสิ่งที่คุณเผยแพร่

ทั้งสองแบบเป็นผลลัพธ์คนละชุดในไดเรกทอรี `out/` เดียวกัน Rojo จะซิงก์สิ่งที่คุณ build ล่าสุด ถ้า Studio ดูเหมือนรันผิดโหมด ให้ build อีกครั้งแล้วดู `out/shared/MintBuildInfo.luau`

## การตรวจ {#checking}

```sh
mint check                    # build, then luau-lsp on the result
mint check --deny-warnings    # for CI: a warning in your code fails
mint build --deny-warnings    # the same for Mint's warnings, without luau-lsp
mint lints                    # which lints are on, and at which level
```

ดู[ความเข้มงวดและ lint](../guide/lints)

## ระบบควบคุมเวอร์ชัน {#version-control}

ให้ commit `mint.config`, `default.project.json`, `src/` และ `definitions/` ไม่ต้อง commit `.mint/` หรือเนื้อหาของ `out/` ยกเว้น `out/.luaurc` ไฟล์ `.gitignore` ของโปรเจกต์ใหม่ระบุไว้ให้แล้ว ใครก็ตามที่ clone โปรเจกต์ไปให้รัน `mint build`
