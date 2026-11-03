# Патч для веб-репозитория: включаем десктопный мост

Десктопный клиент работает по схеме **Remote URL**: UI грузится с сервера
`botyaratalk`, поэтому JS-мост должен лежать в вебе — иначе его просто не
будет на странице. Скрипты моста уже написаны (папка `src-tauri/bridge/`),
остаётся скопировать их в веб-репозиторий и добавить четыре включения.

> Если мост не подключён, всё продолжает работать: десктоп грузит
> веб-приложение как обычную вкладку, а фичи (хоткей, трей, тосты) тихо
> отключаются — `isDesktop === false`.

---

## 1. Скопировать файлы

```bash
# из этого репозитория в botyaratalk (веб-версия)
cp botyaratalk-desktop/src-tauri/bridge/*.js  botyaratalk/static/js/
```

Итог в вебе:

```
static/js/
├── desktop.js        # фасад: notify(), openExternal(), syncMicState(), on()
├── tauri-core.js     # invoke/listen без npm-зависимостей
├── events.js         # имена событий (зеркало src-tauri/src/events.rs)
└── voice-bridge.js   # связка «хоткей → voice.js» и обратно
```

---

## 2. `static/js/main.js` — инициализация моста

```diff
@@ imports
 import * as notifications from './notifications.js';
+import { initDesktop } from './desktop.js';
+import { attachVoiceBridge, exposeDebug } from './voice-bridge.js';
+import { setMuted } from './voice.js';   // см. шаг 3

@@ в конце init(), когда всё уже подписано на шину
+  // Мост активен только внутри Tauri; в браузере все вызовы — no-op.
+  initDesktop().then((info) => {
+    if (!info.active) return;
+    const bridge = attachVoiceBridge({
+      bus,
+      toggleMute,          // из './voice.js'
+      setMuted,            // из './voice.js' (шаг 3)
+      inVoice: isInVoice,  // из './voice.js'
+      toast,
+    });
+    exposeDebug(bridge);
+  });
```

`attachVoiceBridge` сам подписывается на `voice:joined / voice:left /
voice:mute-changed` и отправляет `mic-state` в Rust — отдельный код для
трея в `voice.js` не нужен.

---

## 3. `static/js/voice.js` — жёсткий сеттер для Push-to-Talk

`toggleMute()` переключает состояние, а PTT нужно **выставлять** конкретное
значение (включить на время удержания). Добавьте рядом с `toggleMute`:

```js
/**
 * Принудительно включить/выключить микрофон.
 * Нужно десктопному мосту: push-to-talk выставляет состояние, а не
 * переключает его (иначе при быстром двойном нажатии тумблер «уезжает»).
 */
export function setMuted(muted) {
  if (!state.joined) return state.muted;
  if (state.muted === Boolean(muted)) return state.muted;

  state.muted = Boolean(muted);
  const track = outboundAudioTrack();
  if (track) track.enabled = !state.muted;
  state.localStream?.getAudioTracks().forEach((raw) => {
    raw.enabled = !state.muted;
  });
  if (state.monitorOn) applyMonitorGain(!state.muted);

  updateControls();
  updateSpeaking(state.localTileEntry, state.levels.get('local') || 0, state.muted);
  if (state.localTileEntry) {
    state.localTileEntry.muted = state.muted;
    updateTileBadges(state.localTileEntry);
  }
  emit('voice_media_state', {
    room: state.room,
    muted: state.muted,
    camera: state.cameraOn,
  });
  bus.emit('voice:mute-changed', { muted: state.muted });
  return state.muted;
}
```

Тело почти совпадает с `toggleMute()` — это нормально: обе функции меняют
один и тот же набор флагов, отличается только вход. Если хочется без
дублирования, вынесите общую часть в `applyMuteState(next)` и вызывайте её
из обоих мест.

---

## 4. `static/js/notifications.js` — системные тосты вместо браузерных

Внутри WebView `new Notification(...)` даёт либо дубликат (свой тост плюс
системный), либо ничего. Поэтому `showNotification` получает ветку:

```diff
+import { isDesktop, notify as desktopNotify } from './desktop.js';

 export function showNotification({ room, username, text, roomName }) {
+  // Внутри Tauri — нативные тосты ОС через Rust.
+  if (isDesktop) {
+    const roomLabel = roomName || t(`room.${room}`);
+    desktopNotify({
+      title: `${username} · ${roomLabel}`,
+      body: text,
+      room, // клик по тосту попросит открыть эту комнату
+    });
+    return;
+  }
+
   if (!('Notification' in window) || Notification.permission !== 'granted') return;
```

Клик по нативному тосту приходит из Rust событием
`botyaratalk://notify/open-room`; `voice-bridge.js` превращает его в
привычный `bus.emit('notify:open-room', { room })`, который `main.js` уже
обрабатывает.

---

## 5. Внешние ссылки (опционально)

В WebView нет вкладок и адресной строки, поэтому внешние ссылки лучше
отдавать системному браузеру:

```js
import { openExternal } from './desktop.js';

document.addEventListener('click', (event) => {
  const link = event.target.closest('a[href^="http"]');
  if (!link || new URL(link.href).origin === location.origin) return;
  event.preventDefault();
  openExternal(link.href); // в браузере просто откроет новое окно
});
```

---

## 6. Проверка

1. Запустить сервер: `python run.py` (веб-репозиторий).
2. Запустить десктоп: `cargo tauri dev` из `botyaratalk-desktop`.
3. Ввести адрес, подключиться, войти, зайти в голосовой канал.
4. Свернуть окно и нажать `Ctrl+Shift+M` → иконка в трее меняется
   зелёная ↔ красная.
5. В DevTools: `window.botyaratalkDesktop.state` показывает
   `{joined, muted, ...}`, `document.documentElement.dataset.mic` — `on|off`.

### Если что-то не сработало

| Симптом | Причина | Что делать |
|---|---|---|
| Иконка в трее не меняется | мост не подключён | в консоли `isDesktop` должно быть `true`; проверьте вызов `attachVoiceBridge` |
| Событие приходит, микрофон не переключается | вы не в голосовом канале | `handleToggle` намеренно игнорирует хоткей вне звонка |
| «Комбинация занята» | `Ctrl+Shift+M` занял другой апп | поменяйте `shortcut` в `config.json` |
| Тост не появляется (Linux) | нет `.desktop`-файла | приложение создаёт его при старте в `~/.local/share/applications` |
