/**
 * Smoke-тест моста без Tauri: подменяем `window.__TAURI_INTERNALS__` заглушкой
 * и проверяем, что `voice-bridge.js` правильно превращает события шины в
 * вызовы `mic-state` и наоборот.
 *
 * Запуск: `node src-tauri/bridge/__tests__/bridge.test.mjs`
 * (Node 18+, зависимостей не нужно — в проекте нет npm-стека).
 */

import assert from 'node:assert/strict';

// ------------------------------------------------------- фейковый Tauri
const calls = [];
const listeners = new Map();
let callbackId = 0;
const callbacks = new Map();

globalThis.window = {
  __TAURI_INTERNALS__: {
    metadata: { version: '2.12.5' },
    invoke: async (command, args) => {
      calls.push({ command, args });
      if (command === 'plugin:event|listen') {
        listeners.set(args.event, args.handler);
        return listeners.size;
      }
      if (command === 'mic_state') {
        return { on: args.on, changed: true, changed_at_ms: 1 };
      }
      if (command === 'webrtc_report') {
        return {
          platform: 'linux',
          setting_enabled: true,
          webkit_version: '2.54.0',
          gst_webrtc_present: true,
          gst_nice_present: true,
          advice: 'используйте браузер',
        };
      }
      if (command === 'plugin:event|unlisten') return null;
      return null;
    },
    transformCallback: (fn) => {
      const id = ++callbackId;
      callbacks.set(id, fn);
      return id;
    },
  },
};
globalThis.document = {
  documentElement: { dataset: {} },
  dispatchEvent: () => true,
  addEventListener: () => {},
};
globalThis.CustomEvent = class {
  constructor(type, options) {
    this.type = type;
    this.detail = options?.detail;
  }
};

// ------------------------------------------------------------- мини-шина
/** Копия контракта `bus` из static/js/utils.js: on/emit поверх EventTarget. */
function createBus() {
  const handlers = new Map();
  return {
    on(type, handler) {
      if (!handlers.has(type)) handlers.set(type, new Set());
      handlers.get(type).add(handler);
      return () => handlers.get(type)?.delete(handler);
    },
    emit(type, detail) {
      handlers.get(type)?.forEach((handler) => handler(detail));
      if (globalThis.__testBusHandlers) {
        globalThis.__testBusHandlers.get(type)?.forEach((handler) => handler(detail));
      }
    },
  };
}

function emitFromRust(event, payload) {
  const id = listeners.get(event);
  assert.ok(id, `нет подписки на ${event}`);
  callbacks.get(id)({ event, id, payload });
}

const { attachVoiceBridge } = await import('../voice-bridge.js');
const { EVENTS } = await import('../events.js');

const bus = createBus();
const toasts = [];

let muted = true;
let joined = false;

const bridge = attachVoiceBridge({
  bus,
  toggleMute: () => {
    muted = !muted;
    bus.emit('voice:mute-changed', { muted });
    return muted;
  },
  setMuted: (value) => {
    muted = Boolean(value);
    bus.emit('voice:mute-changed', { muted });
    return muted;
  },
  inVoice: () => joined,
  toast: (message) => toasts.push(message),
});

// Ждём, пока `listen()` разрешится (он асинхронный).
await new Promise((resolve) => setTimeout(resolve, 20));

const micCalls = () => calls.filter((call) => call.command === 'mic_state');
const lastMic = () => micCalls().at(-1)?.args.on;

// --------------------------------------------------------------- сценарии

// 1. Вход в канал → трей должен узнать «микрофон живой».
joined = true;
bus.emit('voice:joined', { room: 'general' });
await new Promise((r) => setTimeout(r, 10));
assert.equal(lastMic(), true, 'после voice:joined в Rust уходит on: true');
assert.equal(globalThis.document.documentElement.dataset.mic, 'on');

// 2. Мьют из UI → on: false.
muted = true;
bus.emit('voice:mute-changed', { muted: true });
await new Promise((r) => setTimeout(r, 10));
assert.equal(lastMic(), false, 'мьют в UI гасит иконку');
assert.equal(globalThis.document.documentElement.dataset.mic, 'off');

// 3. Хоткей из Rust вне канала — игнорируется.
//    (Сам выход из канала — законное изменение: микрофон перестал передавать
//    звук, трей должен погаснуть. Поэтому отсечку делаем ПОСЛЕ voice:left.)
bus.emit('voice:left', { room: 'general' });
joined = false;
await new Promise((r) => setTimeout(r, 10));
assert.equal(lastMic(), false, 'после voice:left трей гаснет');
const before = micCalls().length;
emitFromRust(EVENTS.HOTKEY_TOGGLE, null);
await new Promise((r) => setTimeout(r, 10));
assert.equal(micCalls().length, before, 'вне звонка хоткей не трогает Rust');

// 4. Хоткей в канале — переключает микрофон и обновляет трей.
joined = true;
bus.emit('voice:joined', { room: 'general' });
muted = true;
bus.emit('voice:mute-changed', { muted: true });
await new Promise((r) => setTimeout(r, 10));
emitFromRust(EVENTS.HOTKEY_TOGGLE, null);
await new Promise((r) => setTimeout(r, 10));
assert.equal(muted, false, 'хоткей включил микрофон');
assert.equal(lastMic(), true, 'трей получил on: true');

// 5. Push-to-talk: нажали — включили, отпустили — вернули как было.
muted = true;
bus.emit('voice:mute-changed', { muted: true });
emitFromRust(EVENTS.PTT_PRESSED, null);
await new Promise((r) => setTimeout(r, 5));
assert.equal(muted, false, 'PTT: нажатие включает');
emitFromRust(EVENTS.PTT_RELEASED, null);
await new Promise((r) => setTimeout(r, 5));
assert.equal(muted, true, 'PTT: отпускание возвращает мьют');

// 6. Ошибка хоткея доходит до тоста.
emitFromRust(EVENTS.HOTKEY_ERROR, 'Комбинация занята');
assert.ok(toasts.at(-1)?.includes('занята'), 'ошибка хоткея видна в UI');

// 7. Клик по уведомлению превращается в привычное событие веб-версии.
let openedRoom = null;
bus.on('notify:open-room', ({ room }) => {
  openedRoom = room;
});
emitFromRust(EVENTS.NOTIFY_OPEN_ROOM, 'random');
assert.equal(openedRoom, 'random', 'клик по тосту открывает комнату');

// 8. Нет RTCPeerConnection → пользователь получает объяснение, а вход
//    в канал блокируется до падения voice.js.
//    Подменяем глобальный конструктор: проверка живёт в desktop.js.
const realRtc = globalThis.RTCPeerConnection;
globalThis.RTCPeerConnection = undefined;

const bus2 = createBus();
const toasts2 = [];
const bridge2 = attachVoiceBridge({
  bus: bus2,
  toggleMute: () => {},
  inVoice: () => true,
  toast: (message) => toasts2.push(message),
});
await new Promise((r) => setTimeout(r, 30));

assert.ok(
  toasts2.some((message) => message.includes('WebRTC')),
  'без RTCPeerConnection показывается предупреждение',
);
assert.equal(
  globalThis.document.documentElement.dataset.rtc,
  'off',
  'в DOM выставлен признак отсутствия WebRTC',
);

let blocked = false;
const fakeEvent = { preventDefault: () => { blocked = true; } };
bus2.emit('voice:before-join', fakeEvent);
assert.ok(blocked, 'вход в канал заблокирован, если голоса не будет');

bridge2.detach();
if (realRtc) globalThis.RTCPeerConnection = realRtc;

bridge.detach();
console.log('✓ все сценарии моста прошли:', micCalls().length, 'вызовов mic-state');
