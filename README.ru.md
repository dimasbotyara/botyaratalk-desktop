# botyaratalk-desktop

[English](README.md) · **Русский**

Десктопный клиент для [`botyaratalk`](https://github.com/dimasbotyara/botyaratalk) —
LAN-мессенджера с голосом, видео и шарингом экрана.
**Tauri 2 + Rust**; интерфейс — сам веб-клиент, загружаемый по Remote URL.

> Главная идея: приложение **не копирует** HTML/CSS/JS веб-версии. Оно открывает
> ваш локальный сервер в системном WebView и добавляет то, чего не умеет
> браузерная вкладка: экран ввода адреса, обход самоподписанного сертификата,
> иконку в трее, глобальный хоткей микрофона и нативные уведомления.

![Экран настройки](docs/screenshots/setup-screen.png)

| Проверка сервера | 100 % потерь | English UI |
|---|---|---|
| ![ok](docs/screenshots/setup-ping-ok.png) | ![err](docs/screenshots/setup-ping-error.png) | ![en](docs/screenshots/setup-en.png) |

```
┌──────────────────────────── botyaratalk-desktop ────────────────────────────┐
│  Rust (ядро Tauri)                        WebView (Remote URL)              │
│  ┌────────────────────────┐                ┌──────────────────────────────┐ │
│  │ config.json  ← app_config_dir            │ https://192.168.1.42:14098    │ │
│  │ трей (индикатор мика)  │◄── mic-state ──│ voice.js  toggleMute()       │ │
│  │ глобальный хоткей      │─── hotkey ────►│ voice-bridge.js              │ │
│  │ нативные уведомления   │◄── notify ─────│ notifications.js             │ │
│  │ язык интерфейса        │── lang ───────►│ i18n на сервере              │ │
│  └────────────────────────┘                └──────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## Что уже работает

| Возможность | Где живёт | Состояние |
|---|---|---|
| Экран первичной настройки (IP/URL) | `ui/setup.*` (локальный HTML) + `commands::setup_*` | ✅ |
| Выбор языка RU/EN | `ui/setup.js` + cookie `botyaratalk_lang` | ✅ |
| Пинг сервера 5 секунд с кодами причин | `commands::setup_test` | ✅ |
| «Попробовать снова» / «Другой сервер» | `commands::server_retry` | ✅ |
| Адрес хранится в `app_config_dir/config.json` | `config.rs` | ✅ |
| UI грузится с сервера (Remote URL) | `windows.rs` | ✅ |
| Обход самоподписанного сертификата | `platform/linux.rs`, `windows.rs`, Info.plist | ✅ |
| Меню трея: Открыть / Микрофон / PTT / Сменить сервер / Выход | `tray.rs` | ✅ |
| Иконка трея: зелёный микрофон / красный перечёркнутый | `tray.rs` + `icons/tray/*` | ✅ |
| Глобальный `Ctrl+Shift+M` (работает свёрнутым) | `hotkey.rs` | ✅ |
| Push-to-talk (по желанию, включается из трея) | `hotkey.rs` + `voice-bridge.js` | ✅ |
| Нативные уведомления, клик открывает комнату | `commands::notify` | ✅ |
| Точечный ACL для удалённого origin | `windows::grant_remote_capability` | ✅ |
| Закрытие окна → трей, выход только из меню | `windows::attach_close_handler` | ✅ |
| Разрешения медиа (микрофон/камера/экран) | `windows::platform_webview_tweaks` | ✅ |
| Проверка WebRTC и честная диагностика | `webrtc.rs`, `bridge/desktop.js` | ✅ *(см. ниже)* |

JS-половина моста лежит в `src-tauri/bridge/` и копируется в **веб-репозиторий**
(см. [`patches/web-integration.md`](patches/web-integration.md)) — иначе её просто
не будет на странице, ведь UI приходит с сервера.

Что реально собрано и запущено, а что осталось проверить руками (в контейнере
нет D-Bus и звуковых устройств) — в [`docs/verification.md`](docs/verification.md).
Потрогать экран настройки без сборки: [`docs/setup-preview.html`](docs/setup-preview.html)
(демо-заглушка Tauri), схема IPC — [`docs/architecture.html`](docs/architecture.html).

---

## Требования

* **Rust** 1.77+ (`rustup`) и **Node.js** 18+ (только ради CLI `tauri`)
* **Linux:** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
  `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`
* **Windows:** WebView2 (в Windows 10/11 уже есть) + MSVC Build Tools
* **macOS:** Xcode Command Line Tools

```bash
# Debian/Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev \
     libayatana-appindicator3-dev librsvg2-dev patchelf
# Fedora
sudo dnf install webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3-devel librsvg2-devel
# Arch
sudo pacman -S webkit2gtk-4.1 gtk3 libayatana-appindicator librsvg
```

---

## Быстрый старт

```bash
git clone https://github.com/dimasbotyara/botyaratalk-desktop.git
cd botyaratalk-desktop

npm install                 # только CLI @tauri-apps/cli
cargo tauri dev             # или: npm run dev

# релизная сборка
cargo tauri build           # или: npm run build
```

Артефакты — в `src-tauri/target/release/bundle/`:
`.deb` / `.AppImage` / `.rpm` (Linux), `.msi` / `.exe` (Windows), `.dmg` / `.app` (macOS).

Проверено на деле: `cargo tauri build --bundles deb` даёт
`botyaratalk_0.1.0_amd64.deb` размером **2.97 MiB** (Installed-Size 8.4 MiB),
зависимости подтягиваются сами (`libwebkit2gtk-4.1-0`, `libgtk-3-0`,
`libayatana-appindicator3-1`):

```bash
sudo dpkg -i botyaratalk_0.1.0_amd64.deb
```

> Первый `cargo tauri dev` на слабой машине может занять 5–10 минут: компилируется
> весь стек Tauri. Дальше — секунды.

### Порт: почему 14098 и что делать, если он другой

Клиент не знает, на каком порту вы подняли сервер, — порт берётся из адреса.
Если его не указать, подставляется **14098** (константа `DEFAULT_PORT` в
`config.rs`). Это ровно то же правило, что у браузера для `https://`.

| Вы ввели | Клиент пойдёт на |
|---|---|
| `192.168.1.42` | `https://192.168.1.42:14098` |
| `192.168.1.42:9000` | `https://192.168.1.42:9000` |
| `http://localhost:8080` | `http://localhost:8080` |

Поменяли порт на сервере — просто пишите его в адресе. Чтобы не забывать,
при ошибке проверки экран настройки показывает, **какой порт реально
проверялся**.

![Порт не указан — проверяли дефолтный](docs/screenshots/setup-port-mismatch.png)

Если порт указан верно — всё находится сразу:

![Свой порт](docs/screenshots/setup-port-custom.png)

> **Обновляетесь с 0.1.0?** Прежний вшитый дефолт был **5000**. Конфиги от
> старых сборок хранят `default_port: 5000` и/или адрес с `:5000` — это когда-то
> подставила сама программа, а не ваш выбор. При первом запуске клиент
> переносит оба значения на 14098 (в логе `порт по умолчанию изменился`).
> Сервер, который действительно живёт на 5000, не трогается: миграция
> срабатывает, только когда `default_port` и порт в адресе **расходятся**.
> Осознанно выбранные порты (`:9000`) не трогаются никогда.

> **Хотите другой порт по умолчанию?** Не трогайте исходники — пропишите его
> в `config.json`, в `~/.config/chat.botyaratalk.desktop/config.json`:
>
> ```json
> { "server": "https://localhost", "default_port": 8080 }
> ```
>
> Дальше адреса без порта (`192.168.1.42`, `localhost`) будут ходить на 8080,
> и приложение пересобирать не нужно.
>
> ⚠️ **Ловушка, на которую легко наступить:** если в `server` порт уже
> записан явно, он остаётся как есть — явный порт всегда главнее дефолта.

### Что происходит при первом запуске

1. Rust не находит `config.json` → открывает **локальный** экран настройки.
2. Вы вводите адрес (можно просто `192.168.1.42` — схема и порт добавятся сами),
   выбираете язык, жмёте «Проверить» (пинг 5 секунд), затем «Подключиться».
3. Адрес сохраняется в `config.json`, окно настройки закрывается, главное окно
   грузит UI сервера.
4. Дальше приложение сразу идёт на сервер; трей и хоткей работают всегда.

---

## Файл конфигурации

`app_config_dir` — стандартная папка Tauri:

| ОС | Путь |
|---|---|
| Linux | `~/.config/chat.botyaratalk.desktop/config.json` |
| Windows | `%APPDATA%\chat.botyaratalk.desktop\config.json` |
| macOS | `~/Library/Application Support/chat.botyaratalk.desktop/config.json` |

```json
{
  "server": "https://192.168.1.42:14098",
  "allow_invalid_certificates": true,
  "shortcut": "Ctrl+Shift+M",
  "close_to_tray": true,
  "default_port": 14098,
  "lang": "ru",
  "disable_dmabuf_renderer": true,
  "saved_at": 1730612345
}
```

* `default_port` — порт, который подставляется к адресам без порта. По
  умолчанию **14098**. Меняйте здесь, если ваш сервер живёт на другом порту:
  перекомпилировать ничего не нужно.
* Порт по умолчанию — **14098** (до 0.2.0 был **5000** — старые конфиги
  переносятся автоматически). Если на сервере вы поменяли порт (скажем, на
  `9000`), **указывайте его в адресе явно**: `192.168.1.42:9000`. Без порта
  клиент подставит дефолтный — так же, как и любой браузер для `https://`.
  При ошибке экран настройки пишет, какой порт реально проверял:
  «Проверяли порт …».
* `shortcut` — любой акселератор Tauri (`Ctrl+Shift+M`, `Alt+Space`, `CmdOrCtrl+Shift+J`).
* `lang` — `ru` или `en`. Значение записывается в cookie `botyaratalk_lang` при
  открытии WebView, поэтому сервер отдаёт страницу уже переведённой
  (переключатель языка в самом мессенджере показывает то же самое).
* `close_to_tray: false` — закрытие окна завершает приложение.
* `disable_dmabuf_renderer` (по умолчанию `true`) — см. врезку про GPU ниже.
* Сменить сервер без правки файла: **трей → «Сменить сервер…»**.

### Пустое окно при запуске (GBM / DMA-BUF)

Если окно открывается, но внутри пусто, ищите в консоли такую строку:

```
Failed to create GBM buffer of size 920x620: Недопустимый аргумент
```

Это WebKitGTK пытается отрисовать страницу через GPU, а драйвер не отдаёт
формат DMA-BUF. Ловится на проприетарных драйверах NVIDIA (особенно Wayland и
ноутбуки с Optimus), на старых встроенных видеокартах и в некоторых VM.
Классический обход — `WEBKIT_DISABLE_DMABUF_RENDERER=1`: WebKit переключается на
программную растеризацию. Этот клиент выставляет переменную сам, ещё до запуска
WebKit, поэтому `cargo run` работает сразу; чтобы сохранить аппаратное
ускорение, поставьте `disable_dmabuf_renderer: false` в `config.json` (или
выставьте любую из WEBKIT_* переменных сами) — приложение никогда не
переопределяет явно заданную переменную.

Файл пишется атомарно (временный файл + `rename`). Битый JSON не мешает запуску:
он переименовывается в `config.json.broken`, приложение стартует как в первый раз.

---

## Как устроен обход самоподписанного сертификата

`botyaratalk` поднимает HTTPS с самоподписанным сертификатом — это нужно, чтобы
работал `getUserMedia` (Secure Context: `https://` или `localhost`). WebView
по умолчанию такую страницу не откроет. По платформам:

| Платформа | Механизм | Файл |
|---|---|---|
| **Linux** | `WebKitWebContext::set_tls_errors_policy(Ignore)` + сигнал `load-failed-with-tls-errors` → `allow_tls_certificate_for_host()` | `src/platform/linux.rs` |
| **Windows** | флаг WebView2 `--ignore-certificate-errors` через `additional_browser_args` | `src/windows.rs` |
| **macOS** | `NSAppTransportSecurity` / доверие сертификату в связке ключей | см. ниже |

Включается всегда, когда сервер по `https://`. Отключается флагом
`allow_invalid_certificates: false`, если у вас сертификат от локального CA.

> **Порядок важен.** `with_webview()` применяет нативные настройки
> *асинхронно*. Если сразу начать навигацию, WebView запросит страницу раньше,
> чем появится TLS-политика, и пользователь увидит «Unacceptable TLS
> certificate». Поэтому окно открывается на `about:blank`, настройки ставятся,
> затем ждём подтверждения (`platform::wait_ready`) и только потом идём на
> сервер.

### macOS: доверие сертификату

```bash
# добавить сертификат сервера в связку ключей (рекомендуется)
scp user@server:~/botyaratalk/instance/cert.pem ./botyaratalk-cert.pem
sudo security add-trusted-cert -d -r trustRoot \
     -k /Library/Keychains/System.keychain ./botyaratalk-cert.pem
```

```xml
<!-- или разрешить конкретный хост в Info.plist бандла (src-tauri/Info.plist) -->
<key>NSAppTransportSecurity</key>
<dict>
  <key>NSExceptionDomains</key>
  <dict>
    <key>192.168.1.42</key>
    <dict>
      <key>NSExceptionAllowsInsecureHTTPLoads</key><true/>
      <key>NSIncludesSubdomains</key><true/>
    </dict>
  </dict>
</dict>
```

---

## Камера, микрофон и демонстрация экрана

Десктопный клиент **не переписывает медиа-часть**. Голос, камера и шаринг — это
тот же `voice.js` + WebRTC, что и в браузере. Оболочка обязана дать три вещи,
иначе медиа не работает вовсе:

### 1. Secure Context (обязательно)

`navigator.mediaDevices` существует только в защищённом контексте: `https://`,
`http://localhost` или `file://`. Открыть `http://192.168.1.42:14098` в WebView —
значит получить `mediaDevices === undefined` и «микрофон недоступен» без внятной
ошибки.

Поэтому сервер поднимается по HTTPS с самоподписанным сертификатом, а клиент
учит WebView ему доверять (см. выше). Для отладки на локальной машине
`http://localhost:14098` тоже считается безопасным.

### 2. Разрешения WebView (обязательно)

Браузер спрашивает «разрешить микрофон?» всплывашкой; у WebView такого
интерфейса нет — запрос уходит в приложение. Если приложение не ответит
`Allow`, `getUserMedia`/`getDisplayMedia` отклоняются с `NotAllowedError`.
Обработчик — в `windows.rs::platform_webview_tweaks`:

| `PermissionKind` | Что покрывает |
|---|---|
| `Microphone` | `getUserMedia({ audio })`, голосовой канал |
| `Camera` | `getUserMedia({ video })`, своя камера |
| `DisplayCapture` | **`getDisplayMedia()` — демонстрация экрана** |
| `Notifications` | `Notification.requestPermission()` (в десктопе всё равно нативные тосты) |
| `ClipboardRead` | «Вставить» из буфера по кнопке |

`DisplayCapture` — тот самый пункт, который легко пропустить: без него кнопка
«Поделиться экраном» молча падает с `NotAllowedError`. Включён явно.

### 3. Системные зависимости (только Linux)

* **Микрофон и камера** — GStreamer: `gstreamer1.0-plugins-good`,
  `gstreamer1.0-plugins-bad`, `gstreamer1.0-libav`.
* **Демонстрация экрана** — WebKitGTK делает её через PipeWire и
  xdg-desktop-portal (так устроен `getDisplayMedia` в WebKit):

```bash
# Debian/Ubuntu
sudo apt install xdg-desktop-portal xdg-desktop-portal-gtk pipewire
# GNOME
sudo apt install xdg-desktop-portal-gnome
# KDE
sudo apt install xdg-desktop-portal-kde
```

Система покажет свой портальный диалог «чем поделиться» — это нормальное
поведение, а не баг: WebView не рисует собственный выбор окна.

> На Windows и macOS проще: WebView2 (Chromium) и WKWebView реализуют
> `getDisplayMedia` сами.

---

## ⚠️ Голос на Linux: в WebKitGTK нет WebRTC

Это честная часть, и она важнее всего, что написано выше.

**Большинство дистрибутивов собирают WebKitGTK без WebRTC**
(`ENABLE_WEB_RTC` наследует `ENABLE_EXPERIMENTAL_FEATURES`, а он выключен).
Проверено на Debian 13 (2.54.0), Ubuntu 24.04/26.04 (2.52.6) и рантайме
Flathub GNOME 50 (2.54.1): `getUserMedia` есть, `RTCPeerConnection` — нет.

Настройка `enable-webrtc` **врёт**: это заглушка, которая сохраняет присланное
значение и читается обратно как `true` на сборке, где за ней ничего нет. Этот
репозиторий её всё равно выставляет (стоит ничего, а на WebKitGTK, собранном с
`-DENABLE_WEB_RTC=ON`, она решает), но не делает вид, что этого достаточно.

Измерено на этой машине, внутри настоящего окна приложения на HTTPS-странице
с самоподписанным сертификатом:

![WebRTC отсутствует](docs/screenshots/webrtc-missing.png)

```json
{ "secureContext": true, "rtc": "undefined", "mediaStream": "function",
  "getUserMedia": true, "getDisplayMedia": true }
```

Что делает приложение — вместо падения с загадочной ошибкой:

* `bridge/desktop.js::probeWebRtc()` проверяет `typeof RTCPeerConnection`
  (единственный надёжный тест) и спрашивает у Rust нативные детали (`webrtc_report`);
* если конструктора нет — человек получает простое объяснение с упоминанием
  WebKitGTK, а защита `voice:before-join` не пускает в канал, прежде чем
  `voice.js` упадёт на `new RTCPeerConnection(null)`;
* `document.documentElement.dataset.rtc = 'off'` позволяет веб-интерфейсу
  показать баннер.

**Что делать, если голос на Linux нужен сегодня:**

| Вариант | Цена |
|---|---|
| Открыть тот же адрес в браузере | работает всё; теряются трей, хоткей и нативные тосты |
| Собрать WebKitGTK с `-DENABLE_WEB_RTC=ON` и положить в бандл | работает, но вы поставляете и поддерживаете сборку WebKit; на Wayland были проблемы с GBM |
| Сборки под Windows/macOS | WebView2 и WKWebView идут с включённым WebRTC |
| Перенести медиа-стек в Rust (например, LiveKit SDK) | самое крупное изменение: WebView остаётся только интерфейсом |

Всё остальное — чат, файлы, уведомления, трей, хоткей — на Linux работает уже сейчас.

---

## Безопасность

Remote URL — это код, который приходит из сети, поэтому доступ к IPC выдаётся
точечно, а не «разрешить всё»:

1. **ACL-манифест приложения** (`build.rs` → `AppManifest::commands`) включает
   строгий режим: без записи в capability удалённая страница не вызовет **ни одной**
   команды.
2. **`capabilities/local-setup.json`** — только для локального окна `setup`
   (`setup_*`, `app_info`, `open_external`, `webrtc_report`).
3. **Удалённый origin** получает отдельную capability в рантайме
   (`windows::grant_remote_capability`) ровно с семью правами:
   `mic_state`, `mic_state_sync`, `notify`, `notification_support`, `app_info`,
   `open_external`, `webrtc_report`. Доступа к конфигу, файлам и процессам нет.
4. **`open_external`** принимает только `http`/`https` — `file://`, `javascript:`
   и `mailto:` отклоняются.
5. **Уведомления** санитизируются: управляющие символы вырезаются, длины
   ограничены (120/400 символов).
6. **`target="_blank"`** перехватывается (`on_new_window → Deny`): внешние окна
   не открываются внутри приложения.
7. **Имена команд сверяются буквально.** `invoke('setup-state')` падает с
   «Command not found», а `invoke('setup_state')` работает — ловушка, которую
   стоит знать.

`csp` в `tauri.conf.json` — `null`: контент удалённый, его CSP задаёт сервер
(см. `app/routes.py` в веб-репозитории). У локального экрана настройки свой
строгий CSP в `ui/setup.html`.

---

## Хоткей и Push-to-Talk

| Действие | Режим toggle (по умолчанию) | Режим push-to-talk |
|---|---|---|
| `Ctrl+Shift+M` нажат | микрофон переключается | микрофон включается |
| `Ctrl+Shift+M` отпущен | — | микрофон возвращается в прежнее состояние |
| Вне голосового канала | игнорируется | игнорируется |

Режим переключается в трее: **«Режим Push-to-Talk»**. Состояние держит Rust
(`hotkey.rs::PTT_MODE`), поэтому подпись в меню не разъезжается с реальностью, а
страница лишь запоминает новое значение из события `ptt-toggled` — и это верно,
даже если WebView ещё не загрузился.

Автоповтор ОС отсекается флагом `PTT_HELD`: иначе при долгом удержании трек
«мигал» бы на каждое повторное `Pressed`.

Хоткей регистрируется при старте из `config.shortcut`. Если комбинацию занял
другой апп, клиент продолжает работать, а в UI уходит
`botyaratalk://hotkey/error` с человекочитаемым текстом. Регистрация
повторяется по кнопке «Попробовать снова».

---

## Структура проекта

```
botyaratalk-desktop/
├── package.json                  # только CLI tauri, npm-зависимостей нет
├── scripts/make_icons.py         # генерация всех иконок из одного «чертежа»
├── patches/web-integration.md    # что добавить в веб-репозиторий (мост)
├── docs/
│   ├── architecture.html         # интерактивная схема IPC
│   ├── setup-preview.html        # экран настройки с заглушкой Tauri
│   ├── verification.md           # что реально проверено
│   └── screenshots/
├── ui/                           # локальный экран настройки (в бандле)
│   ├── setup.html · setup.css · setup.js
│   └── logo.png
└── src-tauri/
    ├── Cargo.toml · build.rs · tauri.conf.json
    ├── capabilities/local-setup.json
    ├── icons/                    # иконки приложения + tray/mic-{on,off}.png
    ├── bridge/                   # JS-мост → копируется в веб-репозиторий
    │   ├── tauri-core.js         # invoke/listen без npm
    │   ├── events.js             # зеркало src/events.rs
    │   ├── desktop.js            # фасад для веб-кода (+ проверка WebRTC)
    │   └── voice-bridge.js       # связка с voice.js
    └── src/
        ├── main.rs               # тонкая обёртка
        ├── lib.rs                # Builder, плагины, setup
        ├── config.rs             # normalize_server + ConfigStore (+ тесты)
        ├── commands.rs           # IPC-команды (+ тесты)
        ├── error.rs              # AppError с машинными кодами
        ├── events.rs             # константы имён событий
        ├── state.rs              # AppState, MicState, TrayHandles
        ├── webrtc.rs             # диагностика WebRTC (см. раздел про Linux)
        ├── windows.rs            # окна + выдача capability в рантайме
        ├── tray.rs               # иконка и меню трея
        ├── hotkey.rs             # глобальный хоткей, toggle/PTT
        └── platform/
            ├── mod.rs            # .desktop для Linux, общие заглушки
            └── linux.rs          # TLS-политика и медиа-настройки WebKitGTK
```

---

## Разработка

```bash
cargo check                     # быстрая проверка типов
cargo test                      # юнит-тесты config/commands
node src-tauri/bridge/__tests__/bridge.test.mjs   # сценарии моста
cargo clippy -- -D warnings     # линт
RUST_LOG=debug cargo tauri dev  # подробный лог (env_logger)
python3 scripts/make_icons.py   # перегенерировать иконки (нужен Pillow)
```

### Иконки

Все PNG (включая состояния трея) генерируются из `scripts/make_icons.py` —
правите геометрию в одном месте, запускаете скрипт, получаете 16 файлов. Цвета
из палитры Catppuccin Mocha, как в веб-версии.

`.icns` для macOS-бандла собирается на macOS:

```bash
mkdir icon.iconset && sips -z 16 16 icons/icon.png --out icon.iconset/icon_16x16.png
# … повторить для 32/128/256/512 …
iconutil -c icns icon.iconset -o src-tauri/icons/icon.icns
```

---

## Частые проблемы

| Проблема | Причина и решение |
|---|---|
| Пустое окно, вообще ничего не рисуется | WebKitGTK не может использовать DMA-BUF с вашим драйвером (`Failed to create GBM buffer …` в логе). Обходится автоматически — см. врезку под примером конфига. |
| Белое окно, «Unacceptable TLS certificate» | TLS-политика не успела примениться до навигации — в текущей версии это исправлено (`platform::wait_ready`); в старых сборках проверьте `allow_invalid_certificates: true` |
| Микрофон/камера не запускаются | сервер отдаётся по `http://`, а не `https://`. `getUserMedia` требует Secure Context. |
| Демонстрация экрана падает, камера работает | нет пакета `xdg-desktop-portal-*` или не запущен PipeWire |
| «Сервер не отвечает (100 % потерь)» | сервер не запущен, другой порт или брандмауэр. Экран настройки назовёт причину: DNS / закрытый порт / таймаут. |
| «Сервер найден, но порт закрыт», хотя сервер запущен | вы поменяли порт на сервере, а в адресе его нет — клиент стучится в дефолтный (14098). Посмотрите на строку «Проверяли порт N» и добавьте порт в адрес: `192.168.1.42:14098`. |
| «Проверить» падает, а «Подключиться» работает | имя резолвится и в IPv6, и в IPv4 (`localhost`, `nas.local`), а сервер слушает только IPv4. Клиент теперь перебирает **все** адреса, так что этого больше не случится; если видите — у вас старая сборка. |
| Мессенджер открылся не на том языке | язык выбирается в setup и уходит в cookie `botyaratalk_lang`; сменить можно там же или переключателем в мессенджере |
| Хоткей не работает | комбинация занята (событие `hotkey/error`) либо вы не в голосовом канале |
| Тост без иконки (Linux) | проверьте `~/.local/share/applications/chat.botyaratalk.desktop`, перезапустите приложение |
| Приложение не выходит | это фича: закрытие прячет в трей. Выход — трей → «Выход». |
| `cargo tauri dev` падает на `webkit2gtk` | нужен пакет разработки 4.1 (`libwebkit2gtk-4.1-dev`), а не 4.0 |
| Голоса на Linux нет совсем | в вашем WebKitGTK отсутствует `RTCPeerConnection` — см. раздел выше |

---

## Лицензия

MIT — как у [`botyaratalk`](https://github.com/dimasbotyara/botyaratalk).
