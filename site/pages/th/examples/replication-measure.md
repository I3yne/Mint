---
translationOf: examples/replication-measure.md
sourceHash: 91869e7d49c309a6
reviewed: false
---

# replication-measure

ชุดเครื่องมือวัด ไม่ใช่เกม: class ที่ replicate หนึ่งตัว และสคริปต์ของ Studio สองตัวที่นับว่า replication มีต้นทุนเท่าไร

```mint file=examples/replication-measure/src/MeasureObject.mint
--!strict
@server
@replicated(rate = 20)
className MeasureObject
@replicated var a: number = 0
@replicated var b: number = 0
@replicated var c: number = 0
func Tick(fields: number)
    a += 1
    if fields >= 2 then b += 1 end
    if fields >= 3 then c += 1 end
end
```

`Tick(fields)` เปลี่ยน field หนึ่ง สอง หรือสามตัว การรันแต่ละครั้งจึงปรับได้ว่ามีอ็อบเจกต์กี่ตัว มี field เปลี่ยนกี่ตัวต่อช่วง และบ่อยแค่ไหน

`studio/Measurement.server.luau` และ `studio/Measurement.client.luau` ขับอ็อบเจกต์และอ่านตัวนับปริมาณข้อมูลของ runtime ด้าน replication

## ทำไมจึงมีตัวอย่างนี้ {#why-it-exists}

การทดสอบแบบ headless นับข้อความและค่าได้ตรงตัว แต่บอกไม่ได้ว่าเอนจินทำอะไรกับมัน: จำนวนไบต์จริงบนสาย และเวลาที่ server กับ client ใช้ไป สิ่งเหล่านั้นต้องใช้ Studio

## วิธีรัน {#run-it}

```sh
mint build examples/replication-measure
rojo build examples/replication-measure/studio.project.json -o measure.rbxlx
```

## ตรวจสอบแล้ว {#verified}

ชุดตรวจ build และตรวจ type ของตัวอย่างนี้ **การวัดยังไม่เคยรันใน Studio**: รายการนี้ยังเปิดอยู่ในบันทึกของโปรเจกต์ ตัวเลขปริมาณข้อมูลจาก Studio เท่าที่มีจนถึงตอนนี้มาจากโค้ดทดสอบของ arena (การรัน release หนึ่งครั้งที่มีศัตรู 40 ตัว: ประมาณ 147 การดำเนินการ และประมาณการ 5.9 kB ต่อวินาที) ดู[โมเดลของ replication](../concepts/replication) และ[สถานะการตรวจสอบ](../project/verification#replication)
