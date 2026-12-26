import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { setActivePinia, createPinia } from 'pinia';
import { mount, flushPromises } from '@vue/test-utils';

/**
 * Simulador de libmpv con estado real + latencia IPC configurable.
 * Permite probar de forma sintética todas las transiciones reales de App.vue + VideoPlayer.vue.
 */
const sim = vi.hoisted(() => {
  if (typeof window !== 'undefined') {
    window.__TAURI_INTERNALS__ = { transformCallback: () => {} };
  }
  const eventListeners = new Map(); // Tauri event name -> Set<cb>
  let mpvEventCb = null;

  const mpvState = {
    initialized: false,
    ipcDelayMs: 15,
    ignorePromoLoadfile: false,
    props: {
      pause: false,
      'loop-file': 'inf',
      'keep-open': 'yes',
      panscan: 1.0,
      hwdec: 'd3d11va',
      path: '',
      'time-pos': 0,
    },
    playlist: [],
    commandLog: [],
  };

  const resetSim = () => {
    eventListeners.clear();
    mpvEventCb = null;
    mpvState.initialized = false;
    mpvState.ipcDelayMs = 15;
    mpvState.ignorePromoLoadfile = false;
    mpvState.props = {
      pause: false,
      'loop-file': 'inf',
      'keep-open': 'yes',
      panscan: 1.0,
      hwdec: 'd3d11va',
      path: '',
      'time-pos': 0,
    };
    mpvState.playlist = [];
    mpvState.commandLog = [];
  };

  const emitMpv = (ev) => {
    if (mpvEventCb) mpvEventCb(ev);
  };

  const emitTauri = (name, payload) => {
    const set = eventListeners.get(name);
    if (set) {
      for (const cb of set) cb({ event: name, payload });
    }
  };

  const delay = () =>
    mpvState.ipcDelayMs > 0
      ? new Promise((r) => setTimeout(r, mpvState.ipcDelayMs))
      : Promise.resolve();

  const libmpvMock = {
    init: vi.fn(async ({ initialOptions }) => {
      await delay();
      mpvState.initialized = true;
      Object.assign(mpvState.props, initialOptions || {});
      return null;
    }),
    setProperty: vi.fn(async (name, value) => {
      await delay();
      mpvState.props[name] = value;
      mpvState.commandLog.push(`set:${name}=${value}`);
      if (name === 'pause') {
        emitMpv({ event: 'property-change', name: 'pause', data: Boolean(value) });
        // Si se despausa un archivo cargado, emitir fotograma activo (time-pos > 0)
        if (!value && mpvState.props.path) {
          mpvState.props['time-pos'] = 0.25;
          emitMpv({ event: 'property-change', name: 'path', data: mpvState.props.path });
          emitMpv({ event: 'property-change', name: 'time-pos', data: 0.25 });
        }
      }
      return null;
    }),
    command: vi.fn(async (cmd, args) => {
      await delay();
      mpvState.commandLog.push(`cmd:${cmd}:${(args || []).join('|')}`);
      if (cmd === 'loadfile') {
        const [filePath, mode] = args;
        const isBg = String(filePath).toLowerCase().includes('background-');
        if (!isBg && mpvState.ignorePromoLoadfile) {
          // Simular fallo extremo: MPV ignora el loadfile promo y mantiene background corriendo
          emitMpv({ event: 'property-change', name: 'path', data: mpvState.props.path });
          emitMpv({ event: 'property-change', name: 'time-pos', data: 14.5 });
          return null;
        }
        if (mode === 'replace') {
          mpvState.playlist = [filePath];
          mpvState.props.path = filePath;
          mpvState.props['time-pos'] = 0;
          emitMpv({ event: 'property-change', name: 'path', data: filePath });
        } else if (mode === 'append') {
          mpvState.playlist.push(filePath);
        }
      }
      return null;
    }),
    listenEvents: vi.fn(async (cb) => {
      mpvEventCb = cb;
      return () => {
        if (mpvEventCb === cb) mpvEventCb = null;
      };
    }),
  };

  const tauriMocks = {
    getSystemSpecs: vi.fn().mockResolvedValue({
      brand: 'ASUS',
      model: 'ZenBook 14',
      processor: 'Intel Core Ultra 7 155H',
      gpu: 'NVIDIA RTX 4060',
      ram: '16GB',
      storage: '1TB SSD',
      display: '1920 x 1080 (Full HD)',
      os: 'Windows 11 Home',
      cores: 16,
      threads: 22,
    }),
    getVideoPath: vi.fn().mockResolvedValue('C:\\Resources'),
    checkFileExists: vi.fn().mockResolvedValue(true),
    setMaxBrightness: vi.fn().mockResolvedValue(null),
    setAlwaysOnTop: vi.fn().mockResolvedValue(null),
    setAppMode: vi.fn().mockResolvedValue(null),
    getAppMode: vi.fn().mockResolvedValue('infoView'),
    notifyUserActivity: vi.fn().mockResolvedValue(null),
    notifyPlaylistFinished: vi.fn().mockResolvedValue(null),
    closeSplashscreen: vi.fn().mockResolvedValue(null),
    sendHeartbeat: vi.fn().mockResolvedValue(null),
    getMemoryStatus: vi.fn().mockResolvedValue({
      total_mb: 16384,
      used_mb: 6000,
      available_mb: 10384,
      used_percent: 36.6,
      is_low_memory: false,
      is_critical: false,
    }),
    trimMemory: vi.fn().mockResolvedValue(null),
    restoreApp: vi.fn().mockResolvedValue(null),
    minimizeApp: vi.fn().mockResolvedValue(null),
    restartApp: vi.fn().mockResolvedValue(null),
    quitApp: vi.fn().mockResolvedValue(null),
  };

  return {
    eventListeners,
    mpvState,
    resetSim,
    emitMpv,
    emitTauri,
    libmpvMock,
    tauriMocks,
  };
});

vi.mock('tauri-plugin-libmpv-api', () => sim.libmpvMock);

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name, cb) => {
    if (!sim.eventListeners.has(name)) sim.eventListeners.set(name, new Set());
    sim.eventListeners.get(name).add(cb);
    return () => {
      sim.eventListeners.get(name)?.delete(cb);
    };
  }),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn().mockResolvedValue(null),
  convertFileSrc: vi.fn((p) => `asset://${p}`),
}));

vi.mock('@tauri-apps/api/webviewWindow', () => ({
  getCurrentWebviewWindow: () => ({
    show: vi.fn().mockResolvedValue(null),
    setFocus: vi.fn().mockResolvedValue(null),
  }),
}));

vi.mock('@tauri-apps/plugin-store', () => {
  class FakeLazyStore {
    constructor() {
      this.data = new Map([
        [
          'specs',
          {
            brand: 'ASUS',
            model: 'ZenBook 14',
            store: 'falabella',
            firstStartCompleted: true,
            adminPassword: 'demo',
            customLandingVideoPath: '__GENERIC_LANDING__',
            customVideoPaths: [
              { name: 'Promo 1', path: '__ASUS_PROMO__' },
              { name: 'Promo 2', path: '__GENERIC_PROMO__' },
              { name: '', path: '' },
            ],
          },
        ],
      ]);
    }
    async get(k) {
      return this.data.get(k);
    }
    async set(k, v) {
      this.data.set(k, v);
    }
    async save() {}
  }
  return { LazyStore: FakeLazyStore };
});

vi.mock('../src/api/tauriApi', () => ({
  tauriAPI: sim.tauriMocks,
  notify: vi.fn(),
}));

import App from '../src/App.vue';
import { useSpecsStore } from '../src/store/specs';
import { mpvController, isBackgroundVideoPath } from '../src/utils/mpvController';

const mountRealApp = async () => {
  window.__TAURI_INTERNALS__ = { transformCallback: () => {} };

  // Stub HTMLMediaElement.play/pause/load en happy-dom
  HTMLMediaElement.prototype.play = vi.fn().mockResolvedValue(undefined);
  HTMLMediaElement.prototype.pause = vi.fn();
  HTMLMediaElement.prototype.load = vi.fn();

  const wrapper = mount(App, {
    attachTo: document.body,
  });

  // Dejar completar onMounted + initMpvGlobal + playBgVideoNative
  await vi.advanceTimersByTimeAsync(400);
  await flushPromises();
  return wrapper;
};

describe('Pruebas Sintéticas de Transiciones y Estrés (App.vue + VideoPlayer + mpvController)', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    setActivePinia(createPinia());
    sim.resetSim();
    mpvController.cleanup();
    vi.clearAllMocks();
  });

  afterEach(() => {
    mpvController.cleanup();
    vi.useRealTimers();
    document.body.innerHTML = '';
  });

  it('Estrés: 10 ciclos consecutivos InfoView <-> InactivityVideo (por EOF y por actividad) sin desincronización', async () => {
    const wrapper = await mountRealApp();
    const store = useSpecsStore();

    // Estado inicial: InfoView con background-*.mp4 en loop infinito
    expect(store.isMpvReady).toBe(true);
    expect(store.isVideoMode).toBe(false);
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(true);
    expect(sim.mpvState.props['loop-file']).toBe('inf');
    expect(sim.mpvState.props.pause).toBe(false);

    for (let cycle = 1; cycle <= 10; cycle++) {
      // 1. Rust dispara entrada a InactivityVideo
      sim.emitTauri('app-mode-changed', 'inactivityVideo');
      await vi.advanceTimersByTimeAsync(600);
      await flushPromises();

      // Invariantes estrictas de InactivityVideo
      expect(store.isVideoMode).toBe(true);
      expect(wrapper.find('#video-view').exists()).toBe(true);
      expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(false);
      expect(sim.mpvState.props['loop-file']).toBe('no');
      expect(sim.mpvState.props['keep-open']).toBe('no');
      expect(sim.mpvState.props.pause).toBe(false);
      expect(sim.mpvState.playlist.length).toBe(2);

      // Nunca debe llamar restoreApp innecesariamente al entrar desde InfoView
      expect(sim.tauriMocks.restoreApp).not.toHaveBeenCalled();

      // 2. Alternar forma de salida: ciclos pares terminan por EOF de los 2 videos; impares por actividad
      if (cycle % 2 === 0) {
        // Fin video 1 -> pasa a video 2
        sim.emitMpv({ event: 'end-file', reason: 'eof' });
        await vi.advanceTimersByTimeAsync(100);
        await flushPromises();
        expect(store.isVideoMode).toBe(true);

        // Fin video 2 -> sale a InfoView
        sim.emitMpv({ event: 'end-file', reason: 'eof' });
      } else {
        // Actividad física reportada por Rust
        sim.emitTauri('app-mode-changed', 'infoView');
      }

      await vi.advanceTimersByTimeAsync(400);
      await flushPromises();

      // Invariantes estrictas de InfoView tras salir
      expect(store.isVideoMode).toBe(false);
      expect(wrapper.find('#video-view').exists()).toBe(false);
      expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(true);
      expect(sim.mpvState.props['loop-file']).toBe('inf');
      expect(sim.mpvState.props['keep-open']).toBe('yes');
      expect(sim.mpvState.props.pause).toBe(false);
    }

    wrapper.unmount();
  });

  it('Transición desde Modal abierto (app-mode-changed antes de close-all-modals) nunca carga background sobre promo', async () => {
    const wrapper = await mountRealApp();
    const store = useSpecsStore();

    // Abrir modal (4 clics en hotspot de ajustes -> abre PasswordModal)
    for (let i = 0; i < 4; i++) {
      document.getElementById('settings-hotspot')?.click();
    }
    await vi.advanceTimersByTimeAsync(100);
    await flushPromises();

    expect(store.isModalOpen).toBe(true);
    expect(sim.mpvState.props.pause).toBe(true);

    // Rust dispara inactividad tras 90s con modal abierto (orden fijo: app-mode-changed -> close-all-modals)
    sim.emitTauri('app-mode-changed', 'inactivityVideo');
    sim.emitTauri('close-all-modals', null);

    await vi.advanceTimersByTimeAsync(600);
    await flushPromises();

    // El modal debe estar cerrado, la app en InactivityVideo y MPV reproduciendo promo (NUNCA background)
    expect(store.isModalOpen).toBe(false);
    expect(store.isVideoMode).toBe(true);
    expect(wrapper.find('#video-view').exists()).toBe(true);
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(false);
    expect(sim.mpvState.props['loop-file']).toBe('no');
    expect(sim.mpvState.props.pause).toBe(false);

    wrapper.unmount();
  });

  it('Ráfagas rápidas con latencia IPC alta (60ms): al estabilizarse siempre coincide UI y archivo en MPV', async () => {
    sim.mpvState.ipcDelayMs = 60;
    const wrapper = await mountRealApp();
    const store = useSpecsStore();

    // Ráfaga caótica de cambios de modo cada 25ms (más rápido que el IPC de 60ms)
    sim.emitTauri('app-mode-changed', 'inactivityVideo');
    await vi.advanceTimersByTimeAsync(25);
    sim.emitTauri('app-mode-changed', 'infoView');
    await vi.advanceTimersByTimeAsync(25);
    sim.emitTauri('app-mode-changed', 'inactivityVideo');
    await vi.advanceTimersByTimeAsync(25);
    sim.emitTauri('app-mode-changed', 'infoView');
    await vi.advanceTimersByTimeAsync(25);
    sim.emitTauri('app-mode-changed', 'inactivityVideo');

    // Esperar a que la cola serializada drene por completo
    await vi.advanceTimersByTimeAsync(1200);
    await flushPromises();

    expect(store.isVideoMode).toBe(true);
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(false);
    expect(sim.mpvState.props['loop-file']).toBe('no');
    expect(sim.mpvState.props.pause).toBe(false);

    // Ahora ráfaga inversa terminando en InfoView
    sim.emitTauri('app-mode-changed', 'infoView');
    await vi.advanceTimersByTimeAsync(25);
    sim.emitTauri('app-mode-changed', 'inactivityVideo');
    await vi.advanceTimersByTimeAsync(25);
    sim.emitTauri('app-mode-changed', 'infoView');

    await vi.advanceTimersByTimeAsync(1200);
    await flushPromises();

    expect(store.isVideoMode).toBe(false);
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(true);
    expect(sim.mpvState.props['loop-file']).toBe('inf');
    expect(sim.mpvState.props.pause).toBe(false);

    wrapper.unmount();
  });

  it('Inyección de fallo: si MPV ignora loadfile promo y sigue en background, se auto-recupera y restaura la UI (nunca queda atrapado)', async () => {
    const wrapper = await mountRealApp();
    const store = useSpecsStore();

    // Inyectar fallo extremo: MPV ignora todos los loadfile promocionales y sigue reportando background-*.mp4
    sim.mpvState.ignorePromoLoadfile = true;

    sim.emitTauri('app-mode-changed', 'inactivityVideo');
    await vi.advanceTimersByTimeAsync(500);
    await flushPromises();

    // En este punto MPV sigue atascado en background-*.mp4
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(true);

    // Avanzar para que el watchdog de VideoPlayer (y/o el de coherencia) agote los reintentos y recupere InfoView
    await vi.advanceTimersByTimeAsync(15000);
    await flushPromises();

    // La interfaz DEBE haberse restaurado automáticamente (jamás quedar oculta con solo background corriendo)
    expect(store.isVideoMode).toBe(false);
    expect(wrapper.find('#video-view').exists()).toBe(false);
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(true);

    wrapper.unmount();
  });

  it('Inyección de fallo inverso: si MPV queda pausado o en un promo estando en InfoView, el Watchdog de Coherencia recarga el fondo', async () => {
    const wrapper = await mountRealApp();
    const store = useSpecsStore();

    expect(store.isVideoMode).toBe(false);
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(true);

    // Simular corrupción externa: MPV quedó pausado y apuntando a un video promocional mientras la UI está en InfoView
    sim.mpvState.props.path = 'C:\\Resources\\videos\\assets\\brand_a\\v_a_p.mp4';
    sim.mpvState.props.pause = true;
    sim.emitMpv({ event: 'property-change', name: 'path', data: sim.mpvState.props.path });
    sim.emitMpv({ event: 'property-change', name: 'pause', data: true });

    // Avanzar 1 tick del watchdog de coherencia (10s) + tiempo de recarga
    await vi.advanceTimersByTimeAsync(10500);
    await flushPromises();

    // El watchdog debe haber recargado automáticamente el video de fondo
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(true);
    expect(sim.mpvState.props['loop-file']).toBe('inf');
    expect(sim.mpvState.props.pause).toBe(false);

    wrapper.unmount();
  });

  it('Flujo completo "Prueba esta PC": pause-info-videos -> trigger-inactivity-video -> system-activity-detected -> InfoView con fondo activo', async () => {
    const wrapper = await mountRealApp();
    const store = useSpecsStore();

    // 1. Usuario pulsa "Prueba esta PC" -> Rust emite pause-info-videos
    sim.emitTauri('pause-info-videos', null);
    await vi.advanceTimersByTimeAsync(200);
    await flushPromises();
    expect(sim.mpvState.props.pause).toBe(true);

    // 2. Pasan 90s minimizado -> Rust restaura emitiendo trigger-inactivity-video
    sim.emitTauri('trigger-inactivity-video', null);
    await vi.advanceTimersByTimeAsync(600);
    await flushPromises();

    expect(store.isVideoMode).toBe(true);
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(false);
    expect(sim.mpvState.props['loop-file']).toBe('no');
    expect(sim.mpvState.props.pause).toBe(false);

    // 3. Usuario interactúa -> Rust emite system-activity-detected
    sim.emitTauri('system-activity-detected', null);
    await vi.advanceTimersByTimeAsync(600);
    await flushPromises();

    expect(store.isVideoMode).toBe(false);
    expect(wrapper.find('#video-view').exists()).toBe(false);
    expect(isBackgroundVideoPath(sim.mpvState.props.path)).toBe(true);
    expect(sim.mpvState.props['loop-file']).toBe('inf');
    expect(sim.mpvState.props.pause).toBe(false);

    wrapper.unmount();
  });
});
