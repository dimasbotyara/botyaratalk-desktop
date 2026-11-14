/**
 * Логика экрана настройки.
 *
 * Общается с Rust через `invoke()` (имена — ровно как у функций в Rust,
 * Tauri сверяет их с ACL буквально, поэтому `setup_state`, а не `setup-state`):
 *   setup_state  — что показать при открытии (прошлый адрес, язык, ошибки)
 *   setup_test   — пинг сервера на 5 секунд
 *   setup_save   — сохранить адрес и язык, открыть главное окно
 *   server_retry — повторить попытку с уже сохранённым адресом
 *
 * Никаких зависимостей: страница должна грузиться мгновенно и работать,
 * даже если основной сервер лежит.
 */

const tauri = window.__TAURI_INTERNALS__;

// ---------------------------------------------------------------- переводы

const STRINGS = {
  ru: {
    'brand.sub': 'desktop client',
    'lang.label': 'Язык интерфейса',
    'step.1': 'Адрес сервера в вашей локальной сети',
    'step.2': 'Проверка соединения и сертификата',
    'step.3': 'Вход в мессенджер и микрофон',
    'footer.version': 'Версия',
    title: 'К какому серверу подключиться?',
    lead:
      'Введите адрес, который botyaratalk напечатал при запуске ' +
      '(например, <code>https://192.168.1.42:14098</code>).',
    'field.server': 'Адрес сервера',
    'field.cert':
      'Разрешать самоподписанный сертификат. Нужно почти всегда: локальный сервер ' +
      'работает по HTTPS с сертификатом, который он выдал сам — без этого WebView ' +
      'не покажет страницу, а микрофон и камера не получат доступ.',
    'hint.scheme': 'Можно без схемы и порта — подставим <code>https://</code> и <code>:{port}</code>.',
    'btn.test': 'Проверить',
    'btn.testing': 'Проверяю…',
    'btn.connect': 'Подключиться',
    'btn.connecting': 'Подключаюсь…',
    'btn.retry': 'Попробовать снова',
    'btn.retrying': 'Пробую снова…',
    'btn.change': 'Другой сервер',
    'tips.summary': 'Не подключается?',
    'tips.1': 'Сервер должен быть запущен командой <code>python run.py</code> и слушать порт {port}.',
    'tips.2': 'Проверьте, что компьютер и сервер в одной сети и адрес из вывода консоли.',
    'tips.3': 'Брандмауэр может блокировать порт — разрешите входящие для Python.',
    'tips.4': 'Если адрес меняется, его можно поменять из трея: «Сменить сервер…».',

    'st.prev': 'Сохранён предыдущий адрес — можно изменить или подключиться.',
    'st.hint': 'Нажмите «Проверить» или «Подключиться».',
    'st.willSave': 'будет сохранено как {url}',
    'st.needAddress': 'Сначала введите адрес сервера',
    'st.badAddress': 'Адрес не похож на IP или домен — проверьте написание',
    'st.pinging': 'Проверяю сервер 5 секунд…',
    'st.pingingMeta': 'перебираю попытки, чтобы исключить случайную потерю пакета',
    'st.ok': 'Сервер отвечает: {code}',
    'st.okSelfSigned': 'самоподписанный сертификат — для локальной сети это нормально',
    'st.saving': 'Сохраняю настройку и открываю мессенджер…',
    'st.saved': 'Готово: {server}',
    'st.savedMeta': 'Открываю окно мессенджера на языке {lang}…',
    'st.retrying': 'Пробую открыть сервер ещё раз…',
    'st.retryOk': 'Сервер снова на связи: {server}',
    'st.loadFail': 'Не удалось прочитать настройки: {error}',
    'st.checkFail': 'Проверка не удалась: {error}',
    'st.saveFail': 'Не удалось подключиться: {error}',
    'st.retryFail': 'Сервер по-прежнему не отвечает: {error}',
    'st.attempt': 'попытка {done}…',
    'st.attempts': 'попыток: {done} из {total}',
    'st.rtt': 'средний отклик {ms} мс',
    'st.loss': 'потеряно {percent} % пакетов',
    'st.loss100': '100 % потерь — ни одна из {attempts} попыток не дошла',
    'st.noServer': 'Сначала введите адрес и подключитесь к серверу',
    'err.dns': 'Не удалось найти такой адрес в сети',
    'err.refused': 'Сервер найден, но порт закрыт — приложение на нём не запущено',
    'err.timeout': 'Сервер не ответил за отведённое время',
    'err.tls': 'Соединение установлено, но TLS-рукопожатие не прошло',
    'err.http': 'Сервер ответил, но не отдал страницу мессенджера',
    'err.100': 'Сервер не отвечает (100 % потерь)',
    'st.checkedPort': 'Проверяли порт {port}',
    'err.hint.dns':
      'Проверьте адрес: он должен быть IP (например 192.168.1.42) или имя из сети, а не внешний сайт.',
    'err.hint.refused':
      'Запустите сервер командой python run.py и убедитесь, что он слушает именно этот порт.',
    'err.hint.timeout':
      'Если меняли порт на сервере, укажите его в адресе явно: 192.168.1.42:{port}. Без порта подставляется {port}. Брандмауэр тоже может блокировать порт.',
    'err.hint.tls':
      'Включите «Разрешать самоподписанный сертификат» или перезапустите сервер — он выдаст новый сертификат.',
    'err.hint.http':
      'Похоже, по этому адресу работает что-то другое. Проверьте порт и адрес в консоли сервера.',
  },
  en: {
    'brand.sub': 'desktop client',
    'lang.label': 'Interface language',
    'step.1': 'Server address in your local network',
    'step.2': 'Checking connection and certificate',
    'step.3': 'Sign in and enable the microphone',
    'footer.version': 'Version',
    title: 'Which server should we connect to?',
    lead:
      'Enter the address botyaratalk printed on startup ' +
      '(for example <code>https://192.168.1.42:14098</code>).',
    'field.server': 'Server address',
    'field.cert':
      'Allow a self-signed certificate. You almost always need this: the local server ' +
      'runs over HTTPS with a certificate it issued itself — without it the WebView ' +
      'will not show the page and the microphone and camera stay locked.',
    'hint.scheme': 'Scheme and port are optional — we add <code>https://</code> and <code>:{port}</code>.',
    'btn.test': 'Test',
    'btn.testing': 'Testing…',
    'btn.connect': 'Connect',
    'btn.connecting': 'Connecting…',
    'btn.retry': 'Try again',
    'btn.retrying': 'Retrying…',
    'btn.change': 'Another server',
    'tips.summary': 'Cannot connect?',
    'tips.1': 'The server must be running (<code>python run.py</code>) and listening on port {port}.',
    'tips.2': 'Make sure the computer and the server are on the same network and check the address in its console.',
    'tips.3': 'A firewall may block the port — allow incoming connections for Python.',
    'tips.4': 'You can change the address later from the tray: “Change server…”.',

    'st.prev': 'A previously saved address is filled in — edit it or connect.',
    'st.hint': 'Press “Test” or “Connect”.',
    'st.willSave': 'will be saved as {url}',
    'st.needAddress': 'Enter the server address first',
    'st.badAddress': 'That does not look like an IP or host name — check the spelling',
    'st.pinging': 'Pinging the server for 5 seconds…',
    'st.pingingMeta': 'retrying so a single lost packet does not decide the result',
    'st.ok': 'Server responds: {code}',
    'st.okSelfSigned': 'self-signed certificate — normal for a local network',
    'st.saving': 'Saving settings and opening the messenger…',
    'st.saved': 'Done: {server}',
    'st.savedMeta': 'Opening the messenger in {lang}…',
    'st.retrying': 'Trying to open the server again…',
    'st.retryOk': 'The server is back: {server}',
    'st.loadFail': 'Could not read the settings: {error}',
    'st.checkFail': 'Test failed: {error}',
    'st.saveFail': 'Could not connect: {error}',
    'st.retryFail': 'The server still does not respond: {error}',
    'st.attempt': 'attempt {done}…',
    'st.attempts': 'attempt {done} of {total}',
    'st.rtt': 'average response {ms} ms',
    'st.loss': '{percent} % packets lost',
    'st.loss100': '100 % packet loss — none of {attempts} attempts got through',
    'st.noServer': 'Enter an address and connect to a server first',
    'err.dns': 'That address could not be resolved',
    'err.refused': 'Host found, but the port is closed — nothing is running there',
    'err.timeout': 'The server did not answer in time',
    'err.tls': 'Connection established, but the TLS handshake failed',
    'err.http': 'The server answered but did not serve the messenger page',
    'err.100': 'The server does not respond (100 % packet loss)',
    'st.checkedPort': 'Checked port {port}',
    'err.hint.dns': 'Check the address: it should be a LAN IP (e.g. 192.168.1.42) or host name, not an external site.',
    'err.hint.refused': 'Start the server with python run.py and make sure it listens on this exact port.',
    'err.hint.timeout': 'If you changed the server port, put it in the address explicitly: 192.168.1.42:{port}. Without a port we use {port}. A firewall may block it too.',
    'err.hint.tls': 'Enable “Allow a self-signed certificate”, or restart the server so it issues a new one.',
    'err.hint.http': 'Something else seems to answer on this address. Check the port and the address in the server console.',
  },
};

/** Язык экрана. `ru` по умолчанию — как в остальном проекте. */
let lang = 'ru';

function t(key, params = {}) {
  // Подставляем порт по умолчанию во все строки, где есть `{port}`:
  // «подставим :14098» должно совпадать с тем, что реально сделает Rust.
  params = { port: state.defaultPort || FALLBACK_PORT, ...params };
  const table = STRINGS[lang] || STRINGS.ru;
  const template = table[key] ?? STRINGS.ru[key] ?? key;
  return template.replace(/\{(\w+)\}/g, (match, name) =>
    params[name] !== undefined && params[name] !== null ? String(params[name]) : match,
  );
}

/** Перерисовать все `data-i18n` / `data-i18n-html` узлы. */
function applyLang(next, { persist = true } = {}) {
  lang = next === 'en' ? 'en' : 'ru';
  document.documentElement.lang = lang;
  document.documentElement.dataset.lang = lang;

  document.querySelectorAll('[data-i18n]').forEach((node) => {
    node.textContent = t(node.dataset.i18n);
  });
  // `html`-вариант нужен там, где в тексте живут <code> — верстаем сами,
  // строки статичны и в них нет пользовательских данных.
  document.querySelectorAll('[data-i18n-html]').forEach((node) => {
    node.innerHTML = t(node.dataset.i18nHtml);
  });
  document.querySelectorAll('.lang-btn').forEach((button) => {
    button.setAttribute('aria-pressed', String(button.dataset.lang === lang));
  });

  document.title =
    lang === 'en' ? 'botyaratalk — connect to a server' : 'botyaratalk — подключение к серверу';
  if (persist && el.form) el.form.dataset.lang = lang;

  // Кнопки в «занятом» состоянии и текущий статус перерисовываем на новом
  // языке: иначе после переключения остаётся текст на прежнем.
  if (state.busy) syncBusyLabels();
  renderStatus();
}

// ------------------------------------------------------------------ DOM

const el = {
  form: document.getElementById('form'),
  server: document.getElementById('server'),
  allowInvalid: document.getElementById('allow-invalid'),
  test: document.getElementById('test'),
  connect: document.getElementById('connect'),
  retry: document.getElementById('retry'),
  changeServer: document.getElementById('change-server'),
  status: document.getElementById('status'),
  statusText: document.getElementById('status-text'),
  statusMeta: document.getElementById('status-meta'),
  version: document.getElementById('version'),
  configPath: document.getElementById('config-path'),
  stepServer: document.getElementById('step-server'),
  stepCheck: document.getElementById('step-check'),
  stepReady: document.getElementById('step-ready'),
  ping: document.getElementById('ping'),
  pingFill: document.getElementById('ping-fill'),
  pingAttempts: document.getElementById('ping-attempts'),
  pingRtt: document.getElementById('ping-rtt'),
};

/** Состояние страницы (минимальное). */
const state = {
  busy: false,
  mode: null, // 'test' | 'connect' | 'retry'
  /** Последний адрес, по которому запускали проверку. */
  lastAddress: '',
  /** Порт по умолчанию из конфига (`default_port` в config.json). */
  defaultPort: null,
  serverValid: false,
  hasSavedServer: false,
  /** Последний статус в виде {tone, text, meta} — чтобы переводить его при смене языка. */
  status: null,
};

// ------------------------------------------------------------- утилиты UI

function setStep(node, done) {
  node.dataset.done = done ? 'true' : 'false';
}

/**
 * Показать статус. `text`/`meta` можно передать строкой (тогда она не
 * переводится) или объектом `{key, params}` — второй вариант переживает
 * смену языка: при переключении RU/EN статус перерисовывается заново.
 */
function setStatus(tone, text, meta = '') {
  if (!tone) {
    el.status.removeAttribute('data-tone');
    el.statusText.textContent = '';
    el.statusMeta.textContent = '';
    state.status = null;
    return;
  }
  state.status = { tone, text, meta };
  renderStatus();
}

function renderStatus() {
  if (!state.status) return;
  const { tone, text, meta } = state.status;
  const resolve = (value) => {
    if (typeof value === 'string') return value;
    // `{ parts: [...] }` — склейка нескольких переводимых фрагментов.
    if (Array.isArray(value.parts)) {
      return value.parts.map((part) => t(part.key, part.params || {})).join(' · ');
    }
    return t(value.key, value.params || {});
  };
  el.status.dataset.tone = tone;
  el.statusText.textContent = resolve(text);
  el.statusMeta.textContent = meta ? resolve(meta) : '';
}

function syncBusyLabels() {
  const map = {
    test: ['btn.testing', 'btn.test'],
    connect: ['btn.connecting', 'btn.connect'],
    retry: ['btn.retrying', 'btn.retry'],
  };
  Object.entries(map).forEach(([key, [busyKey, idleKey]]) => {
    const node = el[key];
    const node_key = state.busy && state.mode === key ? busyKey : idleKey;
    node.textContent = t(node_key);
  });
}

function setBusy(busy, mode = null) {
  state.busy = busy;
  state.mode = busy ? mode : null;
  el.connect.disabled = busy;
  el.test.disabled = busy;
  el.retry.disabled = busy;
  el.server.readOnly = busy;
  syncBusyLabels();
  if (!busy) hidePing();
}

/** Полоса прогона пинга. */
function showPing() {
  el.ping.hidden = false;
  el.pingFill.style.width = '0%';
  el.pingAttempts.textContent = '';
  el.pingRtt.textContent = '';
}

function updatePing(progress, attempts, total = 0, rtt = 0) {
  el.pingFill.style.width = `${Math.min(100, Math.round(progress * 100))}%`;
  el.pingAttempts.textContent = total
    ? t('st.attempts', { done: attempts, total })
    : t('st.attempt', { done: attempts });
  el.pingRtt.textContent = rtt ? t('st.rtt', { ms: rtt }) : '';
}

function hidePing() {
  el.ping.hidden = true;
}

/** Показать кнопки «Попробовать снова» / «Другой сервер» после ошибки. */
function showRecovery(show) {
  el.retry.hidden = !show || !state.hasSavedServer;
  el.changeServer.hidden = !show;
  el.connect.hidden = show && state.hasSavedServer;
}

/** Человеческое сообщение об ошибке из Rust (`{code, message}`). */
function describeError(error) {
  if (!error) return lang === 'en' ? 'Unknown error' : 'Неизвестная ошибка';
  if (typeof error === 'string') return error;
  const map = {
    invalid_address: lang === 'en' ? 'The address looks wrong' : 'Адрес выглядит некорректно',
    config_io: lang === 'en' ? 'Could not save the setting' : 'Не удалось сохранить настройку',
    system: lang === 'en' ? 'System error' : 'Системная ошибка',
    bad_input: lang === 'en' ? 'Invalid input' : 'Некорректные данные',
    not_configured: lang === 'en' ? 'No server saved yet' : 'Сервер ещё не сохранён',
  };
  const prefix = map[error.code];
  return prefix ? `${prefix}: ${error.message}` : error.message || String(error.code);
}

async function invoke(command, args = {}) {
  if (!tauri) throw new Error('страница открыта вне Tauri');
  return tauri.invoke(command, args);
}

/**
 * Предпросмотр нормализации на клиенте — ровно те же правила, что в
 * `config.rs::normalize_server`, но без сохранения.
 */
function previewNormalize(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return null;
  if (!/^[\x20-\x7e]+$/.test(trimmed)) return null; // Non-ASCII Rust отклонит.
  try {
    const withScheme = trimmed.includes('://') ? trimmed : `https://${trimmed}`;
    const url = new URL(withScheme);
    if (!['http:', 'https:'].includes(url.protocol)) return null;
    const port = url.port || String(state.defaultPort || FALLBACK_PORT);
    return `${url.protocol}//${url.hostname}:${port}`;
  } catch {
    return null;
  }
}

// -------------------------------------------------------------- начальный экран

async function boot() {
  el.version.textContent = '…';
  try {
    const info = await invoke('setup_state');
    el.version.textContent = info.version || '—';
    el.configPath.textContent = info.config_path ? `конфиг: ${info.config_path}` : '';
    if (info.default_port) {
      state.defaultPort = info.default_port;
      // Плейсхолдер показывает реальный порт, а не выдуманный пример.
      el.server.placeholder = `192.168.1.42:${state.defaultPort}`;
    }

    // Язык берём из конфига (его выбрали в прошлый раз), иначе — русский.
    applyLang(info.lang || 'ru', { persist: false });

    if (info.server) {
      el.server.value = info.server;
      state.hasSavedServer = true;
      setStep(el.stepServer, true);
      setStatus('info', { key: 'st.prev' });
    }
    el.allowInvalid.checked = info.allow_invalid_certificates !== false;

    if (info.startup_error) {
      setStatus('error', info.startup_error);
      showRecovery(true);
    }

    if (info.server && !info.startup_error) {
      el.connect.focus();
    } else {
      el.server.focus();
      el.server.select();
    }
  } catch (error) {
    setStatus('error', t('st.loadFail', { error: describeError(error) }));
  }
  updateLiveHint();
}

function updateLiveHint() {
  const preview = previewNormalize(el.server.value);
  const invalid = el.server.value.trim() !== '' && !preview;
  el.server.setAttribute('aria-invalid', invalid ? 'true' : 'false');
  state.serverValid = Boolean(preview);

  // Предпросмотр «будет сохранено как …» пишем только когда в статусе ещё
  // нет содержательного сообщения. Иначе он затирал бы результат проверки
  // (средний отклик, потери) и подсказку «что делать» после ошибки —
  // пользователь видел бы ошибку без объяснения.
  const tone = el.status.dataset.tone;
  if (preview && (!tone || tone === 'info')) {
    el.statusMeta.textContent = t('st.willSave', { url: preview });
  }
}

// ----------------------------------------------------------------- проверка

/**
 * Пинг на 5 секунд.
 *
 * Rust делает несколько попыток внутри 5-секундного окна и возвращает
 * статистику. Пока ждём — показываем прогресс по времени: `invoke` не умеет
 * стримить, но окно известно константой (5 с), поэтому считаем анимацию
 * сами. Итог всё равно берём из ответа Rust — он честный.
 */
async function check({ silent = false } = {}) {
  const raw = el.server.value.trim();
  if (!raw) {
    setStatus('warn', { key: 'st.needAddress' });
    el.server.focus();
    return false;
  }

  setBusy(true, 'test');
  showRecovery(false);
  setStatus('info', { key: 'st.pinging' }, { key: 'st.pingingMeta' });
  setStep(el.stepCheck, false);
  showPing();

  const startedAt = performance.now();
  const total = 5_000;
  const timer = setInterval(() => {
    const elapsed = performance.now() - startedAt;
    const progress = Math.min(1, elapsed / total);
    // Сколько попыток уже было — оценка по времени шага из Rust
    // (`PING_INTERVAL` + `CONNECT_TIMEOUT`). Точное число вернёт сам Rust,
    // врать заранее про «6 из 6» нельзя: при таймауте попыток меньше.
    updatePing(progress, 1 + Math.floor(elapsed / 1200));
  }, 100);

  state.lastAddress = raw;
  try {
    const result = await invoke('setup_test', { server: raw });
    clearInterval(timer);
    updatePing(1, result.attempts, result.attempts, result.average_ms || 0);

    if (result.reachable) {
      setStep(el.stepCheck, true);
      setStep(el.stepServer, true);
      const code = result.status ? `HTTP ${result.status}` : 'OK';
      // Части держим ключами, а не готовыми строками: при переключении
      // языка `renderStatus()` соберёт строку заново.
      const parts = [];
      if (result.average_ms) parts.push({ key: 'st.rtt', params: { ms: result.average_ms } });
      parts.push({ key: 'st.loss', params: { percent: result.packet_loss || 0 } });
      if (result.invalid_certificate) parts.push({ key: 'st.okSelfSigned' });

      setStatus(
        result.invalid_certificate ? 'warn' : 'ok',
        { key: 'st.ok', params: { code } },
        { parts },
      );
      showRecovery(false);
      return true;
    }

    reportFailure(result);
    return false;
  } catch (error) {
    clearInterval(timer);
    if (!silent) setStatus('error', t('st.checkFail', { error: describeError(error) }));
    showRecovery(true);
    return false;
  } finally {
    setBusy(false);
    updateLiveHint();
  }
}

/**
 * Порт из введённого адреса — или порт по умолчанию, который подставит Rust.
 *
 * Держим здесь ту же константу, что и `DEFAULT_PORT` в `config.rs`: если
 * поменяете дефолт там, поменяйте и здесь.
 */
// Порт, который Rust подставит, если его нет в адресе. Настоящее значение
// приходит из `setup_state` (`default_port`) — здесь только запасной вариант
// на случай, если поле не пришло (старая версия ядра).
const FALLBACK_PORT = 14098;

function portOf(address) {
  const match = String(address || '').match(/:(\d{2,5})\b/);
  return match ? match[1] : state.defaultPort || FALLBACK_PORT;
}

/** Внятная ошибка вместо «не отвечает»: причина + что делать. */
function reportFailure(result) {
  const reason = result.reason || 'timeout';
  const loss = result.packet_loss ?? 100;
  const isTotal = loss >= 100;

  // Заголовок выбираем по машинной причине из Rust (`reason`), а не по
  // тексту: так же он переводится при смене языка.
  const titleKey = !isTotal
    ? 'err.http'
    : reason === 'dns'
      ? 'err.dns'
      : reason === 'refused'
        ? 'err.refused'
        : reason === 'tls'
          ? 'err.tls'
          : result.attempts > 1
            ? 'err.100'
            : 'err.timeout';

  const lossPart = isTotal && result.attempts > 1
    ? { key: 'st.loss100', params: { attempts: result.attempts } }
    : { key: 'st.loss', params: { percent: loss } };

  // Подсказка «что делать» — ключ под конкретную причину; если для причины
  // своего текста нет, берём общий про таймаут.
  const hintKey = `err.hint.${reason}`;
  const hint = hintKey in STRINGS[lang] || hintKey in STRINGS.ru ? hintKey : 'err.hint.timeout';

  // Порт, который реально проверялся, — самое частое место споткнуться:
  // на сервере поменяли порт, а в адресе он не указан, и клиент честно
  // стучится в дефолтный. Показываем его явно, чтобы это было видно сразу.
  const checkedPort = result.port || portOf(state.lastAddress);
  const portPart = checkedPort ? { key: 'st.checkedPort', params: { port: checkedPort } } : null;

  setStatus('error', { key: titleKey }, { parts: [lossPart, portPart, { key: hint }].filter(Boolean) });
  setStep(el.stepCheck, false);
  showRecovery(true);
}

// -------------------------------------------------------------- сохранение

async function connect() {
  const raw = el.server.value.trim();
  if (!state.serverValid) {
    setStatus('warn', { key: 'st.badAddress' });
    el.server.focus();
    return;
  }

  setBusy(true, 'connect');
  setStatus('info', { key: 'st.saving' });

  try {
    const result = await invoke('setup_save', {
      server: raw,
      allowInvalidCertificates: el.allowInvalid.checked,
      lang,
    });
    setStep(el.stepServer, true);
    setStep(el.stepCheck, true);
    setStep(el.stepReady, true);
    setStatus(
      'ok',
      { key: 'st.saved', params: { server: result.server } },
      { key: 'st.savedMeta', params: { lang: result.lang === 'en' ? 'English' : 'русском' } },
    );
    // Окно откроет Rust; эту страницу он закроет сам.
  } catch (error) {
    setStatus('error', t('st.saveFail', { error: describeError(error) }));
    showRecovery(true);
    setBusy(false);
  }
}

/** «Попробовать снова»: не перезапускаем клиент, а просим Rust повторить. */
async function retry() {
  const raw = el.server.value.trim();

  // Если адрес в поле отличается от сохранённого — сначала сохраняем его,
  // иначе «попробовать снова» пробовало бы старый адрес (частая ловушка).
  const preview = previewNormalize(raw);
  if (raw && preview) {
    setBusy(true, 'retry');
    setStatus('info', { key: 'st.retrying' });
    try {
      const result = await invoke('server_retry');
      setStatus('ok', { key: 'st.retryOk', params: { server: result.server } });
      return;
    } catch (error) {
      setStatus('error', t('st.retryFail', { error: describeError(error) }));
      showRecovery(true);
      return;
    } finally {
      setBusy(false);
    }
  }

  if (!state.hasSavedServer) {
    setStatus('warn', { key: 'st.noServer' });
    el.server.focus();
    return;
  }

  setBusy(true, 'retry');
  setStatus('info', { key: 'st.retrying' });
  try {
    const result = await invoke('server_retry');
    setStatus('ok', t('st.retryOk', { server: result.server }));
  } catch (error) {
    setStatus('error', t('st.retryFail', { error: describeError(error) }));
    showRecovery(true);
  } finally {
    setBusy(false);
  }
}

// ------------------------------------------------------------------ события

el.form.addEventListener('submit', (event) => {
  event.preventDefault();
  if (state.busy) return;
  connect();
});

el.test.addEventListener('click', () => {
  if (state.busy) return;
  check();
});

el.retry.addEventListener('click', () => {
  if (state.busy) return;
  retry();
});

el.changeServer.addEventListener('click', () => {
  if (state.busy) return;
  showRecovery(false);
  state.hasSavedServer = false; // принудительно даём ввести новый адрес
  el.server.value = '';
  el.server.readOnly = false;
  setStep(el.stepServer, false);
  setStep(el.stepCheck, false);
  setStatus('info', { key: 'st.hint' });
  el.server.focus();
});

el.server.addEventListener('input', () => {
  setStep(el.stepCheck, false);
  showRecovery(false);
  updateLiveHint();
});

el.server.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    event.preventDefault();
    if (state.busy) return;
    state.serverValid ? connect() : check();
  }
});

// Переключение языка: сразу перерисовываем экран. В конфиг язык попадёт
// при «Подключиться» и уедет в cookie botyaratalk_lang для веб-версии.
document.querySelectorAll('.lang-btn').forEach((button) => {
  button.addEventListener('click', () => {
    if (state.busy) return;
    applyLang(button.dataset.lang);
    updateLiveHint();
    if (!el.status.dataset.tone) setStatus('info', { key: 'st.hint' });
  });
});

// Ctrl/Cmd+Enter — «Подключиться» из любого места формы.
document.addEventListener('keydown', (event) => {
  if ((event.ctrlKey || event.metaKey) && event.key === 'Enter' && !state.busy) {
    state.serverValid ? connect() : check();
  }
});

applyLang('ru', { persist: false });
boot();
