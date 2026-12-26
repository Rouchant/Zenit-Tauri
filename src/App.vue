<template>
  <div class="app-root" :class="{ 'is-mpv-ready': store.isMpvReady }">
    <!-- Background Media Layers (Plano de fondo a pantalla física completa) -->
    <div class="background-wrapper">
      <!-- Static Layer (Always present as fallback/base) -->
      <img 
        id="bg-image"
        :src="store.isAsus ? `/assets/images/fallback-bg/background-asus_${store.theme}.png` : `/assets/images/fallback-bg/background-generic_${store.theme}.png`"
        class="bg-fixed-image"
        style="will-change: opacity;"
        :style="{ 
          opacity: (!store.isMpvReady || isBgVideoFailed || showStaticFallback) ? 1 : 0.001,
          transition: 'none'
        }"
      />
    </div>

    <!-- Header siempre pegado arriba y al ancho de la ventana -->
    <Header v-show="!renderVideoView" @toggle-warranty="showWarrantyOverlay = !showWarrantyOverlay" />

    <!-- Video View (Inactivity) - Fuera de app-container para ocupar pantalla completa real -->
    <div id="video-view" v-if="renderVideoView" class="view active physical-fullscreen">
     <VideoPlayer ref="videoPlayerRef" />
    </div>

    <!-- Contenedor Escalable del Contenido (Transparente y centrado en la pantalla física) -->
    <div class="app-container" :class="{ 'is-loading': store.isLoading }" v-show="!renderVideoView">
      <!-- Info View -->
      <div id="info-view" class="view active">
        <!-- Espaciador invisible para preservar la alineación exacta de las especificaciones -->
        <div 
          class="header-placeholder" 
          style="width: 100%; height: 117px; visibility: hidden; pointer-events: none;"
        ></div>

        <main 
          class="main-content"
          :class="{ 
            'has-prices': store.currentSpecs.pricePrimary || store.currentSpecs.priceSecondary
          }"
        >
          <SpecsGrid />
          
          <div 
            class="landing-content-area" 
            :class="{ 
              'has-prices': store.currentSpecs.pricePrimary || store.currentSpecs.priceSecondary
            }"
          >
            <div class="landing-video-container">
              <video 
                id="landing-video" 
                autoplay 
                loop 
                muted 
                playsinline
                preload="auto"
                decoding="async"
                disablePictureInPicture
                disableRemotePlayback
                controlsList="nodownload nofullscreen noremoteplayback"
                :src="currentLandingVideoSrc"
                ref="landingVideo"
                v-show="shouldBePlaying"
                :style="{ 
                  opacity: isLandingReady && !showWarrantyOverlay ? 1 : 0,
                  visibility: showWarrantyOverlay ? 'hidden' : 'visible',
                  transition: 'none'
                }"
                @error="handleLandingVideoError"
                @stalled="handleLandingStalled"
                @waiting="handleLandingStalled"
                @playing="() => { isLandingReady = true; landingRetryCount = 0; }"
              >
              </video>

              <!-- Garantía Perfecta ASUS HTML Overlay -->
              <Transition name="warranty-fade">
                <div class="warranty-overlay-card" v-if="showWarrantyOverlay && store.isAsus">
                  <button class="warranty-close-btn" @click="showWarrantyOverlay = false" aria-label="Cerrar">&times;</button>
                  <div class="warranty-info-left">
                    <div class="warranty-title-group">
                      <h3 class="warranty-main-title">Garantía Perfecta ASUS</h3>
                      <p class="warranty-subtitle">
                        ASUS ofrece un año de Garantía Perfecta (protección complementaria contra daños accidentales) en ciertos productos. Complete el registro dentro de los primeros 90 días posteriores a la compra.
                      </p>
                    </div>
                    <div class="warranty-pillars">
                      <div class="warranty-pillar-item">
                        <img src="/assets/images/icon1.svg" alt="Derrames" class="warranty-pillar-icon" />
                        <span class="warranty-pillar-text">Derrames de líquidos</span>
                      </div>
                      <div class="warranty-pillar-item">
                        <img src="/assets/images/icon2.svg" alt="Sobretensiones" class="warranty-pillar-icon" />
                        <span class="warranty-pillar-text">Sobretensiones eléctricas</span>
                      </div>
                      <div class="warranty-pillar-item">
                        <img src="/assets/images/icon3.svg" alt="Caídas" class="warranty-pillar-icon" />
                        <span class="warranty-pillar-text">Caídas accidentales</span>
                      </div>
                    </div>
                    <div class="warranty-steps">
                      <div class="warranty-step-item">
                        <div class="warranty-step-num">1</div>
                        <div class="warranty-step-info">
                          <span class="warranty-step-title">Paso 1</span>
                          <span class="warranty-step-desc">Regístrese como miembro ASUS</span>
                        </div>
                      </div>
                      <div class="warranty-step-item">
                        <div class="warranty-step-num">2</div>
                        <div class="warranty-step-info">
                          <span class="warranty-step-title">Paso 2</span>
                          <span class="warranty-step-desc">Registre su producto en 90 días</span>
                        </div>
                      </div>
                      <div class="warranty-step-item">
                        <div class="warranty-step-num">3</div>
                        <div class="warranty-step-info">
                          <span class="warranty-step-title">Paso 3</span>
                          <span class="warranty-step-desc">¡Disfrute de la tranquilidad!</span>
                        </div>
                      </div>
                    </div>
                  </div>
                  <div class="warranty-info-right">
                    <img src="/assets/images/apw.svg" alt="ASUS Perfect Warranty Shield" class="warranty-large-shield" />
                  </div>
                </div>
              </Transition>
            </div>

            <!-- Fila inferior: Botón Garantía (Izquierda) + Precios (Derecha) -->
            <div class="landing-bottom-row">
              <div class="warranty-btn-container">
                <button 
                  v-if="store.isAsus && store.currentSpecs.showAsusWarrantyTicker" 
                  class="warranty-trigger-btn"
                  @click="showWarrantyOverlay = !showWarrantyOverlay"
                >
                  <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-shield-icon lucide-shield warranty-btn-shield"><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/></svg>
                  <span>Ver Garantía Perfecta</span>
                </button>
              </div>

              <div class="price-status-wrapper" v-if="store.currentSpecs.pricePrimary || store.currentSpecs.priceSecondary">
                <div id="display-price" class="price-tag-container">
                  <div v-if="store.currentSpecs.pricePrimary" class="price-primary-group">
                     <div class="price-row">
                       <div class="retail-badge badge-card">EXCLUSIVO TARJETA</div>
                       <div class="price-primary">
                         {{ store.formattedPricePrimary }}
                       </div>
                       <div class="store-logo-inline" v-if="['falabella', 'ripley', 'paris'].includes(store.theme)">
                          <img v-if="store.theme === 'falabella'" src="/assets/images/T-FALABELLA.svg" class="store-logo-sub" />
                          <img v-if="store.theme === 'ripley'" src="/assets/images/T-RIPLEY.svg" class="store-logo-sub" />
                          <img v-if="store.theme === 'paris'" src="/assets/images/T-CENCOSUD.svg" class="store-logo-sub" />
                       </div>
                     </div>
                  </div>
                  <div v-if="store.currentSpecs.priceSecondary" class="price-secondary-group">
                     <div class="price-row">
                       <div class="retail-badge badge-all">TODO MEDIO DE PAGO</div>
                       <div class="price-secondary">
                         {{ store.formattedPriceSecondary }}
                       </div>
                     </div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </main>

        <footer class="footer"></footer>
      </div>

      <!-- Modals -->
      <Teleport to="body">
        <PasswordModal 
          v-if="showPasswordModal" 
          :mode="passwordMode"
          @close="showPasswordModal = false"
          @verified="onPasswordVerified"
        />

        <AdminModal 
          v-if="showAdminModal"
          @close="showAdminModal = false"
        />

        <SpecsModal 
          v-if="showSpecsModal"
          @close="showSpecsModal = false"
        />

        <FirstStartModal 
          v-if="showFirstStartModal"
          @completed="onFirstStartCompleted"
        />
      </Teleport>
    </div>

    <Teleport to="body">
      <div id="settings-hotspot" class="admin-hotspot top-right" @click="handleHotspotClick('settings')"></div>
      <div id="exit-hotspot" class="admin-hotspot bottom-right" @click="handleHotspotClick('exit')"></div>
    </Teleport>

    <!-- Watermark -->
    <div class="watermark-text">Developed by Juan Marchant</div>
  </div>
</template>

<script setup>
import { onMounted, onUnmounted, ref, watch, reactive, nextTick, computed, defineAsyncComponent } from 'vue';
import { useSpecsStore } from './store/specs';
import { tauriAPI } from './api/tauriApi';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { timers } from '@/utils/timers';
import { mpvController, isBackgroundVideoPath, pathsMatch } from './utils/mpvController';

// Components
import Header from './components/Header.vue';
import SpecsGrid from './components/SpecsGrid.vue';

// Direct imports for instant modal transition
import AdminModal from './components/Modals/AdminModal.vue';
import PasswordModal from './components/Modals/PasswordModal.vue';
import FirstStartModal from './components/Modals/FirstStartModal.vue';

// Lazy loaded components (Inactivity Video & Heavy Modals)
import VideoPlayer from './components/VideoPlayer.vue';
const SpecsModal = defineAsyncComponent(() => import('./components/Modals/SpecsModal.vue'));

const store = useSpecsStore();
if (typeof window !== 'undefined') {
  window.specsStore = store;
}
const showPasswordModal = ref(false);
const showAdminModal = ref(false);
const showSpecsModal = ref(false);
const showFirstStartModal = ref(false);
const passwordMode = ref('settings');

const landingVideo = ref(null);
const videoPlayerRef = ref(null); // Ref al componente VideoPlayer para control
const isInternalFocusHack = ref(false);
const isLandingReady = ref(false);
const currentBgVideoSrc = ref('');
const currentLandingVideoSrc = ref('');
const showWarrantyOverlay = ref(false);

// Retry counters for video recovery
const bgRetryCount = ref(0);
const landingRetryCount = ref(0);
const isBgVideoFailed = ref(false);
const showStaticFallback = ref(true);
const renderVideoView = ref(false);
let lastMpvBgPath = ''; // Guard: última ruta cargada en MPV para evitar loadfile redundantes
const isBgVideoLoading = ref(false);
let bgLoadToken = 0;
let bgVideoTimeout = null;
let bgRetryTimer = null;
let resumeInfoTimer = null;
let videoModeEnteredAt = 0;
let inactivityBgMismatchTicks = 0;
let unlistenPowerResume = null;
let unlistenMpvProps = null;
let isRestartingApp = false;
let isReloadingApp = false;

const clearPendingBgTimers = () => {
  if (bgVideoTimeout) {
    clearTimeout(bgVideoTimeout);
    bgVideoTimeout = null;
  }
  if (bgRetryTimer) {
    clearTimeout(bgRetryTimer);
    bgRetryTimer = null;
  }
  if (resumeInfoTimer) {
    clearTimeout(resumeInfoTimer);
    resumeInfoTimer = null;
  }
};

const safeReloadApp = () => {
  if (isReloadingApp) return;
  isReloadingApp = true;
  window.location.reload();
};

watch(currentBgVideoSrc, () => {
  isBgVideoFailed.value = false;
  if (store.isMpvReady) {
    playBgVideoNative();
  }
});


// Indica si el backend indica que los videos deberían estarse reproduciendo (ventana enfocada y no minimizada)
const shouldBePlaying = ref(true);

// Sincronizar estado global de modales y re-evaluar orientación al cerrar cualquier modal
watch([showPasswordModal, showAdminModal, showSpecsModal, showFirstStartModal], ([p, a, s, f], [op, oa, os, of_]) => {
  store.isModalOpen = p || a || s || f;
  if (a) {
    tauriAPI.setAlwaysOnTop(false);
  }
  // Si algún modal pasó de abierto a cerrado, forzar re-evaluación de is-portrait de inmediato
  const anyJustClosed = (!p && op) || (!a && oa) || (!s && os) || (!f && of_);
  if (anyJustClosed) {
    nextTick(() => updateScale());
  }
});

// Throttled reset timer for mousemove (max 1 vez/segundo para evitar presión en equipos de gama baja)
let lastResetTime = 0;
let lastMouseX = -1;
let lastMouseY = -1;
const throttledResetTimer = (e) => {
  if (isInternalFocusHack.value) return;

  if (lastMouseX !== -1 && lastMouseY !== -1) {
    const dx = Math.abs(e.clientX - lastMouseX);
    const dy = Math.abs(e.clientY - lastMouseY);
    if (dx < 3 && dy < 3) return; // Ignorar movimientos menores a 3px
  }

  const now = Date.now();
  if (now - lastResetTime > 1000) {
    lastResetTime = now;
    lastMouseX = e.clientX;
    lastMouseY = e.clientY;
    resetTimer();
  }
};

// Admin Hotspot Secrets
const hotspotCounts = reactive({
  settings: 0,
  exit: 0
});
let hotspotTimeout = null;

const handleHotspotClick = (mode) => {
  // Ignorar clics si ya hay un modal abierto para evitar duplicaciones
  if (store.isModalOpen) return;

  // Clear previous reset timer
  if (hotspotTimeout) clearTimeout(hotspotTimeout);

  // Increment specific counter
  hotspotCounts[mode]++;

  // Check if target reached
  if (hotspotCounts[mode] >= 4) {
    hotspotCounts[mode] = 0;
    openPassword(mode);
  } else {
    // Set reset timer (2 seconds)
    hotspotTimeout = setTimeout(() => {
      hotspotCounts.settings = 0;
      hotspotCounts.exit = 0;
    }, 2000);
  }
};

// Pausar o reanudar los videos del info-view según el estado de la app.
// Solo se pausan al minimizar explícitamente (botón "Prueba esta PC") o al abrir modales.


// Escalafón de compatibilidad gráfica progresiva:
// Intento 1 y 2: d3d11va (Directo a GPU, ultra-rápido sin sobrecarga; se repite una vez en caso de error)
// Intento 3: d3d11va-copy (Máxima compatibilidad con drivers AMD Radeon / APUs)
// Intento 4: no (Decodificación CPU por software, 100% infalible en Ryzen/Intel)
const HWDEC_ATTEMPTS = ['d3d11va', 'd3d11va', 'd3d11va-copy', 'no'];
const MPV_RETRY_DELAYS_MS = [400, 800, 1500];
const MAX_MPV_INIT_ATTEMPTS = HWDEC_ATTEMPTS.length;
let hasCompletedFirstBgPlay = false;

const initMpvGlobal = async (forceReinit = false) => {
  if (store.isMpvReady && !forceReinit) return true;
  if (!window.__TAURI_INTERNALS__) return false;

  for (let attempt = 1; attempt <= MAX_MPV_INIT_ATTEMPTS; attempt++) {
    try {
      const hwdecSetting = HWDEC_ATTEMPTS[attempt - 1];
      // Intentos 1-2 usan Direct3D 11 directo; intentos 3-4 degradan a 'auto' para tolerar drivers D3D11 defectuosos
      const gpuApiSetting = attempt <= 2 ? 'd3d11' : 'auto';
      await invoke('log_frontend_debug', { msg: `[App JS] Starting global init of libmpv (Attempt ${attempt}/${MAX_MPV_INIT_ATTEMPTS}, hwdec=${hwdecSetting}, gpu-api=${gpuApiSetting})...` });
      await mpvController.initGlobal({
        options: {
          'vo': 'gpu',
          'gpu-api': gpuApiSetting,
          'hwdec': hwdecSetting,
          'fbo-format': 'rgba8',     // Evita colapsar bus de RAM compartida en equipos de gama baja
          'scale': 'bilinear',       // Escalado ligero para mantener clocks y temperatura bajos en 2.8K/4K
          'dither': 'no',            // Elimina pasada de shader dither por fotograma
          'framedrop': 'vo',         // Salta frames si la GPU/CPU va lenta (evita cámara lenta)
          'vd-lavc-threads': '4',    // Techo de hilos seguro si cae a decodificación por software
          'cache': 'no',             // Desactiva la caché innecesaria de red
          'demuxer-max-bytes': '16MiB',      // Margen cómodo para videos 4K/alto bitrate con RAM acotada
          'demuxer-max-back-bytes': '4MiB',  // Historial reducido sin comprometer buffers de reproducción
          'keep-open': 'yes',
          'force-window': 'yes',
          'loop-file': 'inf',
          'panscan': '1.0',
          'mute': 'yes',             // Silenciar todos los videos (kiosk mode)
          'audio': 'no',             // Desactivar completamente el decodificador de audio (ahorra CPU)
          'input-default-bindings': 'no', // Desactivar atajos por defecto de mpv (evita Alt+F4, q, etc.)
          'input-vo-keyboard': 'no',       // Desactivar procesamiento de eventos de teclado en la ventana nativa de MPV
        },
        observedProperties: [
          ['pause', 'flag'],
          ['time-pos', 'double', 'none'],
          ['duration', 'double', 'none'],
          ['path', 'string', 'none'],
        ],
        onEvent: (mpvEvent) => {
          store.handleGlobalMpvEvent(mpvEvent);
        }
      });
      store.isMpvReady = true;
      console.log(`[App] Global libmpv initialized successfully (Attempt ${attempt})`);
      await invoke('log_frontend_debug', { msg: `[App JS] Global init of libmpv succeeded on attempt ${attempt}!` });
      return true;
    } catch (e) {
      console.error(`[App] Failed to initialize global libmpv on attempt ${attempt}:`, e);
      store.isMpvReady = false;
      try {
        const errStr = e instanceof Error ? e.stack || e.message : String(e);
        await invoke('log_frontend_debug', { msg: `[App JS] Global init of libmpv failed (Attempt ${attempt}): ${errStr}` });
      } catch (ignore) {}

      if (attempt < MAX_MPV_INIT_ATTEMPTS) {
        // Pausa progresiva con holgura suficiente para escaneos en frío de SmartScreen/Defender
        const delayMs = MPV_RETRY_DELAYS_MS[attempt - 1] || 1500;
        await new Promise(res => setTimeout(res, delayMs));
      }
    }
  }
  return false;
};

const reinitMpvGlobal = async () => {
  console.warn('[App MPV] Attempting full re-initialization of libmpv...');
  store.isMpvReady = false;
  lastMpvBgPath = '';
  return await initMpvGlobal(true);
};

const handleBgVideoFailure = async (reason = 'unknown') => {
  // Si ya salimos de InfoView (ej. entramos a inactividad o modal), no reintentar el video de fondo
  if (store.isVideoMode || store.isModalOpen || !shouldBePlaying.value || renderVideoView.value) {
    clearPendingBgTimers();
    isBgVideoLoading.value = false;
    return;
  }

  console.warn(`[App MPV Recovery] Background video failure detected (Reason: ${reason}, Retry ${bgRetryCount.value + 1}/3)`);
  bgRetryCount.value++;
  isBgVideoLoading.value = false;
  showStaticFallback.value = true;
  lastMpvBgPath = ''; // Permitir reintento
  clearPendingBgTimers();

  // Si MPV no está listo, intentar re-inicializar el contexto nativo primero
  if (!store.isMpvReady) {
    console.log('[App MPV Recovery] MPV no está listo, intentando re-inicialización del módulo...');
    const reinitSuccess = await reinitMpvGlobal();
    if (store.isVideoMode || store.isModalOpen || !shouldBePlaying.value) return;
    if (!reinitSuccess && bgRetryCount.value >= 3) {
      isBgVideoFailed.value = true;
      showStaticFallback.value = true;
      return;
    }
  }

  if (bgRetryCount.value === 1) {
    // Reintento 1: Volver a cargar la ruta del video suavemente sin destruir la instancia MPV
    console.log('[App MPV Recovery] Step 1: Soft reloading background video...');
    bgRetryTimer = setTimeout(() => {
      bgRetryTimer = null;
      playBgVideoNative();
    }, 300);
  } else if (bgRetryCount.value === 2) {
    // Reintento 2: Conmutar a decodificación por software CPU (aprovechando los 6-12 núcleos del Ryzen 5)
    console.log('[App MPV Recovery] Step 2: Switching hwdec to software decoding (hwdec: no)...');
    try {
      if (store.isMpvReady) {
        await mpvController.setHwdec('no');
      }
    } catch (e) {
      console.warn('[App MPV Recovery] Could not set hwdec to no:', e);
    }
    if (store.isVideoMode || store.isModalOpen || !shouldBePlaying.value) return;
    bgRetryTimer = setTimeout(() => {
      bgRetryTimer = null;
      playBgVideoNative();
    }, 300);
  } else if (bgRetryCount.value === 3) {
    // Reintento 3: Conmutar al video por defecto empaquetado (Win 11 / ASUS)
    console.log('[App MPV Recovery] Step 3: Falling back to default bundled promo video...');
    const defaultKey = store.isAsus ? '__ASUS_PROMO__' : '__GENERIC_PROMO__';
    if (currentBgVideoSrc.value !== defaultKey) {
      // El watcher de currentBgVideoSrc disparará playBgVideoNative automáticamente sin duplicar llamadas
      currentBgVideoSrc.value = defaultKey;
    } else {
      bgRetryTimer = setTimeout(() => {
        bgRetryTimer = null;
        playBgVideoNative();
      }, 300);
    }
  } else {
    // Excedido límite de reintentos: Dejar la imagen estática HD de fallback activa suavemente
    console.error('[App MPV Recovery] All recovery steps exhausted. Keeping static background active.');
    isBgVideoFailed.value = true;
    showStaticFallback.value = true;
  }
};

// Detección reactiva y verificada del fotograma 1 del fondo (comprueba path real + time-pos > 0)
watch([() => store.mpvTimePos, () => store.mpvActivePath], ([pos, activePath]) => {
  if (pos > 0 && isBgVideoLoading.value && !store.isVideoMode && !renderVideoView.value) {
    // Si MPV reportó una ruta activa, confirmar que realmente corresponde al video de fondo esperado
    if (activePath && lastMpvBgPath && !pathsMatch(activePath, lastMpvBgPath)) {
      return;
    }
    console.log('[App MPV] Primer fotograma del background confirmado (path:', activePath, 'time-pos:', pos, '). Ocultando fallback.');
    hasCompletedFirstBgPlay = true;
    showStaticFallback.value = false;
    isBgVideoLoading.value = false;
    bgRetryCount.value = 0; // Resetear contador al reproducir exitosamente
    isBgVideoFailed.value = false;
    if (bgVideoTimeout) {
      clearTimeout(bgVideoTimeout);
      bgVideoTimeout = null;
    }
  }
});

const playBgVideoNative = async () => {
  if (!store.isMpvReady || store.isVideoMode || store.isModalOpen || !shouldBePlaying.value || renderVideoView.value) {
    return;
  }
  const rawBgPath = await store.getVideoRawPath(currentBgVideoSrc.value);
  if (!rawBgPath || rawBgPath === lastMpvBgPath) return; // Guard contra spam
  if (!store.isMpvReady || store.isVideoMode || store.isModalOpen || !shouldBePlaying.value || renderVideoView.value) {
    return;
  }

  clearPendingBgTimers();

  const currentToken = ++bgLoadToken;
  lastMpvBgPath = rawBgPath;
  showStaticFallback.value = true;
  isBgVideoLoading.value = false; // NO escuchar time-pos hasta que el reemplazo de archivo haya finalizado en MPV

  console.log('[App] Playing background video on libmpv:', rawBgPath);
  try {
    const res = await mpvController.playBackground(rawBgPath, {
      onBeforeLoad: () => {
        store.mpvTimePos = 0; // Limpiar posición residual justo antes de reemplazar archivo en la cola
      }
    });

    // Si durante el proceso serializado cambió el token o entramos en modo video/modal, abortar limpiamente
    if (res?.aborted || currentToken !== bgLoadToken || store.isVideoMode || store.isModalOpen || renderVideoView.value) {
      if (lastMpvBgPath === rawBgPath) {
        lastMpvBgPath = '';
      }
      return;
    }

    // AHORA que MPV cargó el nuevo archivo background.mp4 y lo despausó, activamos isBgVideoLoading
    // para escuchar ÚNICAMENTE los fotogramas del nuevo video.
    isBgVideoLoading.value = true;
    
    // Watchdog adaptativo: 4.5s en arranque en frío (tolera escaneo inicial de SmartScreen/Defender) y 2.5s en cargas posteriores
    const timeoutMs = hasCompletedFirstBgPlay ? 2500 : 4500;
    bgVideoTimeout = setTimeout(() => {
      if (isBgVideoLoading.value && currentToken === bgLoadToken && !store.isVideoMode) {
        console.warn(`[App MPV Watchdog] ${timeoutMs}ms timeout reached without time-pos progress.`);
        handleBgVideoFailure('watchdog_timeout');
      }
      bgVideoTimeout = null;
    }, timeoutMs);
  } catch (e) {
    if (currentToken !== bgLoadToken || store.isVideoMode || store.isModalOpen) {
      lastMpvBgPath = '';
      return;
    }
    console.error('[App] Failed to play bg video on libmpv:', e);
    handleBgVideoFailure('command_exception');
  }
};

const pauseInfoVideos = async ({ pauseMpv = true } = {}) => {
  clearPendingBgTimers();
  bgLoadToken++;
  lastMpvBgPath = ''; // Resetear guard para que al reanudar se recargue
  isBgVideoLoading.value = false;
  isLandingReady.value = false;

  if (store.isMpvReady) {
    if (pauseMpv) {
      await mpvController.pause({ invalidatePending: true });
    } else {
      // Al entrar en InactivityVideo, solo invalidamos cargas de fondo sin enviar pause(true) concurrente
      mpvController.invalidate();
    }
  }
  
  if (landingVideo.value) {
    landingVideo.value.pause();
    if (store.isVideoMode || store.isModalOpen) {
      try {
        landingVideo.value.src = "";
        landingVideo.value.removeAttribute('src');
        landingVideo.value.load();
        console.log('[Video GC] Liberados recursos de landingVideo por inactividad o modal.');
      } catch (e) {
        console.warn("[Video GC] Error al liberar recursos en pausa:", e);
      }
    }
  }
};

const resumeInfoVideos = (delayMs = 0) => {
  if (resumeInfoTimer) {
    clearTimeout(resumeInfoTimer);
    resumeInfoTimer = null;
  }

  const triggerPlay = () => {
    const shouldPlay = () => {
      return !store.isModalOpen && !store.isVideoMode && !renderVideoView.value && shouldBePlaying.value;
    };

    if (!shouldPlay()) return;

    const playVideo = (videoRef, name, attempt = 1) => {
      const videoEl = videoRef.value;
      if (!videoEl) {
        if (attempt < 15 && shouldPlay()) {
          setTimeout(() => {
            playVideo(videoRef, name, attempt + 1);
          }, 150);
        }
        return;
      }
      if (!shouldPlay()) {
        console.log(`[Videos] Abortando intento de reproducción ${attempt} para ${name} porque el estado cambió.`);
        return;
      }

      // Si el video no tiene src (liberado por GC en inactividad), lo restauramos
      if (!videoEl.getAttribute('src') || videoEl.src === "") {
        console.log(`[Video GC] Restaurando src para ${name} al salir de inactividad.`);
        videoEl.src = currentLandingVideoSrc.value;
        videoEl.load();
      }

      videoEl.play()
        .then(() => {
          isLandingReady.value = true;
          console.log(`[Videos] ${name} reproduciéndose con éxito en intento ${attempt}.`);
        })
        .catch((e) => {
          console.warn(`[Videos] Intento ${attempt} de reproducción falló para ${name}:`, e);
          isLandingReady.value = true; // Garantizar visibilidad como fallback
          if (attempt < 15 && shouldPlay()) {
            setTimeout(() => {
              playVideo(videoRef, name, attempt + 1);
            }, attempt * 100 + 100);
          }
        });
    };

    if (store.isMpvReady) {
      lastMpvBgPath = ''; // Forzar que MPV recargue background.mp4
      playBgVideoNative();
    }
    playVideo(landingVideo, "landingVideo");
  };

  if (delayMs > 0) {
    resumeInfoTimer = setTimeout(() => {
      resumeInfoTimer = null;
      triggerPlay();
    }, delayMs);
  } else {
    triggerPlay();
  }
};



const handleLandingVideoError = () => {
  if (store.isVideoMode || store.isModalOpen || !shouldBePlaying.value) {
    return;
  }
  if (!currentLandingVideoSrc.value || currentLandingVideoSrc.value === '') {
    return;
  }
  if (landingRetryCount.value < 3) {
    landingRetryCount.value++;
    console.warn(`[Landing Video] Error de reproducción detectado, reintentando (${landingRetryCount.value}/3)...`);
    setTimeout(() => {
      if (landingVideo.value) {
        landingVideo.value.load();
        landingVideo.value.play().catch(() => {});
      }
    }, 1000);
  } else {
    console.error("[Landing Video] Fallo al cargar video. Restableciendo al video por defecto del store...");
    landingRetryCount.value = 0;
    
    // Restablecer la configuración al video interno por defecto
    const defaultVideoKey = '__GENERIC_LANDING__';
    store.currentSpecs.landingVideoType = 'default';
    store.currentSpecs.customLandingVideoPath = defaultVideoKey;
    store.currentSpecs.customLandingVideoName = 'Genérico Win 11 (Home)';
    
    // Obtener la ruta resuelta desde el store y aplicarla al reproductor
    const defaultUrl = store.getVideoUrl(defaultVideoKey);
    if (defaultUrl) {
      currentLandingVideoSrc.value = defaultUrl;
    }
    
    nextTick(() => {
      if (landingVideo.value) {
        try {
          landingVideo.value.load();
          if (!store.isModalOpen && !store.isVideoMode && shouldBePlaying.value) {
            landingVideo.value.play().catch((e) => console.warn('[Landing Video Fallback] Error al reproducir video por defecto:', e));
          }
        } catch (e) {
          console.error('[Landing Video Fallback] Error en recarga:', e);
        }
      }
    });
  }
};

const handleLandingStalled = () => {
  if (store.isVideoMode || store.isModalOpen || !shouldBePlaying.value) return;
  if (landingVideo.value) {
    // Si el video no está pausado, la señal de espera es simplemente el reinicio normal del bucle (loop)
    if (!landingVideo.value.paused) return;

    console.warn('[Landing Video] Reanudando reproducción tras detección de congelamiento/espera (stalled/waiting)...');
    landingVideo.value.play().catch(() => {});
  }
};

const checkVideosPlayState = () => {
  if (store.isLoading) return;
  
  // No reanudar videos si el backend indica que deben estar pausados
  if (!shouldBePlaying.value) return;

  if (store.isVideoMode) {
    const promoVideo = videoPlayerRef.value?.videoRef?.value;
    if (promoVideo && promoVideo.paused && !store.isModalOpen) {
      console.warn('[Watchdog] promo-video estaba pausado pero debería reproducirse. Reanudando...');
      promoVideo.play().catch((e) => console.warn('[Watchdog] Failed to play promo-video:', e));
    }
  } else if (!store.isModalOpen && !store.isVideoMode) {
    if (landingVideo.value && landingVideo.value.paused) {
      console.warn('[Watchdog] landingVideo estaba pausado pero debería reproducirse. Reanudando...');
      landingVideo.value.play().catch((e) => console.warn('[Watchdog] Failed to play landingVideo:', e));
    }
  }
};

// --- WATCHERS CONSOLIDADOS (ESTABILIDAD) ---

// 0. Gestión de Inicio (Splashscreen -> Ventana Principal + Reproducción de Videos)
watch(() => store.isLoading, async (loading) => {
  if (!loading && window.__TAURI_INTERNALS__) {
    try {
      // 1. Esperar a que el motor del navegador tenga las fuentes completamente listas
      if (document.fonts) {
        await document.fonts.ready.catch(() => {});
      }
      
      // 2. Transición rápida a la ventana principal
      setTimeout(async () => {
        const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
        const mainWin = getCurrentWebviewWindow();
        
        // Mostrar y enfocar la ventana principal
        await mainWin.show();
        await mainWin.setFocus();
        
        // 3. Reproducir videos ahora que la ventana es visible
        if (!store.isModalOpen && !store.isVideoMode) {
          if (store.isMpvReady) {
            playBgVideoNative();
          }
          landingVideo.value?.play().catch(() => {});
        }
        
        // Cerrar la ventana de salpicadura nativamente
        setTimeout(async () => {
          await tauriAPI.closeSplashscreen();
        }, 100);
      }, 100);
    } catch (err) {
      console.warn('No se pudo gestionar la ventana de salpicadura:', err);
    }
  }
}, { immediate: true });

// 1. Gestión de Modales
watch(() => store.isModalOpen, (isOpen) => {
  if (isOpen) {
    pauseInfoVideos({ pauseMpv: true });
    // Ocultar ventana de Garantía Perfecta si se abre un modal
    showWarrantyOverlay.value = false;
    // Desactivar AlwaysOnTop para permitir diálogos del sistema (selectores de archivos, etc)
    if (showAdminModal.value) tauriAPI.setAlwaysOnTop(false);
    tauriAPI.setAppMode(showFirstStartModal.value ? 'firstStart' : 'modalOpen');
  } else {
    tauriAPI.setAlwaysOnTop(true);
    // Si cerramos el modal por transición a inactividad (close-all-modals), NO reactivar InfoView ni sobrescribir modo
    if (!store.isVideoMode) {
      tauriAPI.setAppMode('infoView');
      nextTick(() => {
        if (!store.isVideoMode && !store.isModalOpen && shouldBePlaying.value) {
          resumeInfoVideos();
          resetTimer();
        }
      });
    }
  }
});

const closeAllModals = () => {
  showPasswordModal.value = false;
  showAdminModal.value = false;
  showSpecsModal.value = false;
  // FirstStartModal NO se cierra por inactividad hasta completar la configuración inicial
  showWarrantyOverlay.value = false;
};

const onFirstStartCompleted = () => {
  showFirstStartModal.value = false;
  resetTimer();
};

// 2. Gestión de Modo Video (Screensaver) - Transición Determinista y Serializada
watch(() => store.isVideoMode, (isVideo) => {
  tauriAPI.setAppMode(isVideo ? 'inactivityVideo' : 'infoView');
  if (isVideo) {
    // Cancelar de inmediato cualquier temporizador o carga pendiente del fondo antes de montar VideoPlayer
    clearPendingBgTimers();
    bgLoadToken++;
    videoModeEnteredAt = Date.now();
    inactivityBgMismatchTicks = 0;

    // Liberar landingVideo y anular cargas de fondo sin enviar pause(true) concurrente;
    // VideoPlayer ejecutará playInactivityPlaylist() atómicamente sobre la misma cola mpvController.
    pauseInfoVideos({ pauseMpv: false });

    showWarrantyOverlay.value = false;
    isBgVideoLoading.value = false;
    showStaticFallback.value = false;
    renderVideoView.value = true;

    // Acciones de Kiosko (no llamar restoreApp aquí: si venía minimizada, Rust ya la restauró)
    tauriAPI.setMaxBrightness();
  } else {
    // Salir de modo video: restaurar UI inmediatamente sobre imagen estática HD y luego recargar fondo en MPV
    clearPendingBgTimers();
    videoModeEnteredAt = 0;
    inactivityBgMismatchTicks = 0;
    lastMpvBgPath = '';
    showStaticFallback.value = true;
    renderVideoView.value = false;
    isBgVideoLoading.value = false;

    nextTick(() => {
      updateScale();
      if (!store.isModalOpen && !store.isVideoMode) {
        shouldBePlaying.value = true;
        resumeInfoVideos();
        resetTimer();
      }
    });
  }
});

const updateVideoSources = () => {
  const themeSuffix = store.theme;
  const baseKey = store.isAsus ? 'va' : 'generic';
  
  // Los videos de fondo se resuelven directamente desde la carpeta pública de assets de la aplicación.
  // Esto evita llamadas lentas al disco e IPC a través de Tauri (convertFileSrc) al cambiar de tema.
  const newBg = `/assets/videos/background-${baseKey}_${themeSuffix}.mp4`;
  
  // Todos los fondos ahora tienen su propia variante temática específica, por lo que marcamos isBgThemed como verdadero
  const isThemed = true;

  if (currentBgVideoSrc.value !== newBg) {
    currentBgVideoSrc.value = newBg;
  }
  
  store.isBgThemed = isThemed;

  const newLanding = store.getVideoUrl(store.currentSpecs.customLandingVideoPath || '__GENERIC_LANDING__');
  if (currentLandingVideoSrc.value !== newLanding) {
    currentLandingVideoSrc.value = newLanding;
  }
};

// Observar cambios en especificaciones para mantener sincronizada la escala y orientación
watch(() => store.currentSpecs, () => {
  nextTick(updateScale);
}, { deep: true });

// Observar solo los campos que realmente determinan la URL del video,
// evitando el costoso deep-watch sobre todo currentSpecs.
watch([
  () => store.isAsus,
  () => store.currentSpecs.customLandingVideoPath,
  () => store.theme,
  () => store.resolvedPaths,
], updateVideoSources, { deep: true, immediate: true });

// Cargar y reproducir el video de landing cuando cambie la fuente resuelta
watch(currentLandingVideoSrc, (newSrc) => {
  isLandingReady.value = false;
  if (landingVideo.value && newSrc) {
    try {
      landingVideo.value.load();
      if (!store.isModalOpen && !store.isVideoMode && shouldBePlaying.value) {
        landingVideo.value.play().catch(() => {});
      }
    } catch (e) {
      console.warn("[Video] Error al recargar landingVideo:", e);
    }
  }
});

// 3. Gestión de Carga Inicial
// (Unificado con el Watcher 0 de Splashscreen para evitar play() sobre ventana invisible)


// El landing video ya NO se pausa al abrir la Garantía Perfecta ASUS.
// Sigue reproduciéndose debajo del overlay para evitar ciclos de pause/resume
// que disparan el bug del compositor GPU de WebView2.

// --- LÓGICA DE INACTIVIDAD ---

const resetTimer = (event) => {
  if (event && event.key === 'Escape') return;
  if (event && event.ctrlKey && event.shiftKey && event.altKey && (event.key === 'r' || event.key === 'R' || event.code === 'KeyR')) {
    event.preventDefault();
    if (isRestartingApp) return;
    isRestartingApp = true;
    if (window.__TAURI_INTERNALS__) {
      tauriAPI.restartApp();
    } else {
      safeReloadApp();
    }
    return;
  }
  if (isInternalFocusHack.value) return;
  if (showFirstStartModal.value) return;

  // Notificar a Rust que hubo actividad de usuario para que el temporizador nativo Win32 de OS se mantenga informado
  tauriAPI.notifyUserActivity();

  if (store.isVideoMode) {
    store.isVideoMode = false;
  }
};

const openPassword = (mode) => {
  passwordMode.value = mode;
  showPasswordModal.value = true;
};

const onPasswordVerified = () => {
  if (passwordMode.value === 'exit') {
    showPasswordModal.value = false;
    tauriAPI.quitApp();
  } else {
    showAdminModal.value = true;
    nextTick(() => {
      showPasswordModal.value = false;
    });
  }
};

let unlistenInactivity = null;
let unlistenActivity = null;
let unlistenPlay = null;
let unlistenPause = null;
let unlistenCloseModals = null;
let watchdogInterval = null;

const createTouchRipple = (e) => {
  if (store.isModalOpen) return;
  
  const targetEvent = e.touches[0];
  
  const ripple = document.createElement('div');
  ripple.className = 'touch-ripple';
  ripple.style.left = `${targetEvent.clientX}px`;
  ripple.style.top = `${targetEvent.clientY}px`;
  
  document.body.appendChild(ripple);
  
  // Salvaguarda absoluta: forzar eliminación a los 800ms si el evento de animación fallase
  const safetyTimeout = setTimeout(() => {
    ripple.remove();
  }, 800);

  ripple.addEventListener('animationend', () => {
    clearTimeout(safetyTimeout);
    ripple.remove();
  });
};

const updateScale = () => {
  if (window.innerWidth < 200 || window.innerHeight < 200) return;
  const isPortrait = window.innerHeight > window.innerWidth;
  const baseWidth = isPortrait ? 1080 : 1920;
  const baseHeight = isPortrait ? 1920 : 1080;

  const scale = Math.max(0.2, Math.min(window.innerWidth / baseWidth, window.innerHeight / baseHeight));
  document.documentElement.style.setProperty('--scale-x', scale);
  document.documentElement.style.setProperty('--scale-y', scale);

  if (isPortrait) {
    document.documentElement.classList.add('is-portrait');
  } else {
    document.documentElement.classList.remove('is-portrait');
  }
};

watch(() => store.isModalOpen, (isOpen) => {
  if (!isOpen) {
    nextTick(() => updateScale());
  }
});

const handleTouch = (e) => {
  createTouchRipple(e);
  resetTimer(e);
};

// App setup se inicializa en onMounted

onMounted(async () => {
  // Enviar primer latido inmediato para sincronizar el Heartbeat Watchdog desde el arranque/recarga
  tauriAPI.sendHeartbeat();
  updateScale();
  window.addEventListener('resize', updateScale);
  
  // Iniciar inicialización de MPV en segundo plano en paralelo con specs para máxima velocidad
  const mpvInitPromise = window.__TAURI_INTERNALS__ ? initMpvGlobal() : Promise.resolve(false);

  // Carga rápida desde disco (<5ms); WMI y resolución de rutas continúan en segundo plano sin bloquear el arranque
  await store.loadSpecs({ waitBackground: false });

  // Si es el primer inicio, activar el modal e isModalOpen INMEDIATAMENTE sin esperar a MPV ni WMI
  if (!store.currentSpecs.firstStartCompleted) {
    showFirstStartModal.value = true;
    store.isModalOpen = true;
    tauriAPI.setAppMode('firstStart');
  }

  if (window.__TAURI_INTERNALS__) {
    if (!store.isModalOpen) {
      await mpvInitPromise;
      if (store.isMpvReady) {
        playBgVideoNative();
      }
    } else {
      // En modo modal o primer inicio, MPV se inicializa en segundo plano y se pausa silenciosamente
      mpvInitPromise.then(() => {
        pauseInfoVideos();
      });
    }
  }
  
  // Forzar brillo al 100% y desactivar suspensión de pantalla en AC al arrancar
  tauriAPI.setMaxBrightness();
  
  if (store.currentSpecs.firstStartCompleted) {
    resetTimer();
  }

  let videoModeStartTime = null;
  let lastDriftTime = Date.now();
  let lastRamRestartTime = 0;
  let lastRamTrimTime = 0;
  let ramWatchdogTick = 0;

  window.addEventListener('mousemove', throttledResetTimer);
  window.addEventListener('keydown', resetTimer);
  window.addEventListener('mousedown', resetTimer);
  window.addEventListener('pointerdown', resetTimer);
  window.addEventListener('touchstart', handleTouch, { passive: true });

  if (window.__TAURI_INTERNALS__) {
    // Cuando Rust le dice al frontend que reproduzca los videos
    unlistenPlay = await listen('play-info-videos', () => {
      console.log('[Tauri Event] play-info-videos recibido. Forzando remontaje de videos.');
      if (store.isVideoMode) {
        console.log('[Tauri Event] Ignorando play-info-videos porque isVideoMode está activo.');
        return;
      }
      updateScale();
      shouldBePlaying.value = false;
      nextTick(() => {
        shouldBePlaying.value = true;
        nextTick(() => {
          if (!store.isModalOpen && !store.isVideoMode) {
            resumeInfoVideos(100);
            resetTimer();
          }
        });
      });
    });

    // Cuando Rust le dice al frontend que pause los videos
    unlistenPause = await listen('pause-info-videos', () => {
      console.log('[Tauri Event] pause-info-videos recibido. Pausando videos.');
      shouldBePlaying.value = false;
      showStaticFallback.value = true; // Cubrir el fondo transparente para evitar flash negro al restaurar
      showWarrantyOverlay.value = false; // Cerrar overlay de garantía al ir a "Prueba esta PC"
      pauseInfoVideos();
    });

    // Cuando Rust detecta 90s de inactividad con modal abierto: cerrar todos los modales
    unlistenCloseModals = await listen('close-all-modals', () => {
      console.log('[Tauri Event] close-all-modals recibido de Rust. Cerrando todos los modales por inactividad.');
      closeAllModals();
    });

    // Cuando Rust detecta 3 min de inactividad: activar modo video
    unlistenInactivity = await listen('trigger-inactivity-video', () => {
      console.log('Restored via global inactivity, forcing video mode');
      isInternalFocusHack.value = true;
      store.isVideoMode = true;
      // Mantener el hack activo un tiempo para absorber el "foco" de la restauración
      setTimeout(() => { isInternalFocusHack.value = false; }, 2000);
    });

    // Cuando el usuario hace algo en el PC (detectado por Rust): quitar video y reanudar timer JS
    unlistenActivity = await listen('system-activity-detected', () => {
      console.log('System activity detected via Rust, exiting video mode');
      if (store.isVideoMode) {
        store.isVideoMode = false;
      }
      // Reanudar el timer de JS ahora que la app está de vuelta
      resetTimer();
    });

    // Cuando Windows despierta de suspensión (evento capturado por Rust): recargar la app limpiamente
    unlistenPowerResume = await listen('app-system-power-resume', () => {
      console.warn('[Power Resume Event] Despertar de suspensión detectado por Rust. Recargando aplicación para estado 100% fresco...');
      safeReloadApp();
    });
  }

  // Guardián unificado (cada 10 segundos): verifica estado de videos + detecta retorno de suspensión + monitoreo de RAM.
  watchdogInterval = setInterval(() => {
    // 0. Enviar latido de responsabilidad al backend Rust
    tauriAPI.sendHeartbeat();

    // 1. Detección de retorno de suspensión (time-drift > 30s; omite si hay modal abierto para evitar falsos positivos NTP)
    const now = Date.now();
    const drift = now - lastDriftTime;
    
    if (drift > 30000 && !store.isModalOpen) {
      console.warn('[Watchdog] Wake-from-sleep detectado por salto de tiempo (drift: ' + drift + 'ms). Recargando aplicación...');
      safeReloadApp();
      return;
    }
    lastDriftTime = now;


    // 2. Verificar estado de reproducción de videos y coherencia real entre UI y archivo activo en MPV
    if (!store.isVideoMode && renderVideoView.value) {
      console.warn('[Watchdog] Desincronización detectada: renderVideoView estaba activo fuera de isVideoMode. Restaurando InfoView...');
      renderVideoView.value = false;
      showStaticFallback.value = true;
      updateScale();
      if (!store.isModalOpen && shouldBePlaying.value) {
        resumeInfoVideos();
      }
    }

    // Coherencia Modo Inactividad: si la UI está oculta pero MPV sigue atascado en background-*.mp4 tras >4s
    if (
      store.isVideoMode &&
      store.isMpvReady &&
      !store.isModalOpen &&
      videoModeEnteredAt > 0 &&
      (now - videoModeEnteredAt) > 4000
    ) {
      if (store.mpvActivePath && isBackgroundVideoPath(store.mpvActivePath)) {
        inactivityBgMismatchTicks++;
        if (inactivityBgMismatchTicks === 1) {
          console.warn('[Watchdog Coherencia] UI en InactivityVideo pero MPV sigue en background. Forzando recarga de playlist promocional...');
          videoPlayerRef.value?.forceRestartPlaylist?.();
        } else {
          console.error('[Watchdog Coherencia] MPV persistió en background durante InactivityVideo. Restaurando InfoView para no ocultar la UI.');
          inactivityBgMismatchTicks = 0;
          store.isVideoMode = false;
          tauriAPI.notifyPlaylistFinished();
        }
      } else {
        inactivityBgMismatchTicks = 0;
      }
    } else {
      inactivityBgMismatchTicks = 0;
    }

    // Coherencia Modo InfoView: si estamos en InfoView visible pero MPV quedó pausado o en un video promocional
    if (
      !store.isVideoMode &&
      !renderVideoView.value &&
      !store.isModalOpen &&
      !store.isLoading &&
      shouldBePlaying.value &&
      store.isMpvReady &&
      !isBgVideoLoading.value &&
      !isBgVideoFailed.value
    ) {
      const wrongMediaInInfo = store.mpvActivePath && !isBackgroundVideoPath(store.mpvActivePath);
      if (store.mpvPaused || wrongMediaInInfo) {
        console.warn('[Watchdog Coherencia] MPV en estado incorrecto durante InfoView (paused:', store.mpvPaused, 'path:', store.mpvActivePath, '). Recargando video de fondo...');
        lastMpvBgPath = '';
        playBgVideoNative();
      }
    }

    if (!store.isVideoMode && !renderVideoView.value && !store.isLoading && window.innerWidth >= 200 && window.innerHeight >= 200) {
      const containerEl = document.querySelector('.app-container');
      if (containerEl) {
        const rect = containerEl.getBoundingClientRect();
        if (rect.width < 100 || rect.height < 100) {
          console.warn('[Watchdog] Dimensiones de .app-container inválidas (' + rect.width + 'x' + rect.height + '). Recalculando escala...');
          updateScale();
        }
      }
    }
    checkVideosPlayState();

    // 3. Verificación de seguridad de modo inactividad (si lleva > 300s en isVideoMode, notificar fin de playlist a Rust)
    if (store.isVideoMode) {
      if (!videoModeStartTime) videoModeStartTime = Date.now();
      if (Date.now() - videoModeStartTime > 300000) {
        console.warn('[Watchdog] isVideoMode activo por más de 300s. Notificando fin de playlist a Rust...');
        videoModeStartTime = null;
        tauriAPI.notifyPlaylistFinished();
      }
    } else {
      videoModeStartTime = null;
    }

    // 4. Monitoreo y Guardia de Memoria RAM (cada 30s — 1 de cada 3 ticks)
    ramWatchdogTick++;
    if (window.__TAURI_INTERNALS__ && (ramWatchdogTick % 3 === 0)) {
      tauriAPI.getMemoryStatus().then((mem) => {
        if (!mem) return;
        if (mem.is_low_memory) {
          const nowTrim = Date.now();
          if (nowTrim - lastRamTrimTime > 300000) { // Cooldown de 5 minutos para evitar paginación excesiva (thrashing) en equipos de 8GB
            lastRamTrimTime = nowTrim;
            console.warn(`[RAM Watchdog] Alerta de memoria baja: ${mem.available_mb}MB disponibles (${mem.used_percent.toFixed(1)}% en uso). Ejecutando limpieza Working Set...`);
            tauriAPI.trimMemory();
          }
        }
        if (mem.is_critical) {
          const nowMem = Date.now();
          if (nowMem - lastRamRestartTime > 1200000) { // Cooldown de 20 minutos para evitar bucles de reinicio
            lastRamRestartTime = nowMem;
            console.error(`[RAM Watchdog] Memoria RAM crítica detectada (${mem.available_mb}MB disponibles). Reiniciando aplicación para evitar congelamiento del sistema...`);
            tauriAPI.restartApp();
          }
        }
      }).catch((e) => console.warn('[RAM Watchdog] Error al consultar memoria:', e));
    }
  }, 10000);
});

onUnmounted(() => {
  window.removeEventListener('resize', updateScale);
  window.removeEventListener('mousemove', throttledResetTimer);
  window.removeEventListener('keydown', resetTimer);
  window.removeEventListener('mousedown', resetTimer);
  window.removeEventListener('pointerdown', resetTimer);
  window.removeEventListener('touchstart', handleTouch);
  
  if (unlistenInactivity) unlistenInactivity();
  if (unlistenActivity) unlistenActivity();
  if (unlistenPlay) unlistenPlay();
  if (unlistenPause) unlistenPause();
  if (unlistenCloseModals) unlistenCloseModals();
  if (unlistenPowerResume) unlistenPowerResume();
  if (unlistenMpvProps) {
    unlistenMpvProps();
    unlistenMpvProps = null;
  }
  
  if (watchdogInterval) clearInterval(watchdogInterval);
  clearPendingBgTimers();
  mpvController.cleanup();
  // Clean up shared timers
  if (timers.safety) { clearTimeout(timers.safety); timers.safety = null; }
  if (timers.overlay) { clearTimeout(timers.overlay); timers.overlay = null; }
  if (timers.rafWatchdog) {
    timers.rafWatchdog.active = false;
    if (timers.rafWatchdog.frameId) { cancelAnimationFrame(timers.rafWatchdog.frameId); timers.rafWatchdog.frameId = null; }
  }
});
</script>

<style>
.app-root {
  width: 100vw;
  height: 100vh;
  overflow: hidden;
  position: relative;
  background: var(--bg-dark);
  transition: background 0.3s ease;
}

.app-root.is-mpv-ready {
  background: transparent !important;
}


/* Transitions */
.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.3s ease;
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}

.watermark-text {
  position: fixed;
  bottom: 5px;
  right: 8px;
  font-size: 11px;
  color: #F4F5F0;
  opacity: 0.1;
  z-index: 80;
  pointer-events: none;
  user-select: none;
  font-family: system-ui, -apple-system, sans-serif;
}
</style>
