<div dir="rtl" align="right">

# دليل التثبيت

[English](setup.md) · [الرجوع إلى الصفحة الرئيسية](../README.ar.md)

من البداية حتى أول تلاوة. خصّص بضع دقائق للبناء ولتنزيل حجمه 356 ميجابايت.

## 1. تأكد من جهازك

| المطلوب | السبب |
| --- | --- |
| لينكس 64 بت | النظام الوحيد الذي بُني عليه البرنامج |
| Pango 1.56 أو أحدث | رسم خطوط المصحف |
| Rust 1.92 أو أحدث | بناء البرنامج |
| نحو 1 جيجابايت ذاكرة و3 جيجابايت مساحة | البناء وحساب توقيت الكلمات |
| شاشة ثانية | يُفضّل وجودها، ومع شاشة واحدة تظهر الآيات في نافذة |
| KDE Plasma | للاختصارات العامة فقط |

لا يعمل على ويندوز ولا ماك.

## 2. ثبّت المتطلبات

**Arch وCachyOS وManjaro**

</div>

```sh
sudo pacman -S --needed base-devel git rust gtk4 ffmpeg alsa-lib curl
```

<div dir="rtl" align="right">

**Fedora**

</div>

```sh
sudo dnf install git gcc-c++ rust cargo gtk4-devel alsa-lib-devel openssl-devel ffmpeg-free curl
```

<div dir="rtl" align="right">

**Ubuntu وDebian**

</div>

```sh
sudo apt install git build-essential pkg-config cargo libgtk-4-dev libasound2-dev libssl-dev ffmpeg curl
```

<div dir="rtl" align="right">

ثم تأكد من الإصدارين المهمين:

</div>

```sh
pkg-config --modversion pango   # 1.56 أو أحدث
cargo --version                 # 1.92 أو أحدث
```

<div dir="rtl" align="right">

إن كان Rust وحده قديمًا فثبّت الإصدار الحالي من [rustup.rs](https://rustup.rs). وإن كان Pango قديمًا فتحتاج إلى إصدار أحدث من نظامك.

جُرّبت هذه الأوامر في ديسمبر 2026 على نسخ نظيفة من Arch وFedora 45 وUbuntu 26.04: يُبنى البرنامج ويُثبّت ويحسب توقيت سورة على الثلاثة.
أما نافذة البرنامج نفسها فلم تُستخدم إلا على CachyOS مع KDE Plasma. ولم يُجرّب Debian.

## 3. ثبّت البرنامج

</div>

```sh
git clone https://github.com/abhafez/quran-reader.git
cd quran-reader
./install.sh
```

<div dir="rtl" align="right">

لا يطلب كلمة مرور، ويثبّت داخل مجلدك الشخصي فقط. عندما تظهر كلمة Done ستجد **Quran Reader** في قائمة البرامج:

<img src="../assets/icon.svg" width="96" alt="أيقونة البرنامج: مصحف مفتوح فيه كلمة ذهبية">

## 4. جهّز تسجيلاتك

أنشئ مجلدًا لكل شيخ، وفيه ملف MP3 لكل سورة يبدأ اسمه برقمها:

</div>

```
Quraan/
├── Mishary Alafasy/
│   ├── 001.mp3
│   ├── 002 البقرة.mp3
│   └── …
└── Mahmoud Khalil Al-Hussary (warsh)/
    └── …
```

<div dir="rtl" align="right">

إن كان الشيخ يقرأ برواية ورش أو السوسي فأضف «ورش» أو «السوسي» إلى اسم المجلد.

## 5. اختر المجلد

افتح البرنامج واضغط **Choose folder…**، ثم حدّد المجلد الذي *يحتوي* على مجلدات الشيوخ واضغط **Select**. يتذكره البرنامج في المرات التالية.

![نافذة اختيار المجلد](images/setup-folder.png)

## 6. ابدأ التلاوة

اضغط على الشيخ ثم على السورة. وللبدء من موضع آخر اضغط على الآية، أو اكتب رقمها ثم Enter.

![اختيار الشيخ والسورة والآية](images/picker.png)

عند فتح السورة لأول مرة يحتاج البرنامج إلى ثوانٍ ليحدد مواضع الكلمات، وبعدها يكون الفتح فوريًا.

## 7. اختر شاشة القراءة

تظهر الآيات على الشاشة الأخرى، أي غير التي فيها نافذة الاختيار. إن لم تكن الصحيحة فغيّرها من **Show on**.

![نافذة الاختيار على شاشة والآيات على الأخرى](images/two-screens.png)

## 8. جرّب الاختصارات (KDE Plasma)

يوقف <kbd>Meta</kbd>+<kbd>Ctrl</kbd>+<kbd>Space</kbd> التلاوة ويستكملها من أي برنامج. ولتغيير الاختصارات افتح إعدادات النظام، ثم لوحة المفاتيح، ثم الاختصارات، وابحث عن Quran Reader.

## التحديث

</div>

```sh
cd quran-reader
git pull
./install.sh
```

<div dir="rtl" align="right">

تبقى إعداداتك وتوقيتات الكلمات كما هي.

## الإزالة

</div>

```sh
./uninstall.sh         # البرنامج فقط
./uninstall.sh --all   # ومعه التوقيتات والنموذج والإعدادات
```

<div dir="rtl" align="right">

لا تُمَسّ تسجيلاتك أبدًا.

## حل المشكلات

| ما يظهر لك | الحل |
| --- | --- |
| <code dir="ltr">Please install … first</code> | ثبّت الأداة المذكورة بأمر الخطوة 2 |
| <code dir="ltr">rustc … is not supported</code> | إصدار Rust قديم، استخدم [rustup.rs](https://rustup.rs) |
| <code dir="ltr">version '>= 1.56'</code> | إصدار Pango قديم، تحتاج إلى إصدار أحدث من النظام |
| <code dir="ltr">Could not find directory of OpenSSL installation</code> | ثبّت <code dir="ltr">openssl-devel</code> على Fedora أو <code dir="ltr">libssl-dev</code> على Ubuntu وDebian |
| <code dir="ltr">No recordings found</code> | حدّد المجلد الذي يحتوي على الشيوخ، وتأكد أن أسماء الملفات تبدأ برقم السورة |
| <code dir="ltr">the alignment model is missing</code> | شغّل <code dir="ltr">./install.sh</code> مرة أخرى |
| <code dir="ltr">Already used by another app</code> | اختر اختصارات أخرى كما في الخطوة 8 |
| اختصار لا يعمل ولا تظهر رسالة | قد يكون جزءًا من اختصار آخر، فمثلًا Alt+Space كثيرًا ما يبدّل لغة لوحة المفاتيح |
| النص المعروض برواية أخرى | اكتب الرواية في اسم المجلد كما في الخطوة 4 |

ما زالت المشكلة قائمة؟ [أخبرنا](https://github.com/abhafez/quran-reader/issues/new/choose).

</div>
