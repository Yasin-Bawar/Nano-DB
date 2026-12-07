<div dir="rtl">

# راهنمای ساخت فایل نصب و انتشار به‌روزرسانی

این راهنما برای مسئول فنی است که نسخه جدید NANO را می‌سازد و به فروشگاه‌ها می‌رساند.

## ۱. ساخت فایل نصب

فایل نصب ویندوز باید **روی ویندوز** ساخته شود (یا با GitHub Actions، بخش ۵).

پیش‌نیازها روی کمپیوتر سازنده:

- Rust (نسخه stable، از rustup.rs) با هدف `x86_64-pc-windows-msvc`
- Visual Studio Build Tools (بخش «Desktop development with C++»)
- Node.js نسخه ۲۰ یا جدیدتر
- Strawberry Perl (برای ساخت OpenSSL داخل SQLCipher)

<div dir="ltr">

```powershell
cd apps\desktop
npm ci
# Default online database (public values; see 03-server.md section 5)
$env:NANO_SUPABASE_URL = "https://abcdefgh.supabase.co"
$env:NANO_SUPABASE_KEY = "sb_publishable_..."
npm run tauri build
```

</div>

بدون این دو متغیر هم برنامه ساخته می‌شود؛ در آن صورت آدرس و کلید در صفحه راه‌اندازی وارد می‌شوند.

خروجی‌ها:

<div dir="ltr">

```
target\release\bundle\msi\NANO_1.0.0_x64_en-US.msi
target\release\bundle\nsis\NANO_1.0.0_x64-setup.exe
```

</div>

- **MSI**: برای نصب گروهی با ابزارهای مدیریت شبکه (Group Policy). همیشه برای همه کاربران کمپیوتر نصب می‌شود.
- **EXE (NSIS)**: برای نصب عادی؛ زبان دری و انگلیسی دارد و هم برای کاربر فعلی و هم برای همه کاربران قابل نصب است. WebView2 در صورت نبود خودکار نصب می‌شود.

### شماره نسخه

پیش از هر انتشار، شماره نسخه را در این سه جا یکسان بالا ببرید:

- `apps/desktop/src-tauri/tauri.conf.json` ← `version`
- `apps/desktop/src-tauri/Cargo.toml` ← `version`
- `apps/desktop/package.json` ← `version`

نسخه پایین‌تر روی نسخه بالاتر نصب نمی‌شود (`allowDowngrades: false`).

## ۲. امضای کد (Code Signing)

بدون امضا، ویندوز پیام SmartScreen («Windows protected your PC») نشان می‌دهد. برای حذف آن یک گواهی امضای کد (ترجیحاً EV یا گواهی Azure Trusted Signing) تهیه کنید و در `tauri.conf.json` بخش `bundle.windows` تنظیم کنید:

<div dir="ltr">

```json
"windows": {
  "certificateThumbprint": "THUMBPRINT_OF_YOUR_CERTIFICATE",
  "digestAlgorithm": "sha256",
  "timestampUrl": "http://timestamp.digicert.com"
}
```

</div>

گواهی و رمز آن را **هرگز** در مخزن کد قرار ندهید؛ گواهی باید در Certificate Store ویندوز سازنده یا در «Secrets» سیستم ساخت باشد.

## ۳. کلید امضای به‌روزرسانی

به‌روزرسانی خودکار فقط فایلی را نصب می‌کند که با کلید خصوصی شما امضا شده باشد. یک بار کلید بسازید:

<div dir="ltr">

```bash
cd apps/desktop
npx tauri signer generate -w ~/.tauri/nano-updater.key
```

</div>

- **کلید عمومی** (چاپ‌شده و فایل `.pub`) را در `tauri.conf.json` به‌جای `REPLACE_WITH_YOUR_UPDATER_PUBLIC_KEY` قرار دهید.
- **کلید خصوصی** و رمز آن را در جای امن نگه دارید (مدیر رمز، و در GitHub به‌عنوان Secret). اگر این کلید گم شود، کمپیوترهای نصب‌شده دیگر به‌روزرسانی خودکار را نمی‌پذیرند و باید نسخه جدید را دستی نصب کنید.
- آدرس `https://updates.example.com/nano/latest.json` را در `plugins.updater.endpoints` به آدرس واقعی خود تغییر دهید (فقط HTTPS).

هنگام ساخت، متغیرهای محیطی زیر را تنظیم کنید و `createUpdaterArtifacts` را `true` کنید:

<div dir="ltr">

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ~\.tauri\nano-updater.key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "..."
npm run tauri build -- --config '{\"bundle\":{\"createUpdaterArtifacts\":true}}'
```

</div>

کنار هر فایل نصب، یک فایل `.sig` (امضا) ساخته می‌شود.

## ۴. انتشار به‌روزرسانی

1. فایل `NANO_x.y.z_x64-setup.exe` را روی سرور فایل (HTTPS) قرار دهید.
2. فایل `latest.json` را با محتوای زیر در آدرس تنظیم‌شده بگذارید. مقدار `signature` محتوای کامل فایل `.sig` است:

<div dir="ltr">

```json
{
  "version": "1.0.1",
  "notes": "اصلاح چاپ کارت گرانتی و بهبود همگام‌سازی",
  "pub_date": "2026-12-05T10:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "CONTENT OF NANO_1.0.1_x64-setup.exe.sig",
      "url": "https://updates.example.com/nano/NANO_1.0.1_x64-setup.exe"
    }
  }
}
```

</div>

3. در یک کمپیوتر آزمایشی از **تنظیمات ← به‌روزرسانی** نسخه جدید را نصب کنید، سپس برای همه منتشر کنید.

کمپیوترهای فروشگاه به‌روزرسانی را **خودکار نصب نمی‌کنند**؛ مدیر در تنظیمات «بررسی به‌روزرسانی» را می‌زند، یادداشت نسخه را می‌بیند و تأیید می‌کند. این کار مانع قطع شدن کار در وسط فروش می‌شود.

### به‌روزرسانی بدون انترنت

فایل `setup.exe` نسخه جدید را با فلش به کمپیوتر ببرید و اجرا کنید. روی نسخه قبلی نصب می‌شود و اطلاعات حفظ می‌گردد.

### ترتیب به‌روزرسانی پایگاه داده آنلاین و کمپیوترها

اگر نسخه جدید فایل تازه‌ای در `supabase/migrations` داشته باشد (در یادداشت انتشار ذکر می‌شود):

1. اول از همه کمپیوترها همگام‌سازی و پشتیبان بگیرید.
2. فایل‌های جدید migration را در Supabase اجرا کنید ([راهنمای پایگاه داده آنلاین](03-server.md)، بخش ۲).
3. سپس کمپیوترها را به‌روز کنید. اگر نسخه پروتکل تغییر کرده باشد، تا وقتی کمپیوتری به‌روز نشده همگام‌سازی آن متوقف است ولی کار و اطلاعات آن محفوظ است.

## ۵. ساخت خودکار با GitHub Actions

در مخزن دو workflow وجود دارد:

- `.github/workflows/ci.yml`: با هر push، آزمون‌های Rust (همراه با PostgreSQL واقعی و توابع Supabase) و آزمون‌ها و ساخت رابط کاربری را اجرا می‌کند.
- `.github/workflows/release.yml`: با ساختن tag به شکل `v1.0.1` (یا اجرای دستی)، روی `windows-latest` فایل‌های MSI و EXE را می‌سازد و به‌صورت پیش‌نویس Release در GitHub قرار می‌دهد.

برای امضای به‌روزرسانی در GitHub این Secretها را تعریف کنید:

| Secret | مقدار |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | محتوای فایل کلید خصوصی |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | رمز کلید |
| `NANO_UPDATER_PUBKEY` | کلید عمومی (اگر آن را در `tauri.conf.json` نگذاشته‌اید) |

اگر این Secretها تعریف نشده باشند، فایل نصب بدون فایل‌های به‌روزرسانی ساخته می‌شود.

آدرس و کلید پیش‌فرض پایگاه داده آنلاین را به‌عنوان **Variable** (نه Secret؛ این مقادیر عمومی‌اند) در **Settings ← Secrets and variables ← Actions ← Variables** تعریف کنید:

| Variable | مقدار |
|---|---|
| `NANO_SUPABASE_URL` | آدرس پروژه، مثلاً `https://abcdefgh.supabase.co` |
| `NANO_SUPABASE_KEY` | کلید publishable یا anon (هرگز service_role) |

</div>
