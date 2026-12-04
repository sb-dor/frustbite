# frustbite: руководство разработчика

English version: [DEVELOPER_GUIDE.md](DEVELOPER_GUIDE.md).

Это руководство для тех, кто пишет на Dart/Flutter, но **не знает Rust** и никогда
не подключал нативный код к Dart. Прочитав его, вы будете понимать, как устроен
frustbite целиком: что делает Rust-ядро, как Dart его вызывает, откуда в
приложении берётся библиотека, как всё это собирается, тестируется и выпускается.

Сначала идёт общая картина, потом основы Rust и FFI, потом каждый слой
проекта по отдельности, потом готовые рецепты для типичных задач.

---

## Содержание

1. [Общая картина за 2 минуты](#1-общая-картина-за-2-минуты)
   - [1.1. Зачем нужен frustbite](#11-зачем-нужен-frustbite)
   - [1.2. Форматы звука: WAV, FLAC, Opus, MP3, AAC](#12-форматы-звука-wav-flac-opus-mp3-aac)
2. [Минимум Rust, который нужен для этого проекта](#2-минимум-rust-который-нужен-для-этого-проекта)
3. [Как Dart разговаривает с Rust (FFI)](#3-как-dart-разговаривает-с-rust-ffi)
4. [Один вызов от начала до конца: `decode()`](#4-один-вызов-от-начала-до-конца-decode)
5. [Build hooks: откуда приложение берёт библиотеку](#5-build-hooks-откуда-приложение-берёт-библиотеку)
6. [Карта репозитория](#6-карта-репозитория)
7. [Rust-ядро по модулям](#7-rust-ядро-по-модулям)
8. [Dart-пакет по файлам](#8-dart-пакет-по-файлам)
9. [Веб: тот же Rust, но в WebAssembly](#9-веб-тот-же-rust-но-в-webassembly)
10. [Сборка под 12 платформ](#10-сборка-под-12-платформ)
11. [Тесты и проверки](#11-тесты-и-проверки)
12. [Рецепты](#12-рецепты)
13. [Релиз и публикация](#13-релиз-и-публикация)
14. [Частые проблемы и отладка](#14-частые-проблемы-и-отладка)
15. [Словарь терминов](#15-словарь-терминов)
16. [Что почитать дальше](#16-что-почитать-дальше)

---

## 1. Общая картина за 2 минуты

frustbite — это Dart-пакет, который читает и редактирует аудиофайлы. Он
читает информацию о файле, теги, обложку, волну (waveform) и «сырой» звук
(PCM). Он умеет обрезать, склеивать, микшировать, делать фейды,
нормализовать, менять частоту и сохранять результат в WAV, FLAC или Opus, а ещё
записывать теги и обложку — и в файлы, которые сохраняет сам, и в уже готовые. Вся тяжёлая работа
(разбор форматов, декодирование и редактирование) написана на **Rust**, потому
что это гораздо быстрее чистого Dart.

**Чего frustbite не делает** (это же написано в README на pub.dev, в разделе
«What frustbite does not do»):

- **не воспроизводит звук.** Для этого берут пакет-плеер (`audioplayers`,
  `just_audio`, `media_kit`) и отдают ему байты из `toWav()`. Так на iOS
  играют даже Opus и Vorbis, которые система сама не умеет;
- не записывает звук с микрофона;
- не пишет MP3 и AAC: на выходе WAV, FLAC или Opus (теги готовых файлов MP3 и
  AAC менять можно). Почему так и что дальше — в разделе 1.2;
- не открывает URL: файл нужно сначала скачать самому.

Сам пакет не зависит от других Dart-пакетов, и так должно остаться. Свой
плеер в будущем появится **отдельным пакетом** (например `frustbite_player`)
на том же Rust-ядре. Он записан в `docs/ROADMAP.md` и не должен тянуть
зависимости в `frustbite`.

```text
┌──────────────────────── Ваше Flutter / Dart приложение ────────────────────────┐
│                                                                                │
│   final audio = Frustbite.fromFile('song.mp3');                                │
│   audio.info / audio.tags / audio.waveform() / audio.decode() / audio.edit()   │
│                                                                                │
└───────────────────────────────┬────────────────────────────────────────────────┘
                                │  обычный Dart API (lib/frustbite.dart)
┌───────────────────────────────▼────────────────────────────────────────────────┐
│ Dart-пакет  packages/frustbite                                                 │
│   Frustbite (frustbite_base.dart)                                              │
│        │                                                                       │
│        ├── backend_native.dart ── dart:ffi ──┐   (Android, iOS, macOS,         │
│        │                                     │    Linux, Windows)              │
│        └── web/backend_web.dart ── JS ───────┼──┐ (браузер)                    │
└──────────────────────────────────────────────┼──┼──────────────────────────────┘
                                               │  │
                        C ABI (функции frustbite_*)  WebAssembly (те же функции)
                                               │  │
┌──────────────────────────────────────────────▼──▼──────────────────────────────┐
│ Rust-ядро  native/  →  libfrustbite.dylib / .so / frustbite.dll / .wasm        │
│   ffi.rs  →  probe, decode, waveform, tags, edit, wav, silence, encode,        │
│              tag_write, caf_tags (.rs)                                         │
│                 │                                                              │
│                 └── библиотеки: symphonia, opus-pure, libflac-rs, lofty, rubato│
└────────────────────────────────────────────────────────────────────────────────┘
```

Три главные идеи:

1. **Rust компилируется в обычную нативную библиотеку** (`.so`, `.dylib`, `.dll`)
   и выставляет наружу функции в стиле языка C: `frustbite_open_memory`,
   `frustbite_decode` и так далее.
2. **Dart вызывает эти функции через `dart:ffi`.** FFI означает Foreign Function Interface,
   то есть «интерфейс к чужим функциям». Обёртки над ними генерируются автоматически.
3. **Build hook** (`hook/build.dart`) при сборке приложения кладёт нужную
   библиотеку в приложение. Готовые бинарники лежат прямо в пакете, а если
   нужного нет, hook собирает его из исходников через `cargo`.

### 1.1. Зачем нужен frustbite

То же самое по-английски есть в README пакета, раздел «Why frustbite».

Проиграть звук во Flutter легко. А вот сделать с ним что-то ещё трудно:
узнать длительность и теги, нарисовать волну, обрезать, перевести в другой
формат. Раньше для этого почти всегда брали FFmpeg:

- **FFmpegKit**, обычная обёртка FFmpeg для Flutter, закрыт в 2025 году
  (остались форки сообщества);
- FFmpeg добавляет к приложению десятки мегабайт, не работает в браузере, а
  его лицензия LGPL или GPL;
- другой путь — свой плагин на каждую задачу, часто только для Android и iOS.

frustbite делает всё это одним пакетом:

- один Dart API на Android, iOS, macOS, Windows, Linux и в браузере;
- нативная библиотека около 2–4 МБ на платформу;
- лицензия MIT и никаких зависимостей от других Dart-пакетов;
- чистый Dart, поэтому работает и на сервере, и в CLI, не только во Flutter.

Коротко: **«ffmpeg для Dart» без ffmpeg**.

Где это реально нужно:

| Задача | Что даёт frustbite |
|---|---|
| Голосовые сообщения в мессенджере | волна для «полосок», длительность |
| Подкаст- или музыкальное приложение | теги, обложка, длительность без воспроизведения; волна для перемотки |
| Распознавание речи (Whisper и подобные) | им нужен WAV 16 кГц моно: `edit().toMono().resample(16000).toWav()` |
| Обрезка перед загрузкой (соцсети, рингтоны) | trim, фейды, нормализация прямо на устройстве |
| Аудиоредактор | склейка с кроссфейдом, микс, удаление тишины |
| Opus или Vorbis на iOS | перевести в WAV и отдать любому плееру: iOS их из Ogg/WebM сам не играет |
| Обработка на сервере | тот же код в Dart-бэкенде |

### 1.2. Форматы звука: WAV, FLAC, Opus, MP3, AAC

То же по-английски есть в README пакета, раздел «Output formats: WAV, FLAC,
Opus, MP3 and AAC». **Читать** frustbite умеет все эти форматы. **Сохранять**
умеет в WAV, FLAC и Opus (`encode` и `saveAs`); MP3 и AAC не пишет.

| Формат | Сжатие | Минута стерео | Качество | Играет везде? |
|---|---|---|---|---|
| **WAV** | нет | около 10 МБ | оригинал | да |
| **FLAC** | без потерь | около 5–6 МБ | оригинал | почти везде |
| **MP3** | с потерями | около 1 МБ (128 kbps) | хорошее | да |
| **AAC** | с потерями | около 1 МБ | лучше MP3 | да |
| **Opus** | с потерями | около 0,2–0,7 МБ | лучшее на килобайт | Android, браузеры, большинство приложений; на Apple в файле CAF |

**WAV** — звук без сжатия. В файле заголовок на 44 байта («стерео, 44100 Гц,
16 бит»), а за ним просто числа подряд: левый, правый, левый, правый… По
44 100 пар на каждую секунду, и каждое число — громкость в крошечную долю
секунды.

```text
┌──────────────────────┬──────────────────────────────────────────┐
│ заголовок, 44 байта  │ звук: числа подряд                       │
│ «стерео, 44100 Гц,   │ левый, правый, левый, правый, …          │
│  16 бит»             │ (44 100 пар чисел на каждую секунду)     │
└──────────────────────┴──────────────────────────────────────────┘
```

- **16-битный WAV играет почти везде:**
  - iPhone, Android, macOS, Windows, Linux;
  - все браузеры;
  - `audioplayers`, `just_audio`, `media_kit`.

  Его `toWav()` и `saveWav()` пишут по умолчанию (`WavFormat.pcm16`).
  24-битный и float WAV — студийные форматы, и в простых плеерах или на старых
  устройствах они иногда не играют.
- **MP3 в WAV** переводится одной строкой:
  `Frustbite.fromFile('song.mp3').saveWav('song.wav')`. Так же работает любой
  формат, который frustbite читает. Качество при этом **не улучшится**: что
  MP3 потерял при сжатии, того уже нет. А файл станет примерно в 10 раз больше.
  Поэтому WAV хорош как промежуточный шаг: отдать плееру, скормить модели
  речи, сохранить результат редактирования без новых потерь.

**FLAC** — «WAV в ZIP-архиве»: сжатие без потерь. Файл примерно вдвое меньше
WAV, а при распаковке получаются бит в бит те же числа. Используется для
музыки в высоком качестве (Qobuz, Tidal, Bandcamp) и архивов. Играет на
Android, Windows, Linux, macOS, на iOS с iOS 11 и во всех основных браузерах.

**Opus** — современное сжатие с потерями, сделанное для интернета (2012).
Лучшее качество на килобайт: при 64–96 kbps он звучит примерно как MP3 при
128 kbps и выше, а речь разборчива уже на 16–24 kbps. Используется в
голосовых WhatsApp и Telegram, в звонках Discord, Zoom и WebRTC, в звуке
YouTube. Формат свободный, без патентов. Минус: Apple играет его только
в некоторых контейнерах. frustbite пишет Opus в двух: **Ogg** (стандартный:
Android, браузеры, Telegram, WhatsApp, VLC) и **CAF** (контейнер Apple; играет
на iPhone через все API). Подробности в разделе 8.1.

**Почему сначала WAV:**

1. **Кодер не нужен.** Запись WAV сделана вручную в `native/src/wav.rs`:
   около 130 строк кода без тестов, без единой зависимости. Решение E-C в
   `docs/DECISIONS.md`.
2. **Нет потерь.** Результат можно редактировать и пересохранять сколько
   угодно раз, он не портится. Поэтому `render()` держит результат в памяти
   как float32 WAV (решение E-B), и все методы `Frustbite` работают на нём
   без отдельного типа.
3. **Играет везде.** Отсюда и совет в README: для воспроизведения отдавайте
   плееру `toWav()`.

Минусы WAV: большой размер и предел в 4 ГБ (около 6,7 часа стерео в 16 битах).
Поэтому операции, которые раздули бы результат сверх предела, падают с
`InvalidParameter` ещё до выделения памяти (решение E-H).

**Почему нельзя сохранять в MP3 или AAC:**

1. **Кодер сложно написать.** Чтобы *прочитать* формат, нужен декодер, а он
   уже есть (symphonia). Чтобы *сохранить*, нужен кодер, а это намного
   сложнее: он моделирует слух человека и выбрасывает то, что не слышно. LAME,
   эталонный кодер MP3, доводили больше 20 лет.
2. **Готовые кодеры не проходят правила ядра.** Зависимости должны быть на
   чистом Rust, чтобы ядро собиралось под 12 платформ и в wasm, и с лицензией
   MIT, Apache, BSD, Zlib или MPL (см. `AGENTS.md`). Что есть сейчас:

   | Формат | Кодер | Язык | Лицензия | Проблема |
   |---|---|---|---|---|
   | MP3 | LAME | C | LGPL | C не собрать в wasm; LGPL неудобна, особенно на iOS |
   | MP3 | `shine-rs` | Rust | LGPL | лицензия; качество хуже LAME |
   | MP3 | `rusty_mp3` | Rust | ? | новый, зрелость неизвестна |
   | AAC | `fdk-aac` | C | своя, несвободная | C и лицензия |
   | AAC | `libxaac` | C | Apache | C, в wasm не собрать |
   | AAC | на чистом Rust | — | — | зрелого нет |

3. **Патенты.** У MP3 они истекли в 2017 году, формат свободен, проблема
   только в кодере. AAC до сих пор лицензируют через патентный пул, так что
   с ним рискованнее.

**Что сделано и что дальше.** Сначала FLAC и Opus (этап 3, кодеры; решения
W-A…W-H в `docs/DECISIONS.md`): `libflac-rs` для FLAC (BSD-3) и `opus-pure`,
который уже наш декодер, для Opus. Оба проверены на пробном прогоне: они
собираются в wasm, а качество Opus на уровне эталонного libopus. Они сидят за
уже существующими features `flac` и `opus`, так что каждый по-прежнему собирает
только нужное. MP3 добавим, когда появится
зрелый кодер на Rust. AAC, скорее всего, через системные кодеры (Apple
AudioToolbox, Android MediaCodec, Windows Media Foundation), но на Linux такого
нет, и «одинаково везде» уже не получится. Пока приложение может взять WAV из
frustbite и сжать его системным кодером или другим пакетом.

**Теги (вторая половина этапа 3; решения T-A…T-K).** frustbite записывает теги
без перекодирования: в файлы, которые сохраняет, и в уже готовые файлы MP3, AAC,
MP4/M4A, FLAC, Ogg, WAV и Opus CAF. Кодер для этого вообще не нужен, нужны
только форматы тегов, а их уже умеет писать `lofty`; чанк `info` в CAF —
наш собственный код. Как это устроено — в разделе 8.1.

---

## 2. Минимум Rust, который нужен для этого проекта

Писать на Rust с нуля не нужно. Достаточно уметь **читать** код проекта и делать
небольшие правки. Ниже только то, что реально встречается в frustbite.

### 2.1. Инструменты

| Что | Аналог в Dart | Зачем |
|---|---|---|
| `rustup` | установщик Flutter SDK | ставит компилятор Rust и платформы |
| `cargo` | `dart` / `pub` | сборка, тесты, зависимости |
| `Cargo.toml` | `pubspec.yaml` | описание крейта и зависимостей |
| `Cargo.lock` | `pubspec.lock` | точные версии зависимостей |
| крейт (crate) | пакет | единица кода |
| crates.io | pub.dev | репозиторий пакетов |
| `rust-toolchain.toml` | `.fvmrc` | фиксирует версию Rust (у нас 1.100.0) |
| `cargo clippy` | `dart analyze` | линтер |
| `cargo fmt` | `dart format` | форматирование |
| `cargo test` | `dart test` | тесты |

Установка (один раз):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Потом откройте новый терминал. Нужную версию Rust и все платформы `rustup`
сам поставит из `native/rust-toolchain.toml`, как только вы запустите `cargo` в
папке `native/`.

### 2.2. Наш `Cargo.toml` по строчкам

```toml
[package]
name = "frustbite"
version = "0.2.2"
edition = "2024"

[lib]
crate-type = ["staticlib", "cdylib"]   # cdylib = динамическая библиотека для FFI

[dependencies]
symphonia = { version = "=0.6.1", ... } # "=" значит ровно эта версия
opus-pure = { version = "=0.2.5", optional = true }
lofty = "0.25.5"                        # без "=" значит совместимые 0.25.x

[features]                              # «выключатели» частей кода
default = ["mp3", "aac", "alac", "flac", "vorbis", "opus", "wav"]
mp3 = ["symphonia/mp3"]
...
```

- **`cdylib`** — именно та динамическая библиотека (`libfrustbite.so` и т.п.),
  которую загружает Dart.
- **features** — это условная компиляция. Если собрать с
  `--no-default-features --features mp3,wav`, в библиотеку попадут только
  эти два кодека. В Dart им соответствует настройка `formats: [mp3, wav]`.
- **Почему `=0.6.1`.** В symphonia 0.6.1 есть баг с длительностью mp3, и наш код
  обходит его (`probe.rs`). Если symphonia обновится и баг исправят, обход
  посчитает дважды, поэтому версия зафиксирована жёстко.

### 2.3. Конструкции Rust, которые вы увидите

```rust
// Функция. Тип после ":" , возвращаемый тип после "->".
fn add(a: u32, b: u32) -> u32 { a + b }

// Result: либо Ok(значение), либо Err(ошибка). Аналог "значение или исключение".
fn open(path: &str) -> Result<Audio, FrustbiteErrorCode> { ... }

// "?" после вызова: если там Err, сразу вернуть его из текущей функции.
let info = audio.info()?;

// Option: Some(x) или None. Аналог nullable (T?) в Dart.
let cover: Option<Cover> = ...;

// match: как switch/pattern matching в Dart 3.
match result {
    Ok(audio) => ...,
    Err(code) => code,
}

// &x — «ссылка» (одолжить, не забирая владение). &mut x — изменяемая ссылка.
fn info(&self) -> ...    // метод, который только читает объект

// Box::new(x) — положить значение в кучу. Box::into_raw — отдать «голый» указатель
// наружу (в Dart), и Rust перестаёт сам за ним следить.
let ptr = Box::into_raw(Box::new(audio));
```

**Владение (ownership).** Это главное отличие Rust от Dart. В Rust нет сборщика
мусора. У каждого значения ровно один «владелец», и когда владелец исчезает,
память сразу освобождается. Поэтому в FFI так важно, **кто** освобождает
память. Подробно об этом в разделе 3.4.

**`unsafe`.** Обычный Rust не даёт работать с «голыми» указателями. На границе
с Dart без этого не обойтись, и такой код помечается словом `unsafe`. Это не
значит «опасно и плохо». Это значит «здесь программист сам гарантирует
правильность». Весь `unsafe` в проекте живёт в `ffi.rs` и `wasm_alloc.rs`.

**Паника (panic).** Это аварийная остановка, как необработанное исключение. Если
паника «вылетит» из Rust в Dart, приложение упадёт. Поэтому в `ffi.rs` каждая
функция обёрнута в `guarded(...)`: она ловит панику через `catch_unwind` и
возвращает код ошибки `Unknown`. Чтобы это работало, в release-профиле стоит
`panic = "unwind"` (решение R10 в `docs/DECISIONS.md`).

### 2.4. Тесты в Rust

Тесты лежат прямо в файлах модулей, в блоке `#[cfg(test)] mod tests { ... }`:

```rust
#[test]
fn info_wav() {
    let info = open("tone.wav").info().unwrap();
    assert_eq!(info.sample_rate, 44100);
}
```

Запуск: `cd native && cargo test`. Атрибут `#[cfg(feature = "mp3")]` над тестом
означает «компилировать этот тест, только если включён кодек mp3».

---

## 3. Как Dart разговаривает с Rust (FFI)

### 3.1. Почему именно «C ABI»

У Dart и Rust разное представление строк, списков и объектов. Но оба умеют
говорить на общем «языке» — **C ABI**: соглашении о том, как передавать числа и
указатели между функциями. Поэтому наружу Rust выставляет функции в стиле C:

```rust
#[unsafe(no_mangle)]             // сохранить имя функции как есть
pub unsafe extern "C" fn frustbite_abi_version() -> u32 { ... }
```

- `extern "C"` — вызывать по правилам C.
- `#[unsafe(no_mangle)]` — не «искажать» имя, чтобы Dart нашёл функцию именно
  как `frustbite_abi_version`.

Через такую границу проходят **только простые типы**: целые числа, `f32`,
`bool`, указатели и структуры из этих типов (`#[repr(C)]`). Строки, списки и
объекты передаются как «указатель плюс длина».

### 3.2. Правила нашего ABI

Все функции `frustbite_*` следуют одним правилам. Они описаны в
`native/include/frustbite.h` и в комментариях `ffi.rs`:

1. **Функция возвращает код ошибки** (`FrustbiteErrorCode`): `0` = Success,
   `1` InvalidPath, `2` UnsupportedFormat, `3` DecodingError, `4` IoError,
   `5` InvalidPointer, `6` InvalidParameter, `7` EncodingError (кодер не
   справился), `99` Unknown.
2. **Результаты возвращаются через out-параметры**, то есть указатели, куда Rust
   записывает ответ. Пишет он их **только при Success**.
3. **Аудио-объект — это непрозрачный указатель** `FrustbiteAudio*` (handle). Dart
   не знает, что внутри. Он только передаёт этот handle обратно в функции и в
   конце вызывает `frustbite_free(handle)`.
4. **Буферы, которые выделил Rust, освобождает тоже Rust**, через
   `frustbite_free_f32(ptr, len)` или `frustbite_free_bytes(ptr, len)`. Длина
   передаётся та же, что вернулась.
5. **Версия ABI.** `frustbite_abi_version()` возвращает число (сейчас `4`). Dart
   сверяет его со своим `frustbiteAbiVersion` в `lib/src/abi.dart`. Если числа не
   совпали, бинарник не от этой версии пакета, и Dart бросает `StateError`.

Все экспортируемые функции:

| Функция | Что делает |
|---|---|
| `frustbite_abi_version` | версия ABI |
| `frustbite_open_memory(data, len, format, out)` | открыть аудио из байтов (байты копируются) |
| `frustbite_open_file(path, format, out)` | открыть файл (нет в wasm) |
| `frustbite_free(audio)` | освободить handle |
| `frustbite_get_info(audio, out_info)` | заполнить структуру `FrustbiteAudioInfo` |
| `frustbite_source_byte_length(audio)` | сколько байт держит handle (для финализатора) |
| `frustbite_decode(audio, out_samples, out_len, out_rate, out_channels)` | весь PCM |
| `frustbite_waveform(audio, buckets, mode, per_channel, out, out_len)` | волна |
| `frustbite_free_f32(ptr, len)` | освободить буфер float |
| `frustbite_get_tags_json(audio, out, out_len)` | теги как UTF-8 JSON |
| `frustbite_get_cover(audio, out, out_len, out_mime, out_mime_len)` | обложка и её MIME |
| `frustbite_free_bytes(ptr, len)` | освободить байтовый буфер |
| `frustbite_render(audio, sources, sources_len, ops, ops_len, out)` | применить шаги редактирования (JSON) и вернуть новый handle |
| `frustbite_render_wav(audio, sources, sources_len, ops, ops_len, format, …)` | то же, но вернуть байты WAV |
| `frustbite_render_encoded(audio, sources, sources_len, ops, ops_len, output, output_len, …)` | то же, но вернуть байты файла WAV, FLAC или Opus; `output` — настройки в JSON |
| `frustbite_write_tags(src, src_len, request, request_len, cover, cover_len, out, out_len)` | вернуть байты целого аудиофайла с новыми тегами; `request` — JSON, `cover` — байты картинки |
| `frustbite_write_tags_file(src_path, dst_path, request, request_len, cover, cover_len)` | то же для файла, атомарно записанного в `dst_path` (может совпадать с `src_path`); нет в wasm |
| `frustbite_detect_silence(audio, threshold_db, min_duration_ms, out, out_len)` | найти паузы (пары начало/конец в микросекундах) |
| `frustbite_free_u64(ptr, len)` | освободить буфер `u64` (результат `detect_silence`) |
| `frustbite_alloc` / `frustbite_dealloc` | только wasm: выделение памяти для веба |

### 3.3. Откуда Dart знает эти функции: генерация биндингов

Писать объявления руками не нужно, их генерирует цепочка из двух инструментов:

```text
native/src/ffi.rs ──cbindgen──► native/include/frustbite.h ──ffigen──► lib/src/bindings/bindings.dart
                                 (C-заголовок)                         (Dart-объявления @Native)
                                                                   └──► lib/src/enums.dart (общие enum)
```

Обе генерации запускает одна команда:

```bash
cd packages/frustbite && dart tool/generate_bindings.dart   # нужен: cargo install cbindgen
```

В результате получается вот такой Dart-код:

```dart
@ffi.Native<ffi.Uint32 Function()>(isLeaf: true)
external int frustbite_abi_version();
```

`@ffi.Native` говорит: «эта функция лежит в нативном ассете пакета
`package:frustbite/src/bindings/bindings.dart`». Какой именно файл
(`libfrustbite.dylib` и т.п.) стоит за этим ассетом, решает build hook
(раздел 5).

> ⚠️ **Никогда не редактируйте вручную** `bindings.dart`, `enums.dart`,
> `frustbite.h`. Меняйте Rust и перегенерируйте.

`isLeaf: true` — оптимизация для очень коротких функций: вызов дешевле, но
внутри нельзя долго работать. Список таких функций задан в
`tool/generate_bindings.dart` (`_leafSymbols`). Тяжёлые функции вроде `decode`
и `waveform` в нём не стоят.

### 3.4. Память: кто выделил, тот и освобождает

Это самое важное правило FFI. В нашем проекте оно выглядит так:

| Что | Кто выделяет | Кто освобождает | Как |
|---|---|---|---|
| входные байты для `open_memory` | Dart (`calloc`/`arena`) | Dart | автоматически в `ffi.using` |
| handle `FrustbiteAudio*` | Rust (`Box::into_raw`) | Rust | `frustbite_free`: явно в `dispose()` или финализатором |
| буфер PCM/волны | Rust | Rust | `frustbite_free_f32` сразу после копирования в Dart |
| JSON тегов, обложка, MIME, байты файла с новыми тегами | Rust | Rust | `frustbite_free_bytes` сразу после копирования |

Схема, которую Dart-код повторяет всегда одинаково:

```text
1. выделить место под out-параметры (arena)
2. вызвать frustbite_xxx(..., &out_ptr, &out_len)
3. проверить код ошибки → при ошибке бросить исключение
4. СКОПИРОВАТЬ данные из out_ptr в Dart-список (Float32List.fromList(...))
5. в finally: frustbite_free_xxx(out_ptr, out_len)
```

Почему мы копируем, а не «смотрим» на память Rust через `asTypedList`? Так у
данных один владелец, их невозможно случайно использовать после освобождения,
а код одинаково работает и на вебе.

### 3.5. Финализатор: страховка, если забыли `dispose()`

`BackendAudio` (`lib/src/backend_native.dart`) регистрирует
`NativeFinalizer(frustbite_free)`. Если объект собрал сборщик мусора, а
`dispose()` так и не вызвали, Dart сам вызовет `frustbite_free`. Но это
**страховка**, а не основной путь: правильнее всегда вызывать `dispose()`.

`externalSize` подсказывает сборщику мусора, сколько нативной памяти держит
объект. Для `fromMemory` это размер байтов, для `fromFile` — 0: файл читается
с диска, а в памяти handle его не держит.

---

## 4. Один вызов от начала до конца: `decode()`

Проследим, что происходит, когда вы пишете `audio.decode()`.

**Шаг 1. Публичный API** (`lib/src/frustbite_base.dart`).

```dart
AudioPcm decode() {
  _checkDisposed();          // StateError, если уже вызвали dispose()
  return _backend.decode();  // backend_native или backend_web
}
```

**Шаг 2. Нативный бэкенд** (`lib/src/backend_native.dart`).

```dart
AudioPcm nativeDecode(int address) => ffi.using((arena) {
  final out = arena<ffi.Pointer<ffi.Float>>();   // сюда Rust запишет указатель
  final outLen = arena<ffi.Size>();
  final rate = arena<ffi.Uint32>();
  final channels = arena<ffi.Uint32>();
  checkError(frustbite_decode(handle, out, outLen, rate, channels));  // ← вызов в Rust
  final samples = _copyFloats(out.value, outLen.value);  // копия + frustbite_free_f32
  return AudioPcm(samples, rate.value, channels.value);
});
```

**Шаг 3. Граница FFI** (`native/src/ffi.rs`).

```rust
pub unsafe extern "C" fn frustbite_decode(audio, out_samples, out_len, ...) -> FrustbiteErrorCode {
    guarded(|| {                                   // паника → Unknown
        if audio.is_null() || ... { return InvalidPointer; }
        match unsafe { &*audio }.decode() {        // обычный Rust-метод
            Ok(decoded) => {
                let ptr = Box::into_raw(decoded.samples.into_boxed_slice());
                unsafe { out_samples.write(ptr); out_len.write(len); ... }
                Success
            }
            Err(code) => code,
        }
    })
}
```

**Шаг 4. Ядро** (`native/src/decode.rs`). `PacketDecoder` открывает поток
заново, читает контейнер пакет за пакетом через **symphonia**, декодирует каждый
пакет и складывает float-отсчёты в один `Vec<f32>`. Отсчёты перемежаются по
каналам: L, R, L, R…

**Шаг 5. Обратно в Dart.** `checkError` превращает код ошибки в исключение
(`UnsupportedFormatException` и т.д., см. `frustbite_exception.dart`). При
Success `_copyFloats` копирует отсчёты в `Float32List` и сразу вызывает
`frustbite_free_f32`.

**Асинхронный вариант `decodeAsync()`** делает то же самое, но внутри
`Isolate.run(...)`, то есть в отдельном потоке Dart, чтобы не тормозил UI. В
isolate нельзя передать Dart-объект с финализатором, поэтому туда передаётся
только **адрес handle** (`int`). Пока операция идёт, счётчик `_busy` не даёт
вызвать `dispose()`: это защита от «освободили память, пока ей пользуются».

---

## 5. Build hooks: откуда приложение берёт библиотеку

### 5.1. Что такое hook

**Build hook** — это файл `hook/build.dart` в пакете. Dart и Flutter
**автоматически** запускают его при `dart run`, `dart test`, `flutter run`
и `flutter build` для каждой целевой платформы. Его задача — сказать
инструментам: «для платформы X возьми вот этот файл библиотеки». Механизм
называется *native assets* (пакеты `hooks` и `code_assets`).

```text
flutter build macos
   └─ для каждой архитектуры (arm64, x86_64) запускает hook/build.dart
        └─ hook добавляет CodeAsset(file: .../libfrustbite.dylib)
   └─ Flutter кладёт библиотеку в приложение (на Apple: в .framework)
```

### 5.2. Порядок выбора библиотеки

Логика разложена по `hook/build.dart`, `lib/src/hook/resolve.dart` и
`lib/src/hook/local_build.dart`:

```text
1. user_define `library: путь`  ──► взять этот файл как есть (без проверки хеша)
2. user_define `source`:
     none      ──► ничего не добавлять (приложение упадёт при первом вызове)
     prebuilt  ──► только готовый бинарник из пакета, иначе ошибка
     build     ──► только cargo build
     auto (по умолчанию):
        ├─ есть prebuilt/<os>-<arch>[-sim]/<файл> ? ──► проверить sha256 по checksums.json ──► взять
        ├─ есть исходники Rust (rust/ или ../../native/) и cargo ? ──► собрать
        └─ иначе ──► понятная StateError со списком вариантов
3. `formats: [...]` ──► то же, что source: build (готовый бинарник содержит все кодеки)
4. `local_build: true` ──► то же, что source: build (так настроен сам репозиторий)
```

Настройки пишутся в `pubspec.yaml` **приложения**:

```yaml
hooks:
  user_defines:
    frustbite:
      source: auto                 # или prebuilt / build / none
      # source: {default: prebuilt, linux: build}   # по-разному для ОС
      # formats: [mp3, opus]       # свой набор кодеков (нужен Rust)
      # library: path/to/libfrustbite.dylib        # свой файл
```

### 5.3. Что лежит в опубликованном пакете

```text
frustbite-0.2.2 (на pub.dev)
├─ lib/ hook/ bin/ …            Dart-код, hook и setup_web
├─ prebuilt/
│  ├─ android-arm/libfrustbite.so
│  ├─ android-arm64/libfrustbite.so
│  ├─ … (всего 12 папок)
│  ├─ windows-x64/frustbite.dll
│  ├─ web/frustbite.wasm        для веба; его копирует dart run frustbite:setup_web
│  └─ checksums.json            {"android-arm/libfrustbite.so": "<sha256>", …}
└─ rust/                        копия native/ для сборки из исходников
   ├─ Cargo.toml, Cargo.lock, build.rs, src/
   ├─ rust-toolchain.toml       (облегчённый: только канал + minimal)
   └─ cargo-config.toml         (Windows +crt-static; pub выкидывает скрытые .cargo/)
```

Важные детали:

- **Одно имя файла на всех архитектурах.** На всех платформах файл называется
  одинаково, а различаются только папки. Если бы имена отличались, Flutter при
  universal-сборке macOS/iOS-симулятора ругался бы на разные имена фреймворков.
- **Проверка sha256.** Если файл в pub-кэше испорчен или подменён, сборка падает
  с ошибкой `checksum mismatch` и такой файл не загружается.
- **Кэш cargo** хранится отдельно для каждой версии Android NDK API и каждой
  минимальной версии iOS/macOS. Cargo не замечает их смену сам, и без этого мог
  бы подсунуть старую сборку.
- **Поиск cargo.** Hook ищет cargo в PATH, потом в `$CARGO_HOME/bin`, потом в
  `~/.cargo/bin`. Последнее нужно, когда Xcode или Android Studio запущены из Dock и не
  видят ваш PATH.

---

## 6. Карта репозитория

```text
frustbite/
├─ native/                         ← Rust-ядро (крейт frustbite)
│  ├─ Cargo.toml, Cargo.lock       зависимости, features (кодеки), release-профиль
│  ├─ rust-toolchain.toml          Rust 1.100.0 + все целевые платформы
│  ├─ build.rs                     флаги линковщика (Android 16 КБ, Apple @rpath, Linux)
│  ├─ .cargo/config.toml           Windows: статическая C-библиотека (+crt-static)
│  ├─ cbindgen.toml                настройки генерации C-заголовка
│  ├─ include/frustbite.h          сгенерированный C-заголовок
│  ├─ RESEARCH.md                  почему выбран opus-pure
│  ├─ tool/third_party_licenses.py генерация THIRD_PARTY_LICENSES.md
│  └─ src/                         модули ядра (раздел 7)
├─ packages/
│  ├─ frustbite/                   ← публикуемый Dart-пакет
│  │  ├─ hook/build.dart           build hook (раздел 5)
│  │  ├─ bin/setup_web.dart        dart run frustbite:setup_web (раздел 9)
│  │  ├─ lib/frustbite.dart        публичные экспорты
│  │  ├─ lib/src/                  реализация (раздел 8)
│  │  ├─ tool/                     build.dart, build_wasm.dart, generate_bindings.dart,
│  │  │                            stage_package.dart, check_pubignore.dart,
│  │  │                            memory_check.dart, generate_fixtures.sh
│  │  ├─ test/                     тесты + test/fixtures/ (сгенерированные CC0 аудио)
│  │  └─ example/                  пример CLI
│  ├─ benchmark/                   сравнение с другими Dart-пакетами
│  └─ showcase/                    Flutter-приложение-демо с редактором (раздел 8.2)
├─ tool/verify_native.sh           проверка каждого бинарника в CI
├─ docs/                           сайт документации (Blume), DECISIONS.md, ROADMAP.md
├─ .github/workflows/              ci.yaml, build_release.yaml, docs.yaml
├─ mise.toml                       короткие команды (необязательно)
├─ AGENTS.md, CONTRIBUTING.md      правила и команды
└─ pubspec.yaml                    pub workspace + local_build: true для разработки
```

---

## 7. Rust-ядро по модулям

Все файлы лежат в `native/src/`.

| Файл | Ответственность |
|---|---|
| `lib.rs` | подключает модули: точка входа крейта |
| `error.rs` | enum `FrustbiteErrorCode` (коды ошибок ABI) |
| `ffi.rs` | **все** `extern "C"` функции: проверки указателей, `guarded`, out-параметры |
| `source.rs` | `AudioSource`: из памяти (`Arc<[u8]>`) или из файла (путь); на каждую операцию открывает поток заново |
| `probe.rs` | определение формата и кодека, `FrustbiteAudio` (handle), `FrustbiteAudioInfo`, подсчёт длительности, обход бага mp3 |
| `codecs.rs` | реестр декодеров symphonia + наш opus; определение HE-AAC (не поддерживается) |
| `opus.rs` | декодер Opus на базе `opus-pure`, разбор заголовка OpusHead, pre-skip |
| `decode.rs` | `PacketDecoder`: цикл «пакет → декодер → float-отсчёты», пропуск битых пакетов (не больше 64 подряд) |
| `waveform.rs` | потоковая волна: блоки по 256 кадров → корзины (peak/rms), память не растёт с длиной файла |
| `tags.rs` | теги и обложка через `lofty` (CAF — через `caf_tags.rs`), результат в JSON |
| `edit.rs` | **редактирование** (этап 2): список операций `Op` из JSON, `render()` применяет их по порядку к декодированному PCM; ресэмплинг через `rubato` |
| `wav.rs` | запись WAV (16 бит, 24 бита, float32) вручную, без зависимостей |
| `encode.rs` | **кодирование** (этап 3): разбирает настройки выхода (JSON) и отдаёт PCM нужному кодеру; стоит за `frustbite_render_encoded` |
| `flac_enc.rs` | кодер FLAC на `libflac-rs`: float-отсчёты → целые 16 или 24 бита с тем же округлением и обрезкой, что в `wav.rs` |
| `opus_enc.rs` | кодер Opus на `opus-pure`: ресэмплинг в 48 кГц, моно или стерео, Ogg через писатель `opus-pure`, CAF через `caf.rs` |
| `caf.rs` | Opus в CAF: пишет раскладку, которую пишет `afconvert` от Apple (и которая играет на iOS), и читает её обратно |
| `caf_view.rs` | обрезанный Opus CAF, CAF с неизвестным размером `data` (-1) или с длиной больше, чем помещается в пакетах, отдаётся CAF-демуксеру symphonia как согласованный файл: новый заголовок для пакетов, которые реально есть, и за ним исходные байты звука |
| `tag_write.rs` | **запись тегов** (этап 3): разбирает JSON запроса, пишет 11 полей и обложку через `lofty` во все теги файла (создаёт основной, а для WAV ещё и RIFF `INFO`), CAF отдаёт в `caf_tags.rs`; файловая форма копирует во временный файл, меняет теги, делает sync и переименовывает его поверх назначения; стоит за `frustbite_write_tags` и `frustbite_write_tags_file` |
| `caf_tags.rs` | чанк `info` в CAF (feature `opus`): читает теги Opus CAF и пишет их, заменяя первый чанк `info` или вставляя новый перед `data` и сохраняя чужие ключи |
| `silence.rs` | потоковый поиск тишины `detect_silence` (не держит весь звук в памяти) |
| `wasm_alloc.rs` | только для wasm: `frustbite_alloc`/`frustbite_dealloc` |

Сторонние библиотеки (все на чистом Rust, чтобы собиралось в wasm):

- **symphonia** — контейнеры (mp3, mp4/m4a, ogg, mkv/webm, caf, wav, flac, adts) и
  декодеры (mp3, aac, alac, flac, vorbis, pcm);
- **opus-pure** — декодер Opus (symphonia его не умеет) и кодер Opus. Почему
  выбран он, написано в `native/RESEARCH.md`;
- **libflac-rs** — кодер FLAC (BSD-3, feature `flac`);
- **lofty** — чтение и запись тегов (ID3, Vorbis comments, MP4, RIFF INFO) и обложек;
- **serde_json** — отдаёт теги в Dart как JSON и читает список операций
  редактирования;
- **rubato** — смена частоты дискретизации (FFT-ресэмплер, `resample`).

Как устроен handle:

```rust
pub struct FrustbiteAudio {
    source: AudioSource,                 // байты или путь
    hint: Option<FrustbiteContainer>,    // подсказка формата
    probed: Probed,                      // результат первичного разбора
    info: OnceLock<FrustbiteAudioInfo>,  // кэш info (вычисляется один раз)
    tags: OnceLock<...>,                 // кэш тегов
    ...
}
```

`OnceLock` вычисляет значение один раз и безопасен из нескольких потоков, а это
важно, потому что `decodeAsync` работает в другом isolate. Handle неизменяемый,
поэтому его можно использовать одновременно из разных isolate.

---

## 8. Dart-пакет по файлам

Все файлы лежат в `packages/frustbite/lib/src/`.

| Файл | Что внутри |
|---|---|
| `frustbite_base.dart` | **класс `Frustbite`**: `fromFile`, `fromMemory`, `info`, `tags`, `cover`, `waveform`, `decode`, `edit`, `concat`, `toWav`, `saveWav`, `encode`, `saveAs`, `detectSilence`, статические `writeTags` и `writeTagsToFile`, `*Async`, `dispose`, счётчик `_busy` |
| `audio_edit.dart` | `AudioEdit` (часть `frustbite_base.dart` через `part`): копит операции, кодирует их в JSON и одним вызовом `frustbite_render` / `frustbite_render_wav` / `frustbite_render_encoded` получает результат |
| `audio_output.dart` | `AudioOutput` (`wav`, `flac`, `opusVoice`, `opusMusic`) с `FlacBitDepth`, `OpusContainer`; проверяет настройки и превращает их в JSON для `encode` и `saveAs` |
| `silence_range.dart` | `SilenceRange` — результат `detectSilence` |
| `backend.dart` | условный импорт: на нативе `backend_native.dart`, в браузере `web/backend_web.dart` |
| `backend_native.dart` | `BackendAudio` поверх FFI: финализатор, проверка ABI, копирование буферов, `Isolate.run` |
| `web/backend_web.dart`, `web/wasm_runtime.dart` | то же для браузера (раздел 9) |
| `bindings/bindings.dart` | **сгенерировано**: `@Native`-объявления функций |
| `enums.dart` | **сгенерировано**: `FrustbiteErrorCode`, `FrustbiteContainer`, `FrustbiteCodec`, `FrustbiteWaveformMode` |
| `audio_enums.dart` | публичные `AudioCodec`, `AudioContainer`, `WaveformMode` и перевод в «проводные» числа |
| `audio_info.dart`, `audio_tags.dart`, `audio_pcm.dart`, `waveform.dart` | классы результатов; в `audio_tags.dart` ещё `AudioTags.copyWith`, сборка и проверка JSON-запроса записи тегов |
| `frustbite_exception.dart` | `FrustbiteException` и наследники, `checkError(code)` |
| `abi.dart` | `frustbiteAbiVersion = 4` и проверка |
| `hook/*.dart` | код build hook (раздел 5) |

Пример использования:

```dart
import 'package:frustbite/frustbite.dart';

Future<void> main() async {
  await Frustbite.initialize();            // обязательно на вебе; на нативе только проверяет ABI
  final audio = Frustbite.fromFile('song.mp3');
  try {
    print(audio.info.duration);            // длительность
    print(audio.tags.title);               // название
    final wave = await audio.waveformAsync(buckets: 200);  // не блокирует UI
    print(wave.data.length);
  } on UnsupportedFormatException catch (e) {
    print('Формат не поддерживается: $e');
  } finally {
    audio.dispose();                       // освободить нативную память
  }
}
```

### 8.1. Редактирование (этап 2) за минуту

```dart
final song = Frustbite.fromFile('song.mp3');
final ringtone = song
    .edit()                                   // ничего не считает, только копит шаги
    .trim(start: const Duration(seconds: 45), end: const Duration(seconds: 75))
    .fadeOut(const Duration(seconds: 2))
    .normalize()
    .render();                                // ОДИН вызов в Rust: декод + все шаги
ringtone.saveWav('ringtone.wav');             // или toWav() → байты
ringtone.dispose();
song.dispose();
```

Что происходит внутри:

1. Каждый метод `AudioEdit` добавляет в список объект вроде
   `{"op": "trim", "start_us": 45000000, "end_us": 75000000}` и возвращает
   **новый** `AudioEdit` (старый не меняется).
2. `render()` превращает список в JSON-байты и вызывает
   `frustbite_render(audio, sources, ops_json, out)`. `sources` — массив других
   handle для `append`/`mix` (в JSON на них ссылаются по номеру).
3. Rust (`edit.rs`) декодирует звук целиком в `Vec<f32>`, по очереди применяет
   операции, кодирует результат в float32 WAV (`wav.rs`) и открывает его как
   новый handle. Поэтому у результата работают все обычные методы.
4. `toWav()` вызывает `frustbite_render_wav`: то же самое, но вместо handle
   отдаёт байты WAV (освобождаются `frustbite_free_bytes`).

Почему JSON, а не отдельная C-функция на каждую операцию: новая операция не
меняет сигнатуры ABI, а веб и натив передают одни и те же байты. Подробнее —
решения E-A…E-G в `docs/DECISIONS.md`.

**Кодирование (этап 3).** `encode(output)` и `saveAs(path, output)` (и формы
`*Async`) есть у `Frustbite` и у `AudioEdit`. `output` — это `AudioOutput`: он
сам проверяет свои настройки (плохой битрейт даёт `ArgumentError` ещё до
вызова натива) и превращает их в JSON вроде
`{"format":"opus","application":"voip","channels":1,"bitrate":24000,"container":"caf","complexity":10,"vbr":true}`.
`frustbite_render_encoded` получает PCM так же, как `frustbite_render_wav`, а
затем `encode.rs` отдаёт его в `flac_enc.rs` или `opus_enc.rs`. Байты
освобождаются `frustbite_free_bytes`. Если кодер не справился, будет код
ошибки 7 (`EncodingException`). Решения W-A…W-H.

- **FLAC:** уровни 0–8, 16 или 24 бита, до 8 каналов.
- **Opus:** всегда 48 кГц (другие частоты сначала ресэмплируются), кадры по
  20 мс, моно или стерео. Голосовой пресет: моно, 24 kbps, режим речи; музыка
  сохраняет каналы источника (до 2) при 96 kbps. Моно-выход усредняет все
  каналы; стерео из больше чем двух каналов даёт `UnsupportedFormat`.
- **Ogg или CAF.** CAF повторяет раскладку `afconvert`: `desc`, `kuki` на 28
  байт, `chan`, `pakt`, `data`. `kuki` на 24 байта играет только в `AVPlayer`.
  На симуляторе iOS 26.5 FLAC и Opus в CAF играли через `AVAudioFile`,
  `AVAudioPlayer` и `AVPlayer`; Opus в Ogg играл через `AVPlayer`, но
  `AVAudioPlayer` отверг стерео-музыку, а старые версии iOS не описаны. Итог:
  CAF для iPhone без доп. приложений, Ogg везде в остальных местах. Opus в CAF
  frustbite тоже читает, включая файлы `afconvert`.
- **Ограничения:** пустой FLAC (0 кадров) frustbite заново не откроет (предел
  symphonia, сам файл верный); пустой источник в CAF на Apple декодируется в
  648 кадров тишины (frustbite читает 0); всё кодируется в памяти (потоки —
  этап 4).
- **Размер:** каждая нативная библиотека растёт примерно на 0,4 МБ. Новых имён
  Cargo features нет: `flac` дополнительно тянет `libflac-rs`, `opus`
  включает кодер и CAF.

**Запись тегов (этап 3).** `encode` и `saveAs` (и формы `*Async`) принимают
`tags:` и `cover:`; файл получает ровно их, из источника ничего не копируется.
Теги готовых файлов меняют `Frustbite.writeTags(bytes, tags)` (байты на входе,
байты на выходе, работает и на вебе) и `Frustbite.writeTagsToFile(path, tags,
to: other)` или `inPlace: true`:

```dart
final song = Frustbite.fromFile('song.mp3');
song.saveAs('song.flac', const AudioOutput.flac(), tags: song.tags, cover: song.cover);
Frustbite.writeTagsToFile('song.mp3', song.tags.copyWith(artist: 'Someone'), inPlace: true);
song.dispose(); // `song` всё ещё показывает старые теги: новые увидит новый Frustbite
```

Что происходит внутри:

1. `audio_tags.dart` проверяет значения (строка с U+0000, год вне 1–9999, номер
   трека или диска вне 1–65535, неподходящий тип обложки — `ArgumentError` ещё
   до вызова натива) и собирает JSON вроде
   `{"tags":{"title":"…","year":2024,…},"cover":"keep","coverMime":null,"format":null}`.
   Обложка — `"keep"`, `"set"` (картинка идёт отдельным буфером) или `"remove"`.
2. `frustbite_write_tags` (`tag_write.rs`) смотрит на первые байты: CAF уходит в
   `caf_tags.rs`, известная сигнатура или тег ID3 — в `lofty`, всё остальное —
   `UnsupportedFormat` (иначе lofty стал бы искать синхрослово MP3 и записал бы
   ID3 в файл WebM). lofty пишет 11 полей во все теги файла, создаёт основной
   тег, если его нет (для WAV — и ID3v2, и RIFF INFO), и сохраняет в
   `Cursor<Vec<u8>>`. Поле со значением null удаляется. Поле, значение которого
   совпадает с тем, что чтение берёт из этого тега (`tags::fields_of`), не
   трогается вместе со всеми своими элементами (второй жанр, полная дата);
   остальное, включая комментарии с описанием (`iTunSMPB`), остаётся.
3. `frustbite_write_tags_file` делает то же на диске: создаёт
   `.<имя>.frustbite-<hex>.tmp` (на unix с правами 0600) рядом с файлом
   назначения, копирует туда источник, даёт lofty поменять его на месте,
   делает sync, даёт ему права источника и переименовывает поверх назначения.
   При ошибке временный файл удаляется, а оригинал не тронут. Симлинки
   разрешаются, файл назначения только для чтения — `IoError`. Новый файл
   принадлежит пользователю, который пишет (владелец и группа не сохраняются).
4. Теги при сохранении — это просто кодирование, а затем `frustbite_write_tags`
   над результатом, в Dart.

- **Форматы:** MP3 и AAC получают ID3v2.4, MP4/M4A — `ilst` и `covr`, FLAC и
  Ogg — Vorbis comments с картинкой, WAV — ID3v2 и RIFF INFO, Opus в CAF — чанк
  `info` с ключами Apple (Apple его читает: `afinfo -i`, это проверяет
  `test/apple_tags_test.dart`). Обложки в CAF нет. В Matroska/WebM писать
  нельзя (`UnsupportedFormat`).
- **Память:** lofty двигает данные шагами по 64 КБ для MP3, AAC и FLAC, но
  MP4/M4A, WAV и Ogg читает в память целиком; ограниченная память для них
  оставлена на этап 4.
- **ABI 4, 19 экспортов.** `frustbite_write_tags` есть и в wasm,
  `frustbite_write_tags_file` — только в нативе. Новых кодов ошибок, Cargo
  features и зависимостей нет. Решения T-A…T-K.

### 8.2. Showcase: приложение-демо с редактором

`packages/showcase/` — Flutter-приложение, которое не публикуется
(`publish_to: none`). Им можно реально пользоваться для своих файлов: открыть
файл, посмотреть информацию, теги, обложку и волну, отредактировать,
послушать и сохранить в WAV, FLAC или Opus. Заодно оно показывает API редактирования.

| Файл | Что внутри |
|---|---|
| `lib/main.dart` | главный экран: выбор файла (`file_picker`) или `demo.mp3`, карточки info/tags/cover/waveform, кнопка **Edit** |
| `lib/editor_page.dart` | экран редактора (ниже) |
| `lib/playback.dart` | интерфейс `Playback` и его реализация на `audioplayers`; `SaveFile` и `saveWithFilePicker` |
| `lib/waveform_painter.dart` | `WaveformPainter`: волна, затемнение вне выделения, ручки обрезки, красная линия позиции |
| `test/editor_test.dart` | виджет-тесты редактора с фейковым `Playback` |

Как работает редактор:

1. **Выделение.** Две ручки на волне исходника (жест перетаскивания двигает
   ближайшую) задают начало и конец обрезки. Под волной показаны их времена.
2. **Операции** применяются в таком порядке: trim → trimSilence → fadeIn и
   fadeOut (не длиннее 5 с и не длиннее выделения) → toMono → resample
   (8, 16, 22.05, 44.1 или 48 кГц) → normalize (−1 dB).
3. **Apply** запускает `renderAsync()`, потом `waveformAsync()` результата.
   Если после этого поменять любой контрол, результат помечается устаревшим,
   и Save недоступен до следующего Apply. Пересчёта на каждое движение
   слайдера нет специально: на длинных файлах всё бы дёргалось.
4. **Воспроизведение** исходника и результата идёт через байты `toWavAsync()`,
   поэтому на iOS играют и Opus/Vorbis.
5. **Save** берёт формат из списка (WAV 16 бит, 24 бита или float; FLAC;
   Opus голос или музыка, в Ogg или CAF), вызывает
   `encodeAsync(output, tags: source.tags, cover: source.cover)` (поэтому в
   файле остаются теги и обложка источника) и сохраняет `<имя>-edited.<расш.>` (`output.fileExtension`) через
   `FilePicker.saveFile` (работает и на вебе).
6. **Время жизни.** Редактор освобождает свои результаты и плеер, а исходный
   `Frustbite` принадлежит главному экрану. Если экран закрыли, пока шёл
   `renderAsync`, результат освобождается в `finally`. Иначе была бы утечка или
   `StateError` от `dispose()` во время async-операции.

Что важно помнить:

- **`audioplayers` есть только в showcase.** В `packages/frustbite` нельзя
  добавлять никакие плееры и вообще зависимости.
- **Тесты не трогают плагин.** `ShowcaseApp(playback:, saveFile:)` принимает
  фабрику плеера и функцию сохранения, а тесты передают фейки. В тестах ждите
  нативную работу через `tester.runAsync`, а не `pumpAndSettle`: FFI и фоновые
  isolate работают вне fake-async.
- **Раннеры:** только android, ios, macos и web. Linux и Windows папок нет, так
  что GStreamer нигде не нужен.
- **macOS:** чтобы Save мог писать, в обоих `.entitlements` стоит
  `com.apple.security.files.user-selected.read-write`.
- **Форматирование:** код showcase написан строками около 100 символов. Не
  запускайте `dart format` на `main.dart`: он разворачивает однострочные `if`,
  и ломается lint `curly_braces_in_flow_control_structures`. В новом коде
  всегда ставьте фигурные скобки.

---

## 9. Веб: тот же Rust, но в WebAssembly

В браузере нет `dart:ffi` и `.so` файлов, поэтому тот же Rust-крейт
компилируется в **`frustbite.wasm`** (платформа `wasm32-unknown-unknown`):

```bash
cd packages/frustbite && dart tool/build_wasm.dart web/frustbite.wasm
```

Как это работает (`lib/src/web/wasm_runtime.dart`):

1. `Frustbite.initialize()` скачивает `frustbite.wasm` и создаёт экземпляр
   через `WebAssembly.instantiate`, а потом проверяет версию ABI.
2. У wasm своя отдельная память, один большой массив байтов. Чтобы передать
   туда данные, Dart вызывает `frustbite_alloc`, копирует байты блоком, вызывает
   функцию, читает результат из памяти wasm и освобождает всё через
   `frustbite_dealloc` / `frustbite_free_*`.
3. На wasm32 указатели и `size_t` занимают 4 байта, а `u64` — 8. Смещения полей
   `FrustbiteAudioInfo` в Dart-коде совпадают с C-структурой.
4. На wasm паника Rust не ловится, а становится «ловушкой» (trap). Dart
   превращает её в `UnknownFrustbiteException` и помечает экземпляр
   «испорченным». После этого все вызовы бросают `StateError`, пока снова не
   вызовете `initialize()`.

Ограничения веба:

- нет `fromFile`, только `fromMemory`;
- `*Async` в браузере просто откладывают работу, но всё равно выполняют её в главном потоке;
- приложение должно отдавать `frustbite.wasm` рядом со своей страницей: пакет
  несёт его в `prebuilt/web/`, а `dart run frustbite:setup_web` копирует его
  в `web/` приложения (решение S-A).

---

## 10. Сборка под 12 платформ

### 10.1. Платформы и «тройки»

Каждой платформе Rust соответствует строка-«тройка» (target triple). Таблица
связи лежит в `lib/src/hook/targets.dart`.

| Наше имя | Папка в `prebuilt/` | Rust triple | Файл |
|---|---|---|---|
| `android_armv7` | `android-arm` | `armv7-linux-androideabi` | `libfrustbite.so` |
| `android_arm64` | `android-arm64` | `aarch64-linux-android` | `libfrustbite.so` |
| `android_x86_64` | `android-x64` | `x86_64-linux-android` | `libfrustbite.so` |
| `ios_arm64` | `ios-arm64` | `aarch64-apple-ios` | `libfrustbite.dylib` |
| `ios_sim_arm64` | `ios-arm64-sim` | `aarch64-apple-ios-sim` | `libfrustbite.dylib` |
| `ios_sim_x86_64` | `ios-x64-sim` | `x86_64-apple-ios` | `libfrustbite.dylib` |
| `macos_arm64` | `macos-arm64` | `aarch64-apple-darwin` | `libfrustbite.dylib` |
| `macos_x86_64` | `macos-x64` | `x86_64-apple-darwin` | `libfrustbite.dylib` |
| `linux_aarch64` | `linux-arm64` | `aarch64-unknown-linux-gnu` | `libfrustbite.so` |
| `linux_x86_64` | `linux-x64` | `x86_64-unknown-linux-gnu` | `libfrustbite.so` |
| `windows_arm64` | `windows-arm64` | `aarch64-pc-windows-msvc` | `frustbite.dll` |
| `windows_x86_64` | `windows-x64` | `x86_64-pc-windows-msvc` | `frustbite.dll` |

### 10.2. Как собрать бинарник руками

```bash
cd packages/frustbite
dart tool/build.dart /tmp/out macos_arm64            # одна платформа
dart tool/build.dart /tmp/out macos_arm64 ios_arm64   # несколько
dart tool/build.dart --zigbuild /tmp/out linux_x86_64 # Linux под glibc 2.17 (нужен zig)
```

Результат появится в `/tmp/out/<имя>/<файл>`. Для Android нужен NDK (переменная
`ANDROID_NDK_ROOT`), для iOS и macOS — Xcode.

### 10.3. Что делают специальные настройки

| Где | Что | Зачем |
|---|---|---|
| `native/build.rs` | `-z max-page-size=16384` (Android) | Google Play требует выравнивание 16 КБ |
| `native/build.rs` | `-install_name @rpath/libfrustbite.dylib`, `-headerpad_max_install_names` (Apple) | Flutter переименовывает dylib при упаковке и должен иметь для этого место |
| `native/build.rs` | `-static-libgcc` (Linux) | работает в минимальных Docker-образах |
| `native/.cargo/config.toml` | `+crt-static` (Windows) | не нужен Visual C++ Runtime у пользователя |
| CI, `cargo zigbuild …2.17` | glibc 2.17 | работает на старых Linux (CentOS 7 и новее) |
| `MACOSX_/IPHONEOS_DEPLOYMENT_TARGET` | macOS 13, iOS 16 | минимальные версии ОС |
| Android NDK API | 30 | минимальная версия Android |
| `--release-paths` | `--remap-path-prefix` | в бинарнике нет путей вашей машины |

### 10.4. Проверка бинарника

```bash
tool/verify_native.sh /tmp/out/macos_arm64/libfrustbite.dylib macos_arm64
```

Скрипт проверяет:

- экспортируется ровно 19 функций, все с префиксом `frustbite_`;
- на Android выравнивание 16 КБ;
- на Linux glibc не новее 2.17 и нет лишних зависимостей;
- на Apple правильный install name и минимальная ОС;
- на Windows нет зависимости от VC++ runtime.

---

## 11. Тесты и проверки

```bash
# Rust (из native/)
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo test --release                                  # release-профиль, проверка catch_unwind
cargo test --no-default-features --features wav       # урезанный набор кодеков

# Dart (из packages/frustbite/)
dart analyze --fatal-infos
dart test                                             # hook сам соберёт Rust (local_build: true)

# Веб (нужен Chrome)
dart tool/build_wasm.dart test/frustbite.wasm
dart test -p chrome test/frustbite_wasm_test.dart
dart test -p chrome --compiler dart2wasm test/frustbite_wasm_test.dart

# Память: волна часового файла не должна съесть больше 50 МБ
dart run tool/memory_check.dart

# Showcase
cd ../showcase && flutter analyze && flutter test
```

Если стоит [mise](https://mise.jdx.dev), то же самое запускается короче:
`mise run check`, `mise run test` и т.д. (см. `mise.toml`).

Тестовые аудиофайлы лежат в `packages/frustbite/test/fixtures/`. Они
сгенерированы ffmpeg из синтетических тонов (лицензия CC0) скриптом
`tool/generate_fixtures.sh`. Rust-тесты читают их по пути
`CARGO_MANIFEST_DIR/../packages/frustbite/test/fixtures/`.

**CI** (`.github/workflows/`):

- `ci.yaml` — на каждый push и PR в `main`: rust, dart (3 ОС), wasm,
  showcase, docs. Эти проверки обязательны для слияния в `main`;
- `build_release.yaml` — сборка и проверка 12 платформ, подготовка пакета и
  `pub publish --dry-run`. Запускается на PR, затрагивающих нативный код, и
  вручную. На теге `frustbite-v*` дополнительно создаёт GitHub Release;
- `docs.yaml` — сайт документации на GitHub Pages.

---

## 12. Рецепты

### 12.1. Добавить новую функцию в API

Пример: метод `audio.peakDb`, который возвращает пиковый уровень в дБ.

1. **Rust-логика.** Добавьте метод в подходящий модуль, например
   `impl FrustbiteAudio { pub fn peak_db(&self) -> Result<f32, Code> {...} }`,
   и тесты к нему в блоке `#[cfg(test)]`.
2. **Граница FFI.** Добавьте функцию в `native/src/ffi.rs` по тому же шаблону,
   что и остальные:
   ```rust
   /// Doc-комментарий попадёт в заголовок и в Dart-биндинги.
   #[unsafe(no_mangle)]
   pub unsafe extern "C" fn frustbite_peak_db(
       audio: *const FrustbiteAudio,
       out: *mut f32,
   ) -> FrustbiteErrorCode {
       guarded(|| {
           if audio.is_null() || out.is_null() { return FrustbiteErrorCode::InvalidPointer; }
           match unsafe { &*audio }.peak_db() {
               Ok(v) => { unsafe { out.write(v) }; FrustbiteErrorCode::Success }
               Err(code) => code,
           }
       })
   }
   ```
3. **Перегенерация:** `cd packages/frustbite && dart tool/generate_bindings.dart`.
4. **Нативный бэкенд:** метод `peakDb()` в `BackendAudio`
   (`backend_native.dart`) через `ffi.using` + `checkError`.
5. **Веб-бэкенд:** экспорт в `web/wasm_runtime.dart` (`@JS('frustbite_peak_db')`)
   и метод в `web/backend_web.dart`. Оба бэкенда должны иметь одинаковый набор
   методов.
6. **Публичный API:** `double get peakDb` в `frustbite_base.dart`, с
   `_checkDisposed()`.
7. **Тесты:**
   - Dart: `test/frustbite_test.dart`;
   - веб: `test/frustbite_wasm_test.dart`;
   - проверка бинарника: в `tool/verify_native.sh` увеличьте ожидаемое число
     экспортов (`EXPECTED_EXPORTS`).
8. **Версия ABI.** Добавленная функция — это изменение ABI. Повысьте
   `FRUSTBITE_ABI_VERSION` в `ffi.rs` **и** `frustbiteAbiVersion` в `abi.dart`
   (вместе!), чтобы старый бинарник с новым Dart-кодом сразу дал понятную
   ошибку.
9. **CHANGELOG** и документация.

### 12.2. Добавить или убрать кодек

1. Добавьте feature в `native/Cargo.toml` (`[features]`), включив нужную
   feature symphonia.
2. Добавьте имя в `supportedFormats` в `lib/src/hook/local_build.dart`: этот
   список должен совпадать с features.
3. Сгенерируйте тестовый файл (`tool/generate_fixtures.sh`) и напишите тесты под
   `#[cfg(feature = "…")]`.
4. Обновите таблицу форматов в README и `docs/content/05-formats-and-build.mdx`.

### 12.3. Обновить зависимость Rust

```bash
cd native
cargo update -p lofty          # обновить один крейт в пределах версии из Cargo.toml
cargo test && cargo clippy --all-targets -- -D warnings
python3 -I tool/third_party_licenses.py   # перегенерировать лицензии
```

`symphonia`, `symphonia-core` и `opus-pure` зафиксированы намеренно, и
Dependabot их не трогает. Перед обновлением прочитайте `docs/DECISIONS.md`
(R13/R14) и `native/RESEARCH.md`.

**Чужой код под MIT.** Если в проект попадает код, взятый из другого проекта
(даже переделанный), лицензия MIT требует сохранить уведомление об авторах. У
нас это сделано так: в файле одна строка
`Contains MIT-licensed third-party code; see THIRD_PARTY_LICENSES.md.`, а
полный текст лицензии того проекта лежит в разделе «Adapted code» генератора
`native/tool/third_party_licenses.py`. После правки генератора перегенерируйте
оба файла лицензий: `python3 -I native/tool/third_party_licenses.py`. Эти
строки не удалять: без них мы нарушили бы лицензию.

### 12.4. Посмотреть, что реально лежит в бинарнике

```bash
nm -gU libfrustbite.dylib | grep frustbite_   # экспортируемые функции (macOS)
otool -L libfrustbite.dylib                   # зависимости (macOS)
lipo -info libfrustbite.dylib                 # архитектуры (macOS)
readelf -d libfrustbite.so                    # зависимости (Linux/Android)
```

---

## 13. Релиз и публикация

```text
1. Поднять версию: packages/frustbite/pubspec.yaml, native/Cargo.toml (и Cargo.lock),
   добавить раздел "## X.Y.Z" в CHANGELOG.md. Влить в main через PR.
2. Тег на коммите слияния в main:
     git tag -a frustbite-vX.Y.Z -m "frustbite X.Y.Z" <коммит> && git push origin frustbite-vX.Y.Z
3. CI (build_release.yaml) на теге:
     preflight (версии совпадают, тег на main)
     → сборка и verify 12 платформ + wasm
     → stage: подготовка пакета + pub publish --dry-run
     → release: GitHub Release с 15 файлами
4. Публикация (вручную, необратимо):
     git fetch --tags && git checkout frustbite-vX.Y.Z
     cd packages/frustbite
     dart tool/stage_package.dart --from-release frustbite-vX.Y.Z --out /tmp/frustbite-publish
     cd /tmp/frustbite-publish && dart pub publish
     git checkout main
```

`stage_package.dart --from-release` сам проверяет, что вы стоите ровно на этом
теге, что рабочая папка чистая и что версия совпадает. Без этих условий в
pub.dev могли бы попасть исходники, не совпадающие с бинарниками.

Подробности, на которых легко споткнуться (проверено на релизах 0.0.4, 0.0.5 и 0.1.0):

- **Что ещё поменять при смене версии.** Кроме трёх файлов выше, найдите
  старую версию в документации: `^X.Y.Z` в `packages/frustbite/README.md`,
  `docs/content/index.mdx` и `docs/content/01-getting-started.mdx`, а также
  пример тега `frustbite-vX.Y.Z` в README и `docs/content/04-webassembly.mdx`.
  Удобно искать так (подставьте прежнюю версию): `grep -rn "0\.1\.0" README.md docs packages native`.
  Строки-история вроде «Editing (0.0.3)» и «stage 2 … 0.0.3» в ROADMAP и
  «frustbite 0.2.0 and older have no `setup_web` command» и
  «`setup_web` comes with frustbite 0.2.1» в `docs/content/04-webassembly.mdx`
  и `docs/content/01-getting-started.mdx`, «`downloadWav` and `downloadAs` come
  with frustbite 0.2.2» в `docs/content/04-webassembly.mdx` и «since 0.2.2» в
  README не трогайте.
- **Даже если Rust не менялся,** версию в `native/Cargo.toml` всё равно
  поднимаем. Preflight в `build_release.yaml` падает, если версии крейта и
  pubspec различаются. Обновить lock: `cd native && cargo update -p frustbite --offline`.
- **Папка для stage** должна лежать вне репозитория и быть пустой (иначе
  ошибка `is not empty`). Удобно взять новую, например
  `../frustbite-stage-X.Y.Z`, и удалить её после публикации.
- **Перед `pub publish`** запустите `dart pub publish --dry-run` в этой папке.
  Должно быть `0 warnings`, архив весит около 26 МБ.
- **Загрузка** 26 МБ занимает примерно 30 секунд. Потом pub.dev пишет
  `Successfully uploaded … it may take up-to 10 minutes`. Проверить, что
  версия вышла:
  `curl -s https://pub.dev/api/packages/frustbite | python3 -c "import sys,json; print(json.load(sys.stdin)['latest']['version'])"`.
- Если `gh pr merge` не может влить PR, значит CI ещё не прошёл: `main`
  защищён. Посмотреть статус: `gh pr checks <номер>`.

Если пуш тега не запустил workflow (так бывает при сбое сети), запустите его
вручную на теге:
`gh workflow run build_release.yaml --ref frustbite-vX.Y.Z`.

---

## 14. Частые проблемы и отладка

| Симптом | Причина | Что делать |
|---|---|---|
| `Frustbite ABI mismatch` / `no usable ABI version` | бинарник не от этой версии пакета | `flutter clean`, пересобрать; проверить `library:` |
| `checksum mismatch for prebuilt/...` | испорчен pub-кэш или файл | `dart pub cache repair` или удалить пакет из кэша |
| `cargo was not found on PATH or in ~/.cargo/bin` | нет Rust, а нужен `source: build`/`formats` | поставить rustup или убрать `formats` |
| `no prebuilt library for <target>` | редкая платформа или git-зависимость | поставить Rust (`source: build`) |
| `UnsupportedFormatException` на `.m4a` | файл в HE-AAC (не поддерживается) | перекодировать в AAC-LC или opus |
| в Xcode/Android Studio сборка не видит cargo | IDE запущена без вашего PATH | hook ищет и в `~/.cargo/bin`; иначе указать `CARGO_HOME` |
| `StateError: Cannot dispose while an async operation is running` | `dispose()` во время `*Async` | сначала дождаться `await` |
| `StateError: Call Frustbite.initialize() …` (веб) | не вызвали `initialize()` | `await Frustbite.initialize()` в `main()` |
| GitHub отменяет задачи macOS в CI | у GitHub не хватает раннеров macOS | перезапустить: `gh run rerun <id> --failed` |

Полезные приёмы:

- **Посмотреть, что решил hook:** запустить `dart --verbose run` или
  `flutter build … -v` и найти в выводе строки про `frustbite`.
- **Отладить Rust без Dart:** написать тест в `native/src/*.rs` и запустить
  `cargo test имя_теста -- --nocapture`.
- **Почистить всё собранное:** удалить `native/target/` и `.dart_tool/` в
  пакете, для Flutter запустить `flutter clean`.

---

## 15. Словарь терминов

- **ABI** (Application Binary Interface) — соглашение о том, как функции вызывают
  друг друга на уровне машинного кода: порядок аргументов, размеры типов.
- **C ABI** — общепринятый «язык», на котором могут говорить почти все языки.
- **FFI** — механизм вызова функций из другого языка (`dart:ffi`).
- **crate (крейт)** — пакет Rust.
- **cdylib** — динамическая библиотека (`.so`/`.dylib`/`.dll`) из Rust-крейта.
- **feature** — флаг условной компиляции в Cargo.
- **target triple** — имя платформы, например `aarch64-apple-ios-sim`.
- **handle** — непрозрачный указатель на объект в Rust, который Dart только хранит
  и передаёт обратно.
- **out-параметр** — указатель, через который функция возвращает результат.
- **build hook / native assets** — механизм Dart, который при сборке добавляет
  нативные библиотеки в приложение.
- **prebuilt** — заранее собранный бинарник.
- **PCM** — «сырые» отсчёты звука (числа от −1 до 1).
- **interleaved** — отсчёты каналов перемежаются: L, R, L, R…
- **frame (кадр)** — один отсчёт на каждый канал в один момент времени.
- **waveform (волна)** — сжатая картинка громкости по времени для отрисовки.
- **pre-skip** — служебные отсчёты в начале Opus, которые нужно выбросить.
- **wasm** — WebAssembly, формат кода для браузера.
- **trap** — аварийная остановка кода в wasm (аналог паники).
- **glibc** — стандартная C-библиотека Linux. От её версии зависит, на каких
  дистрибутивах запустится бинарник.
- **zigbuild** — сборка Rust для Linux через компилятор zig, позволяет выбрать
  старую версию glibc.
- **staging** — подготовка копии пакета для публикации (`stage_package.dart`).

---

## 16. Что почитать дальше

В этом репозитории:

- `docs/DECISIONS.md` — **почему** сделано именно так (все решения R1–R27, D-A…D-L, E-A…E-H,
  W-A…W-H, T-A…T-K);
- `docs/ROADMAP.md` — что сделано (чтение, распространение, редактирование,
  кодирование, запись тегов, публикация) и что дальше: потоковая обработка, CLI
  и отдельный пакет-плеер;
- `AGENTS.md`, `CONTRIBUTING.md` — правила и команды;
- `native/RESEARCH.md` — выбор opus-декодера;
- `docs/superpowers/specs/` и `docs/superpowers/plans/` — исходный дизайн и планы.

Снаружи:

- [The Rust Book](https://doc.rust-lang.org/book/) (есть [перевод на русский](https://doc.rust-lang.ru/book/)) — главы 1–10 дают всё нужное для этого проекта;
- [Rust by Example](https://doc.rust-lang.org/rust-by-example/) — короткие примеры;
- [dart:ffi](https://dart.dev/interop/c-interop) — официальная документация по FFI;
- [Hooks / native assets](https://dart.dev/tools/hooks) — build hooks;
- [The Rustonomicon: FFI](https://doc.rust-lang.org/nomicon/ffi.html) — FFI со стороны Rust;
