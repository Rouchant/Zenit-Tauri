import { init, command, setProperty, listenEvents } from 'tauri-plugin-libmpv-api';

const DEFAULT_IPC_TIMEOUT_MS = 2000;

export const withTimeout = (promise, ms = DEFAULT_IPC_TIMEOUT_MS) => {
  return Promise.race([
    promise,
    new Promise((_, reject) => setTimeout(() => reject(new Error(`MPV IPC timeout (${ms}ms)`)), ms))
  ]);
};

export const normalizeMediaPath = (p) => {
  if (!p) return '';
  return String(p)
    .replace(/^\\\\\?\\/, '')
    .replace(/^\/\/\?\//, '')
    .replace(/\\/g, '/')
    .toLowerCase()
    .trim();
};

export const getMediaBasename = (p) => {
  const norm = normalizeMediaPath(p);
  if (!norm) return '';
  const idx = norm.lastIndexOf('/');
  return idx >= 0 ? norm.slice(idx + 1) : norm;
};

export const isBackgroundVideoPath = (p) => {
  const base = getMediaBasename(p);
  return base.startsWith('background-');
};

export const pathsMatch = (activePath, expectedPath) => {
  const a = normalizeMediaPath(activePath);
  const b = normalizeMediaPath(expectedPath);
  if (!a || !b) return false;
  if (a === b) return true;
  return getMediaBasename(a) === getMediaBasename(b);
};

/**
 * Controlador único y serializado para la instancia compartida de libmpv.
 * Garantiza que nunca se ejecuten comandos concurrentes entre App.vue (fondo)
 * y VideoPlayer.vue (playlist de inactividad), eliminando condiciones de carrera.
 */
class MpvController {
  constructor() {
    this._queue = Promise.resolve();
    this._generation = 0;
    this._unlisten = null;
    this._expectedMode = 'idle'; // 'idle' | 'background' | 'inactivity' | 'paused'
    this._expectedPaths = [];
  }

  get generation() {
    return this._generation;
  }

  get expectedMode() {
    return this._expectedMode;
  }

  get expectedPaths() {
    return this._expectedPaths;
  }

  /**
   * Invalida de inmediato cualquier transición previa en cola o en vuelo.
   */
  invalidate() {
    this._generation++;
    return this._generation;
  }

  /**
   * Encola una tarea para ejecutarse de forma estrictamente secuencial sobre libmpv.
   */
  _enqueue(task) {
    const next = this._queue.then(task, task);
    // Mantener la cola siempre viva aunque una operación anterior falle
    this._queue = next.catch(() => {});
    return next;
  }

  /**
   * Inicializa (o reinicializa) libmpv y asegura una única suscripción activa a eventos.
   */
  async initGlobal({ options, observedProperties, onEvent }) {
    return this._enqueue(async () => {
      if (this._unlisten) {
        try {
          this._unlisten();
        } catch (e) {
          console.warn('[MpvController] Error cleaning previous listener:', e);
        }
        this._unlisten = null;
      }

      await init({
        initialOptions: options,
        observedProperties
      });

      if (typeof onEvent === 'function') {
        const unlistenFn = await listenEvents((mpvEvent) => {
          onEvent(mpvEvent);
        });
        if (typeof unlistenFn === 'function') {
          this._unlisten = unlistenFn;
        }
      }
    });
  }

  /**
   * Transición atómica a video de fondo (loop infinito, keep-open=yes).
   */
  async playBackground(rawBgPath, { onBeforeLoad } = {}) {
    if (!rawBgPath) return { aborted: true };
    const myGen = this.invalidate();
    this._expectedMode = 'background';
    this._expectedPaths = [rawBgPath];

    return this._enqueue(async () => {
      if (myGen !== this._generation) return { aborted: true };

      if (typeof onBeforeLoad === 'function') {
        onBeforeLoad();
      }

      await withTimeout(setProperty('pause', true)).catch(() => {});
      if (myGen !== this._generation) return { aborted: true };

      await withTimeout(setProperty('keep-open', 'yes'));
      await withTimeout(setProperty('loop-file', 'inf'));
      await withTimeout(setProperty('panscan', 1.0));
      if (myGen !== this._generation) return { aborted: true };

      await withTimeout(command('loadfile', [rawBgPath, 'replace']));
      if (myGen !== this._generation) return { aborted: true };

      await withTimeout(setProperty('pause', false));
      return { aborted: myGen !== this._generation, generation: myGen };
    });
  }

  /**
   * Transición atómica a playlist de inactividad (gapless, sin loop infinito, keep-open=no).
   */
  async playInactivityPlaylist(rawPaths, { onBeforeLoad } = {}) {
    const valid = (rawPaths || []).filter(Boolean);
    if (valid.length === 0) return { aborted: true };

    const myGen = this.invalidate();
    this._expectedMode = 'inactivity';
    this._expectedPaths = [...valid];

    return this._enqueue(async () => {
      if (myGen !== this._generation) return { aborted: true };

      if (typeof onBeforeLoad === 'function') {
        onBeforeLoad();
      }

      // Establecer propiedades críticas SIN tragar errores (evita heredar loop-file=inf del fondo)
      await withTimeout(setProperty('keep-open', 'no'));
      await withTimeout(setProperty('loop-file', 'no'));
      await withTimeout(setProperty('panscan', 1.0));
      if (myGen !== this._generation) return { aborted: true };

      await withTimeout(command('loadfile', [valid[0], 'replace']));
      if (myGen !== this._generation) return { aborted: true };

      for (let i = 1; i < valid.length; i++) {
        if (myGen !== this._generation) return { aborted: true };
        await withTimeout(command('loadfile', [valid[i], 'append']));
      }

      if (myGen !== this._generation) return { aborted: true };
      await withTimeout(setProperty('pause', false));
      return { aborted: myGen !== this._generation, generation: myGen };
    });
  }

  /**
   * Pausa MPV de forma serializada. Si `invalidatePending` es true, anula transiciones anteriores.
   */
  async pause({ invalidatePending = true } = {}) {
    const myGen = invalidatePending ? this.invalidate() : this._generation;
    if (invalidatePending) {
      this._expectedMode = 'paused';
    }
    return this._enqueue(async () => {
      if (invalidatePending && myGen !== this._generation) return { aborted: true };
      await withTimeout(setProperty('pause', true)).catch(() => {});
      return { aborted: false };
    });
  }

  /**
   * Reanuda MPV sin recargar archivo.
   */
  async resume() {
    const myGen = this._generation;
    return this._enqueue(async () => {
      if (myGen !== this._generation) return { aborted: true };
      await withTimeout(setProperty('pause', false)).catch(() => {});
      return { aborted: false };
    });
  }

  /**
   * Cambia el modo de decodificación hardware/software de forma serializada.
   */
  async setHwdec(mode) {
    return this._enqueue(async () => {
      await withTimeout(setProperty('hwdec', mode));
    });
  }

  cleanup() {
    this.invalidate();
    this._expectedMode = 'idle';
    this._expectedPaths = [];
    if (this._unlisten) {
      try {
        this._unlisten();
      } catch {}
      this._unlisten = null;
    }
  }
}

export const mpvController = new MpvController();
