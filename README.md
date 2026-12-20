# SMS Bank — بنك عبر الرسائل النصية

> محرّك مصرفي مكتوب بلغة **Rust** يتيح للناس تحويل الأموال برسالة SMS بسيطة — بأمان عالٍ، ودفتر حسابات مزدوج، وسجل تدقيق غير قابل للتلاعب، وجاهز للتشغيل على GitHub.

---

## ما هذا المشروع؟ (شرح لغير المختصين)

تخيّل أنك تريد إرسال المال لأخيك في قرية بعيدة، وليس معك هاتف ذكي ولا إنترنت — فقط هاتف عادي يستقبل الرسائل النصية (SMS). **هذا المشروع يجعل ذلك ممكناً.**

الفكرة بسيطة:

1. أنت ترسل رسالة نصية إلى رقم البنك، مثلاً: `TRF 2500 +250700000002 1234`.
2. الخادم يفهم الرسالة: «حوّل 2500 إلى الرقم `+250700000002`، ورمزك السري `1234`».
3. يتحقق الخادم من رمزك السري ورصيدك.
4. إذا كان كل شيء سليماً، يخصم المبلغ من حسابك ويضيفه إلى حساب المستلم **في خطوة واحدة لا تتجزأ** (إمّا تنجح كاملة أو لا يحدث شيء).
5. يردّ عليك برسالة: `Sent 2500.00 to +250700000002. New balance: 2500.00. Ref: ...`.

### كيف نضمن الأمان؟

- **رمزك السري لا يُخزَّن أبداً كنصّ.** يُخزَّن «مُجزّأً» (Hash) بخوارزمية قوية (Argon2id)، فلا يستطيع أحد — ولا نحن — قراءته.
- **كل رسالة تُعالَج مرّة واحدة فقط.** إذا وصلت نفس الرسالة مرّتين بسبب عطل في الشبكة، لا يُخصم المال مرّتين (Idempotency).
- **حدود على المبالغ:** حدّ لكل عملية، وحدّ يومي.
- **قفل تلقائي:** بعد 3 محاولات رمز خاطئة يُقفل الحساب مؤقتاً.
- **رمز تأكيد للتحويلات الكبيرة (OTP):** المبلغ الذي يتجاوز الحدّ (افتراضياً 3000) يتطلّب رمزاً إضافياً يُرسل منفصلاً قبل التنفيذ.
- **تقييد المعدّل:** عدد محدود من الرسائل لكل رقم في نافذة زمنية.
- **دفتر مزدوج (Double-entry):** كل تحويل يُسجَّل مرّتين — خصم من حساب، وإضافة إلى حساب آخر — مثل البنوك الحقيقية، حتى يمكن تدقيق الحسابات في أي وقت.
- **سجل تدقيق متسلسل (Hash-chain):** كل عملية تُسجَّل في سجل لا يمكن حذفه أو تعديله دون كسر السلسلة.

### لمن هذا المشروع؟

| الفئة | الاحتياج | الحالة |
|---|---|---|
| **الأفراد** | حسابات، تحويل، رصيد، كشف حساب، PIN | ✅ المرحلة 1 (جاهز) |
| **الشركات** | حسابات أعمال، أدوار/صلاحيات، حدود أعلى، دفعات جماعية | 🗺️ المرحلة 2 |
| **البنوك المركزية** | تسوية بين البنوك، عملة رقمية (CBDC)، تقارير تنظيمية | 🗺️ اتجاه طويل المدى |

> ⚠️ **تنبيه تنظيمي مهم:** تشغيل أموال حقيقية للجمهور يتطلّب كياناً مرخّصاً (بنك / مؤسسة نقود إلكترونية / مؤسسة دفع) + التزام KYC/AML + تدقيق أمني خارجي. هذا المشروع يوفّر أساساً تقنياً بمعايير إنتاجية، لكن **مسؤولية الترخيص والامتثال تقع على المشغّل، لا على الكود.**

---

## جرّبه في 3 خطوات (بدون أي إعداد خارجي)

المشروع يعمل فوراً ببوابة SMS وهمية (`mock`) لا تحتاج إنترنت ولا اشتراكاً ولا هاردوير.

```bash
# 1) انسخ ملف الإعدادات (اختياري — القيم الافتراضية تعمل مباشرة)
cp .env.example .env

# 2) أنشئ قاعدة البيانات وحسابات تجريبية (Alice و Bob، الرمز 1234)
cargo run -- seed

# 3) جرّب الأوامر عبر المحاكي
cargo run -- simulate --from +250700000001 --text "BAL 1234"
cargo run -- simulate --from +250700000001 --text "TRF 2500 +250700000002 1234"
cargo run -- simulate --from +250700000002 --text "BAL 1234"
```

أو استخدم المحاكي التفاعلي:

```bash
cargo run -- repl --from +250700000001
```

### أوامر SMS

| الأمر | المعنى | مثال |
|---|---|---|
| `JOIN <الاسم> <PIN>` | تسجيل حساب جديد | `JOIN Motaz 1234` |
| `TRF <المبلغ> <الرقم> <PIN>` | تحويل | `TRF 2500 +250700000002 1234` |
| `CONFIRM <OTP>` | تأكيد تحويل كبير | `CONFIRM 123456` |
| `BAL <PIN>` | الرصيد | `BAL 1234` |
| `STMT <PIN>` | آخر الحركات | `STMT 1234` |
| `PIN <القديم> <الجديد>` | تغيير الرمز | `PIN 1234 5678` |
| `HELP` | قائمة الأوامر | `HELP` |

> الأرقام المحلية مثل `0700000002` تُحوَّل تلقائياً باستخدام `DEFAULT_COUNTRY_CODE` (الافتراضي `+250`).

---

## تشغيل الخادم (Webhook + REST API)

```bash
cargo run -- serve
# يعمل على http://0.0.0.0:8080
```

| المسار | الطريقة | الوصف |
|---|---|---|
| `/healthz` | GET | فحص الصحّة |
| `/sms/inbound` | POST | استقبال رسالة SMS (بوابة mock) |
| `/api/v1/accounts` | POST | إنشاء حساب |
| `/api/v1/accounts/balance` | POST | الرصيد (يتطلب PIN) |
| `/api/v1/accounts/statement` | POST | كشف الحساب (يتطلب PIN) |
| `/api/v1/transfers` | POST | تنفيذ تحويل |

مثال:

```bash
# إرسال SMS
curl -X POST http://localhost:8080/sms/inbound \
  -H 'content-type: application/json' \
  -d '{"from":"+250700000001","text":"BAL 1234","external_id":"demo-1"}'
```

تفاصيل الـ API الكاملة في [`docs/API.md`](docs/API.md).

---

## البوابة الحقيقية (Twilio / Africa's Talking)

المحوّلات الحقيقية اختيارية ومُفعَّلة بميزة `live`:

```bash
cargo run --features live -- serve
```

ثم اضبط في `.env`:

```env
SMS_GATEWAY=twilio
TWILIO_ACCOUNT_SID=...
TWILIO_AUTH_TOKEN=...
TWILIO_FROM=+1...
```

أو `SMS_GATEWAY=africastalking` مع `AFRICASTALKING_USERNAME` و`AFRICASTALKING_API_KEY`.

---

## البنية (نظرة سريعة)

```
المستخدم ← SMS ← [بوابة SMS] ← Webhook POST /sms/inbound
                                      ↓
                           Parser (تفسير الأمر)
                                      ↓
                Service (منطق مصرفي: PIN + رصيد + حدود + KYC)
                                      ↓
                قاعدة البيانات (دفتر مزدوج + سجل تدقيق متسلسل)
                                      ↓
                            ردّ تأكيد/رفض عبر SMS
```

```
src/
├── domain/      أنماط آمنة: Money (cents), Phone, Command
├── security/    تجزئة PIN بـ Argon2id
├── db/          اتصال SQLite + هجرات مدمجة
├── gateway/     Mock + Twilio + Africa's Talking
├── service/     منطق الخدمة المصرفية (القلب)
├── handlers/    HTTP: Webhook + REST API
└── cli/         الخادم + المحاكي + البذر
```

شرح معماري أعمق في [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) ودليل مبسّط في [`docs/GUIDE.md`](docs/GUIDE.md).

---

## الاختبارات

```bash
cargo test
```

تغطّي: التحويل الكامل، منع الخصم المزدوج (idempotency)، الرصيد غير الكافي، قفل الحساب، تغيير PIN، الحدّ اليومي، الكشف، توازن الدفتر المزدوج، وسلامة سلسلة التدقيق.

---

## الترخيص

[MIT](LICENSE) © 2026 Motaz OMARIEN

---

# English (short version)

**SMS Bank** is a production-oriented core banking engine in **Rust**: people transfer money with a plain SMS.

- **Stack:** Rust · Axum · SQLx (SQLite) · Tokio · Argon2id
- **Features:** double-entry ledger, hash-chained audit log, idempotent message handling, PIN lockout, per-transaction and daily limits.
- **Zero-setup demo:** the default `mock` gateway runs with no account, hardware, or internet.
- **Live providers:** Twilio and Africa's Talking via the optional `live` feature.

```bash
cp .env.example .env
cargo run -- seed
cargo run -- simulate --from +250700000001 --text "TRF 2500 +250700000002 1234"
cargo run -- serve     # HTTP webhook + REST API on :8080
```

> ⚠️ Running real money for the public requires a licensed entity, KYC/AML compliance, and an external security audit. The operator is responsible for licensing and compliance — not the code.

License: MIT © 2026 Motaz OMARIEN
