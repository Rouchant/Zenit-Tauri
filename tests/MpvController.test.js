import { describe, it, expect, vi, beforeEach } from 'vitest';

const mocks = vi.hoisted(() => ({
  initMock: vi.fn().mockResolvedValue(null),
  commandMock: vi.fn().mockResolvedValue(null),
  setPropertyMock: vi.fn().mockResolvedValue(null),
  listenEventsMock: vi.fn().mockResolvedValue(vi.fn()),
}));

vi.mock('tauri-plugin-libmpv-api', () => ({
  init: mocks.initMock,
  command: mocks.commandMock,
  setProperty: mocks.setPropertyMock,
  listenEvents: mocks.listenEventsMock,
}));

import {
  mpvController,
  isBackgroundVideoPath,
  pathsMatch,
  normalizeMediaPath
} from '../src/utils/mpvController';

describe('Pruebas de Controlador Serializado MPV (mpvController.js)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mpvController.cleanup();
  });

  it('debería abortar playBackground en vuelo cuando entra playInactivityPlaylist sin intercalar comandos', async () => {
    let releaseFirstPause;
    const callOrder = [];

    mocks.setPropertyMock.mockImplementation((prop, val) => {
      callOrder.push(`set:${prop}=${val}`);
      if (prop === 'pause' && val === true && !releaseFirstPause) {
        return new Promise((resolve) => {
          releaseFirstPause = resolve;
        });
      }
      return Promise.resolve();
    });

    mocks.commandMock.mockImplementation((cmd, args) => {
      callOrder.push(`${cmd}:${args[0]}:${args[1]}`);
      return Promise.resolve();
    });

    // 1. Arranca carga de fondo y avanza 1 microtask para que quede en vuelo dentro de setProperty('pause', true)
    const bgPromise = mpvController.playBackground('C:\\Resources\\videos\\background\\background-va_default.mp4');
    await Promise.resolve();

    // 2. Mientras playBackground está en vuelo, llega transición a inactividad
    const promoPromise = mpvController.playInactivityPlaylist([
      'C:\\Resources\\videos\\assets\\brand_a\\v_a_p.mp4',
      'C:\\Resources\\videos\\assets\\generic\\promo-generic.mp4'
    ]);

    // 3. Se libera el primer IPC pendiente
    releaseFirstPause();

    const [bgRes, promoRes] = await Promise.all([bgPromise, promoPromise]);

    expect(bgRes.aborted).toBe(true);
    expect(promoRes.aborted).toBe(false);

    // Confirmar que background NUNCA llamó loadfile y que promo aplicó loop-file=no + keep-open=no
    expect(callOrder.some(c => c.includes('background-va_default.mp4'))).toBe(false);
    expect(callOrder).toContain('set:keep-open=no');
    expect(callOrder).toContain('set:loop-file=no');
    expect(callOrder).toContain('loadfile:C:\\Resources\\videos\\assets\\brand_a\\v_a_p.mp4:replace');
    expect(callOrder).toContain('loadfile:C:\\Resources\\videos\\assets\\generic\\promo-generic.mp4:append');
    expect(callOrder[callOrder.length - 1]).toBe('set:pause=false');
  });

  it('debería propagar el error si setProperty(loop-file, no) falla en lugar de tragarlo', async () => {
    mocks.setPropertyMock.mockImplementation((prop, val) => {
      if (prop === 'loop-file' && val === 'no') {
        return Promise.reject(new Error('MPV busy'));
      }
      return Promise.resolve();
    });

    await expect(
      mpvController.playInactivityPlaylist(['C:\\Videos\\promo.mp4'])
    ).rejects.toThrow('MPV busy');
  });

  it('debería desuscribir el listener anterior al reinicializar libmpv (initGlobal)', async () => {
    const unlisten1 = vi.fn();
    const unlisten2 = vi.fn();
    mocks.listenEventsMock
      .mockResolvedValueOnce(unlisten1)
      .mockResolvedValueOnce(unlisten2);

    await mpvController.initGlobal({ options: {}, observedProperties: [], onEvent: vi.fn() });
    expect(unlisten1).not.toHaveBeenCalled();

    await mpvController.initGlobal({ options: {}, observedProperties: [], onEvent: vi.fn() });
    expect(unlisten1).toHaveBeenCalledOnce();
    expect(mocks.listenEventsMock).toHaveBeenCalledTimes(2);
  });

  it('debería identificar rutas background-* y comparar rutas Windows/POSIX/verbatim correctamente', () => {
    expect(isBackgroundVideoPath('\\\\?\\C:\\Program Files\\Zenit\\videos\\background\\background-va_falabella.mp4')).toBe(true);
    expect(isBackgroundVideoPath('C:/Resources/videos/assets/brand_a/v_a_p.mp4')).toBe(false);

    expect(
      pathsMatch(
        '\\\\?\\F:\\Proyectos\\Zenit-Tauri\\src-tauri\\resources\\videos\\background\\background-generic_default.mp4',
        'F:/Proyectos/Zenit-Tauri/src-tauri/resources/videos/background/background-generic_default.mp4'
      )
    ).toBe(true);

    expect(
      pathsMatch(
        'C:\\Resources\\videos\\background\\background-va_default.mp4',
        'C:\\Resources\\videos\\assets\\brand_a\\v_a_p.mp4'
      )
    ).toBe(false);

    expect(normalizeMediaPath('\\\\?\\C:\\Videos\\Promo.MP4')).toBe('c:/videos/promo.mp4');
  });
});
