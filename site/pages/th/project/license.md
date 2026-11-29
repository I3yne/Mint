---
translationOf: project/license.md
sourceHash: 9603043384e5018b
reviewed: false
---

# สัญญาอนุญาต

Mint เผยแพร่ภายใต้**สัญญาอนุญาต MIT** ข้อความฉบับเต็มคือไฟล์ `LICENSE` ใน repository

โดยสรุป และไม่ใช่การแทนที่ข้อความนั้น: คุณใช้ คัดลอก แก้ไข และเผยแพร่ Mint ได้ รวมถึงในเชิงพาณิชย์ ตราบใดที่ประกาศลิขสิทธิ์และข้อความของสัญญาอนุญาตยังอยู่กับมัน Mint มาโดยไม่มีการรับประกันใด ๆ

## โค้ดที่ Mint เขียนลงในเกมของคุณ {#the-code-mint-writes-into-your-game}

การ build คัดลอกโมดูลของ runtime ของ Mint ลงใน `out/shared/Mint/` โมดูลเหล่านั้นเป็นส่วนหนึ่งของ Mint และอยู่ภายใต้สัญญาอนุญาต MIT เดียวกัน ไลบรารีสองตัวของผู้เขียนอื่นถูกคัดลอกไปด้วยโดยไม่แก้ไข แต่ละตัวมีไฟล์สัญญาอนุญาตอยู่ข้างกัน:

| ไลบรารี | เวอร์ชัน | สัญญาอนุญาต | ใช้สำหรับ |
|---|---|---|---|
| [Trove](https://github.com/Sleitnick/RbxTrove) | 1.8.0 | MIT, © 2025 Stephen Leitnick | ตัวเก็บกวาด `maid` |
| [SignalPlus](https://github.com/alindholt/SignalPlus) | 3.7.2 | MIT, © 2025 Alexander Lindholt | signal |

ถ้าคุณเผยแพร่เกมที่สร้างด้วย Mint ไฟล์สัญญาอนุญาตเหล่านั้นจะไปอยู่ในไฟล์ place พร้อมกับโมดูล ให้เก็บไว้

SignalPlus ถูกเขียนออกมาแม้ในโปรเจกต์ที่มี class เดียว ส่วน Trove ถูกเขียนออกมาเมื่อมี class ที่ต้องใช้ `maid` [โปรเจกต์แรกของคุณ](../start/first-project) แสดงรายการไฟล์ทั้งสองแบบ ตามที่ชุดตรวจวัดได้

## ไฟล์นิยาม type ของ Roblox {#the-roblox-type-definitions}

`mint init` คัดลอก `globalTypes.d.luau` ลงในโปรเจกต์ใหม่ สำหรับ luau-lsp ไฟล์นี้มาจาก [luau-lsp](https://github.com/JohnnyMorganz/luau-lsp) 1.70.1 (MIT, © Johnny Morganz)

## grammar ของ editor {#the-editor-grammar}

grammar ของ Tree-sitter สำหรับ Mint นำกฎของ Lua และ Luau มาจาก grammar สองตัวที่ใช้สัญญาอนุญาต MIT คือ [tree-sitter-luau](https://github.com/tree-sitter-grammars/tree-sitter-luau) และ [tree-sitter-lua](https://github.com/MunifTanjim/tree-sitter-lua) ประกาศของทั้งสองตัวเก็บไว้ใน `tree-sitter-mint/LICENSE`

## เครื่องมือที่ Mint ทำงานร่วมด้วย {#tools-mint-works-with}

Rojo และ Lune (ทั้งสองเป็น MPL-2.0) และ luau-lsp (MIT) เป็นโปรแกรมแยกต่างหากที่คุณติดตั้งเอง ไม่มีโค้ดของโปรแกรมเหล่านี้อยู่ใน Mint

## เว็บไซต์นี้ {#this-site}

เว็บไซต์นี้สร้างด้วย [VitePress](https://vitepress.dev) (MIT) ไม่โหลดฟอนต์หรือสคริปต์จากภายนอก และไม่มีระบบวิเคราะห์การเข้าชม

รายการทั้งหมด รวมถึงไฟล์ทดสอบและเครื่องมือ build อยู่ในไฟล์ `THIRD_PARTY_NOTICES.md` ใน repository

Mint ไม่มีส่วนเกี่ยวข้องกับ Roblox Corporation Roblox และ Roblox Studio เป็นเครื่องหมายการค้าของ Roblox Corporation
