<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import * as THREE from 'three';
  import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
  import { invoke } from '@tauri-apps/api/core';
  import type { UnlistenFn } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
  import { loadModelFile, areTexturesReady, dropFailedTextures, setTextureFailureListener } from './lib/loaders';
  import {
    configureRenderer,
    addStudioLights,
    applyEnvironment,
    frameObject,
    tunePointSize,
    disposeObject,
    eachMaterial,
  } from './lib/scene';
  import { prefs, QUALITY_PIXEL_RATIO, LIGHT_LEVEL_COUNT } from './lib/prefs.svelte';
  import { theme, VIEWPORT } from './lib/theme.svelte';
  import TitleBar from './components/TitleBar.svelte';
  import SettingsDialog from './components/SettingsDialog.svelte';
  import LicensesDialog from './LicensesDialog.svelte';
  import enStrings from '../../lang/en.json';
  import ukStrings from '../../lang/uk.json';

  const strings: Record<string, Record<string, string>> = { en: enStrings, ua: ukStrings };

  const NORMALIZED_SIZE = 4;
  const AUTO_ROTATE_SPEED = 2.9;
  const TEXTURE_SETTLE_MS = 10000;
  // How often the settle loop walks the materials; the frames in between
  // still render, only the readiness check is skipped.
  const TEXTURE_CHECK_MS = 200;
  // A frame after a pause must not jump an animation or the auto-rotation.
  const MAX_FRAME_DELTA = 0.1;
  const SUPPORTED = ['.glb', '.gltf', '.obj', '.fbx', '.stl', '.ply', '.dae', '.3ds'];
  // The extra light levels (Settings, or L): each step adds a top light and
  // lifts the environment, so the shadowed sides brighten too.
  const LIGHT_LEVELS = [
    { top: 0, env: 0.5, label: 'light_off' },
    { top: 0.8, env: 0.7, label: 'light_low' },
    { top: 1.6, env: 0.9, label: 'light_medium' },
    { top: 2.6, env: 1.2, label: 'light_high' },
  ];

  // --- ui state ---------------------------------------------------------
  let t = $derived(strings[prefs.lang] ?? enStrings);
  let showDrop = $state(true);
  let dragging = $state(false);
  let showSettings = $state(false);
  let showInfo = $state(false);
  let showLicenses = $state(false);
  let fullscreen = $state(false);
  let loading = $state(false);
  let progress = $state('');
  let toast = $state('');
  let toastVisible = $state(false);
  let title = $state('3Dv');
  let sceneReady = $state(false);
  let hasModel = $state(false);
  let info = $state({
    format: '-',
    file: '-',
    size: '-',
    triangles: '-',
    vertices: '-',
    objects: '-',
    animations: '-',
    load: '-',
  });

  // --- three state (not reactive) ----------------------------------------
  let container: HTMLDivElement | null = null;
  let scene: THREE.Scene;
  let camera: THREE.PerspectiveCamera;
  let renderer: THREE.WebGLRenderer;
  let controls: OrbitControls;
  let timer: THREE.Timer;
  let gridHelper: THREE.GridHelper | null = null;
  let gridY = 0;
  let topDownLight: THREE.DirectionalLight;
  let mixer: THREE.AnimationMixer | null = null;
  let currentModel: THREE.Object3D | null = null;
  let isAnimating = false;
  let loadToken = 0;
  let needsRender = true;
  let texturesSettleUntil = 0;
  let nextTextureCheck = 0;
  let environmentReady = false;
  let rafId = 0;
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let unlistens: UnlistenFn[] = [];

  // --- rendering on demand --------------------------------------------------
  // Frames are drawn only while something changes: camera motion (including
  // damping), auto-rotation, an animation, textures still arriving. When
  // nothing does, the loop stops and the viewer costs no CPU or GPU time;
  // the next change starts it again.
  function requestRender() {
    needsRender = true;
    wake();
  }

  function wake() {
    if (!rafId && sceneReady) rafId = requestAnimationFrame(frame);
  }

  function frame() {
    rafId = 0;
    timer.update();
    const delta = Math.min(timer.getDelta(), MAX_FRAME_DELTA);
    let busy = false;

    if (isAnimating && mixer) {
      mixer.update(delta);
      needsRender = true;
      busy = true;
    }
    controls.autoRotate = prefs.autoRotate && !!currentModel;
    // true while the camera still moves: damping after a drag, or auto-rotation.
    if (controls.update(delta)) busy = true;

    if (texturesSettleUntil) {
      needsRender = true;
      busy = true;
      const now = Date.now();
      if (!currentModel || now > texturesSettleUntil) {
        texturesSettleUntil = 0;
      } else if (now >= nextTextureCheck) {
        nextTextureCheck = now + TEXTURE_CHECK_MS;
        if (areTexturesReady(currentModel)) texturesSettleUntil = 0;
      }
    }

    if (needsRender) {
      needsRender = false;
      renderer.render(scene, camera);
    }
    if (busy) wake();
  }

  function showToast(message: string) {
    toast = message;
    toastVisible = true;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toastVisible = false), 2600);
  }

  function formatBytes(bytes: number) {
    if (bytes >= 1024 * 1024) return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
    if (bytes >= 1024) return Math.round(bytes / 1024) + ' KB';
    return bytes + ' B';
  }

  function showProgress(event: any) {
    if (event?.lengthComputable && event.total > 0) {
      progress = Math.round((event.loaded / event.total) * 100) + '%';
    } else if (event?.loaded) {
      progress = formatBytes(event.loaded);
    }
  }

  function extensionOf(filePath: string) {
    const dot = filePath.lastIndexOf('.');
    return dot >= 0 ? filePath.slice(dot).toLowerCase() : '';
  }

  function isSupportedModel(filePath: string) {
    return SUPPORTED.includes(extensionOf(filePath));
  }

  function viewportBackground() {
    return prefs.bgColor ?? VIEWPORT[theme.effective].background;
  }

  function pixelRatio() {
    return Math.min(window.devicePixelRatio, QUALITY_PIXEL_RATIO[prefs.quality]);
  }

  // --- scene --------------------------------------------------------------
  function init(containerEl: HTMLDivElement) {
    scene = new THREE.Scene();
    scene.background = new THREE.Color(viewportBackground());
    timer = new THREE.Timer();
    timer.connect(document);

    camera = new THREE.PerspectiveCamera(60, window.innerWidth / window.innerHeight, 0.01, 1000);
    camera.position.set(0, 0, 5);

    renderer = new THREE.WebGLRenderer({
      antialias: prefs.antialias,
      powerPreference: 'high-performance',
      // Nothing reads the canvas back, and the page is opaque behind it.
      preserveDrawingBuffer: false,
      alpha: false,
      stencil: false,
    });
    renderer.setPixelRatio(pixelRatio());
    renderer.setSize(window.innerWidth, window.innerHeight);
    configureRenderer(renderer);
    containerEl.appendChild(renderer.domElement);

    addStudioLights(scene);

    topDownLight = new THREE.DirectionalLight(0xffffff, 0);
    topDownLight.position.set(0, 10, 0);
    topDownLight.visible = false;
    scene.add(topDownLight);

    controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.autoRotateSpeed = AUTO_ROTATE_SPEED;
    controls.addEventListener('change', requestRender);
    controls.addEventListener('start', wake);
  }

  // The room reflection only matters once a model is shown, and baking it
  // compiles shaders and renders a cube map - work that used to delay the
  // first frame. It now runs after the window is up, or right before the
  // first model if that comes sooner.
  function ensureEnvironment() {
    if (environmentReady) return;
    environmentReady = true;
    applyEnvironment(scene, renderer);
    applyLight();
  }

  function applyLight() {
    const level = LIGHT_LEVELS[prefs.lightLevel] ?? LIGHT_LEVELS[0];
    topDownLight.intensity = level.top;
    topDownLight.visible = level.top > 0;
    scene.environmentIntensity = level.env;
    requestRender();
  }

  function onWindowResize() {
    camera.aspect = window.innerWidth / window.innerHeight;
    camera.updateProjectionMatrix();
    renderer.setPixelRatio(pixelRatio());
    renderer.setSize(window.innerWidth, window.innerHeight);
    requestRender();
  }

  // Settings apply live, in this window and (through settings-changed) in every other.
  $effect(() => theme.apply());
  $effect(() => {
    document.documentElement.lang = prefs.lang === 'ua' ? 'uk' : 'en';
  });
  $effect(() => {
    const bg = viewportBackground();
    if (!sceneReady) return;
    (scene.background as THREE.Color).set(bg);
    requestRender();
  });
  $effect(() => {
    void theme.effective;
    void prefs.showGrid;
    if (sceneReady) rebuildGrid();
  });
  $effect(() => {
    const on = prefs.wireframe;
    if (!sceneReady || !hasModel || !currentModel) return;
    eachMaterial(currentModel, (m: any) => (m.wireframe = on));
    requestRender();
  });
  $effect(() => {
    void prefs.lightLevel;
    if (sceneReady && environmentReady) applyLight();
  });
  $effect(() => {
    void prefs.quality;
    if (sceneReady) onWindowResize();
  });
  $effect(() => {
    void prefs.autoRotate;
    if (sceneReady) requestRender();
  });

  // --- model info -----------------------------------------------------------
  function countGeometry(object: THREE.Object3D) {
    let objects = 0;
    let vertices = 0;
    let triangles = 0;
    object.traverse((child: any) => {
      const geometry = child.geometry;
      if (!geometry || !geometry.getAttribute) return;
      const position = geometry.getAttribute('position');
      if (!position) return;
      objects++;
      vertices += position.count;
      if (child.isMesh) {
        triangles += (geometry.index ? geometry.index.count : position.count) / 3;
      }
    });
    return { objects, vertices, triangles: Math.floor(triangles) };
  }

  function groupDigits(value: number | string) {
    return String(value).replace(/\B(?=(\d{3})+(?!\d))/g, ' ');
  }

  function formatDimension(value: number) {
    if (!isFinite(value)) return '?';
    if (value >= 100) return value.toFixed(0);
    if (value >= 1) return value.toFixed(2);
    return value.toPrecision(3);
  }

  function updateInfoPanel(
    filePath: string,
    sourceSize: THREE.Vector3 | null,
    animationCount: number,
    object: THREE.Object3D,
    loadMs: number,
  ) {
    const counts = countGeometry(object);
    info = {
      format: extensionOf(filePath).slice(1).toUpperCase(),
      file: '-',
      size: sourceSize
        ? `${formatDimension(sourceSize.x)} × ${formatDimension(sourceSize.y)} × ${formatDimension(sourceSize.z)}`
        : '-',
      triangles: groupDigits(counts.triangles),
      vertices: groupDigits(counts.vertices),
      objects: groupDigits(counts.objects),
      animations: String(animationCount),
      load: loadMs >= 1000 ? (loadMs / 1000).toFixed(2) + ' s' : Math.round(loadMs) + ' ms',
    };
    invoke<number>('file_size', { path: filePath })
      .then((bytes) => {
        // null: the file could not be read any more.
        if (bytes != null) info.file = formatBytes(bytes);
      })
      .catch(() => {});
  }

  // --- model loading ----------------------------------------------------------
  function clearModel() {
    if (mixer) {
      mixer.stopAllAction();
      if (currentModel) mixer.uncacheRoot(currentModel);
      mixer = null;
    }
    isAnimating = false;
    if (currentModel) {
      scene.remove(currentModel);
      disposeObject(currentModel);
      currentModel = null;
    }
    hasModel = false;
    requestRender();
  }

  function normalizeModel(model: THREE.Object3D) {
    model.position.set(0, 0, 0);
    model.scale.set(1, 1, 1);
    model.updateWorldMatrix(true, true);

    const box = new THREE.Box3().setFromObject(model);
    if (box.isEmpty()) return null;

    const sourceSize = box.getSize(new THREE.Vector3());
    const maxDim = Math.max(sourceSize.x, sourceSize.y, sourceSize.z);
    if (!isFinite(maxDim) || maxDim <= 0) return null;

    // The box scales with the model: no second walk over every vertex.
    const scale = NORMALIZED_SIZE / maxDim;
    const center = box.getCenter(new THREE.Vector3()).multiplyScalar(scale);
    model.scale.setScalar(scale);
    model.position.copy(center).negate();
    model.updateWorldMatrix(true, true);

    const scaled = new THREE.Box3(
      box.min.clone().multiplyScalar(scale).sub(center),
      box.max.clone().multiplyScalar(scale).sub(center),
    );
    return { box: scaled, sourceSize };
  }

  function rebuildGrid() {
    if (gridHelper) {
      scene.remove(gridHelper);
      gridHelper.geometry.dispose();
      (gridHelper.material as THREE.Material).dispose();
      gridHelper = null;
    }
    if (hasModel && prefs.showGrid) {
      const colors = VIEWPORT[theme.effective];
      gridHelper = new THREE.GridHelper(NORMALIZED_SIZE * 2.5, 20, colors.gridMajor, colors.gridMinor);
      gridHelper.position.y = gridY;
      scene.add(gridHelper);
    }
    requestRender();
  }

  function fitView() {
    frameObject(camera, currentModel!, controls.target);
    controls.update();
    controls.saveState();
  }

  // Back to the empty start screen; the title no longer names a model.
  function failLoad(message: string) {
    clearModel();
    loading = false;
    showToast(message);
    showDrop = true;
    setWindowTitle('');
  }

  async function loadModel(filePath: string) {
    if (!isSupportedModel(filePath)) {
      showToast(t.fail_format);
      return;
    }
    const token = ++loadToken;
    const started = performance.now();

    clearModel();
    showDrop = false;
    loading = true;
    progress = '';

    let loaded: any;
    try {
      const pending = loadModelFile(filePath, renderer, (event: any) => {
        if (token === loadToken) showProgress(event);
      });
      // Bake the environment while the file is being read, not after.
      ensureEnvironment();
      loaded = await pending;
    } catch (e) {
      console.error('Load failed:', e);
      if (token !== loadToken) return;
      failLoad(t.fail_load);
      return;
    }

    if (token !== loadToken) {
      disposeObject(loaded.object);
      return;
    }

    try {
      currentModel = loaded.object;

      if (loaded.animations.length > 0) {
        // Only the first clip: all of them at once would blend into one pose.
        mixer = new THREE.AnimationMixer(currentModel!);
        mixer.clipAction(loaded.animations[0]).play();
      }

      // Textures that failed while the file was read; later failures arrive
      // through the listener set in onMount.
      dropFailedTextures(currentModel!);
      const anisotropy = renderer.capabilities.getMaxAnisotropy();
      eachMaterial(currentModel!, (material: any) => {
        material.wireframe = prefs.wireframe;
        if (material.map) material.map.anisotropy = anisotropy;
      });

      scene.add(currentModel!);
      const normalized = normalizeModel(currentModel!);
      if (!normalized) {
        failLoad(t.fail_empty);
        return;
      }

      hasModel = true;
      gridY = normalized.box.min.y;
      rebuildGrid();
      tunePointSize(currentModel!, normalized.box.getBoundingSphere(new THREE.Sphere()).radius);
      fitView();

      // Compile the model's shaders in parallel (KHR_parallel_shader_compile)
      // instead of stalling the first frame on them one by one.
      try {
        await renderer.compileAsync(currentModel!, camera, scene);
      } catch (_) {}
      if (token !== loadToken) return;

      updateInfoPanel(filePath, normalized.sourceSize, loaded.animations.length, currentModel!, performance.now() - started);
      loading = false;
      // A drag that came and went during the load may have left it shown.
      showDrop = false;
      setWindowTitle(filePath);
      texturesSettleUntil = Date.now() + TEXTURE_SETTLE_MS;
      requestRender();
      setTimeout(() => {
        invoke('generate_thumbnail', { filePath }).catch(() => {});
      }, 1000);
    } catch (e) {
      console.error('Setup failed:', e);
      if (token === loadToken) failLoad(t.fail_load);
    }
  }

  function setWindowTitle(filePath: string) {
    const name = filePath.split(/[\\/]/).pop();
    title = name || '3Dv';
    const full = name ? `${name} - 3Dv` : '3Dv';
    document.title = full;
    // The taskbar and Alt+Tab still show the native title.
    try {
      getCurrentWindow().setTitle(full).catch(() => {});
    } catch (_) {}
  }

  async function openFileDialog() {
    try {
      const filePath = await invoke<string | null>('show_open_dialog');
      if (filePath) loadModel(filePath);
    } catch (e) {
      console.error('Dialog failed:', e);
    }
  }

  async function setAsDefault() {
    try {
      const ok = await invoke<boolean>('set_as_default');
      showToast(ok ? t.success_assoc : t.fail_assoc);
    } catch (_) {
      showToast(t.fail_assoc);
    }
  }

  function cycleLight() {
    const next = (prefs.lightLevel + 1) % LIGHT_LEVEL_COUNT;
    prefs.set('lightLevel', next);
    showToast(t[LIGHT_LEVELS[next].label]);
  }

  async function toggleFullscreen() {
    try {
      const win = getCurrentWindow();
      const next = !(await win.isFullscreen());
      await win.setFullscreen(next);
      fullscreen = next;
    } catch (_) {}
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.code === 'KeyO' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      if (!event.repeat) openFileDialog();
      return;
    }
    if (showLicenses) {
      // The licences dialog is modal: Escape closes it, the viewer keys wait.
      if (event.code === 'Escape') showLicenses = false;
      return;
    }
    // The settings dialog handles its own keys (Escape, Enter).
    if (showSettings) return;
    const target = event.target instanceof Element ? event.target : null;
    if (target?.closest('input, select, textarea, [role="dialog"]')) return;
    // Space belongs to a focused button: it presses it.
    if (event.code === 'Space' && target?.closest('button, [role="button"]')) return;
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    // A held key must not toggle over and over.
    if (event.repeat) {
      if (event.code === 'F11' || event.code === 'Space') event.preventDefault();
      return;
    }

    switch (event.code) {
      case 'KeyO':
        showSettings = true;
        break;
      case 'KeyI':
        showInfo = !showInfo;
        break;
      case 'KeyL':
        cycleLight();
        break;
      case 'KeyR':
        controls.reset();
        break;
      case 'KeyW':
        prefs.set('wireframe', !prefs.wireframe);
        showToast(prefs.wireframe ? t.wireframe_on : t.wireframe_off);
        break;
      case 'KeyG':
        prefs.set('showGrid', !prefs.showGrid);
        showToast(prefs.showGrid ? t.grid_on : t.grid_off);
        break;
      case 'F11':
        event.preventDefault();
        toggleFullscreen();
        break;
      case 'Escape':
        if (fullscreen) toggleFullscreen();
        break;
      case 'Space':
        event.preventDefault();
        if (!mixer) break;
        isAnimating = !isAnimating;
        showToast(isAnimating ? t.animation_play : t.animation_pause);
        requestRender();
        break;
    }
  }

  function onDragOver(e: DragEvent) {
    e.preventDefault();
    e.stopPropagation();
    showDrop = true;
    dragging = true;
  }

  // The drag left, was dropped or cancelled: the drop zone stays only on the
  // empty start screen, never over a model or a load in progress.
  function endDrag() {
    dragging = false;
    showDrop = !currentModel && !loading;
  }

  function onDragLeave(e: DragEvent) {
    e.preventDefault();
    e.stopPropagation();
    const leftWindow =
      e.clientX <= 0 || e.clientY <= 0 || e.clientX >= window.innerWidth || e.clientY >= window.innerHeight;
    if (!leftWindow) return;
    endDrag();
  }

  function onDrop(e: DragEvent) {
    // Paths arrive via the Tauri drag-drop event below; this only stops
    // the WebView from navigating away.
    e.preventDefault();
    e.stopPropagation();
    endDrag();
  }

  let ready = false;
  let queuedFile: string | null = null;

  function openFile(filePath: string) {
    if (ready) loadModel(filePath);
    else queuedFile = filePath;
  }

  // The window is created hidden; show it once the first frame is painted
  // (no empty-frame flash). requestAnimationFrame may not tick while the
  // window is hidden, so a timer races it; Rust shows it as a safety net.
  function revealWindow() {
    let shown = false;
    const show = () => {
      if (shown) return;
      shown = true;
      try {
        getCurrentWindow().show().catch(() => {});
      } catch (_) {}
      const idle = window.requestIdleCallback ?? ((f: () => void) => setTimeout(f, 50));
      idle(ensureEnvironment);
    };
    requestAnimationFrame(show);
    setTimeout(show, 30);
  }

  onMount(async () => {
    let win: ReturnType<typeof getCurrentWindow> | null = null;
    let webview: ReturnType<typeof getCurrentWebviewWindow> | null = null;
    try {
      win = getCurrentWindow();
      webview = getCurrentWebviewWindow();
    } catch (_) {
      // Not running under Tauri (browser dev): HTML5 drop keeps working via
      // file pickers only.
    }

    // Independent IPC round trips: run them together rather than one after
    // another, a model opened with the app waits for all of them.
    const [, initial] = await Promise.all([
      prefs.load(),
      // This window's listener only: a global listen() also receives the
      // events Rust addresses to another window. It is registered before
      // get_initial_file, which tells Rust this window can take open-file:
      // a file sent in between would otherwise reach no one.
      Promise.resolve(
        webview
          ?.listen<string>('open-file', (e) => openFile(e.payload))
          .then((u) => unlistens.push(u))
          .catch(() => {}),
      ).then(() => invoke<string | null>('get_initial_file').catch(() => null)),
      win
        ?.onDragDropEvent((event) => {
          // Tauri swallows the HTML5 drag events, so the drop-zone
          // highlight is driven from here as well.
          const type = event.payload.type;
          if (type === 'enter' || type === 'over') {
            showDrop = true;
            dragging = true;
            return;
          }
          endDrag();
          if (type === 'drop' && event.payload.paths.length > 0) {
            const paths = event.payload.paths;
            // The first model among the dropped files (a texture or .mtl may
            // come first); none: the first file, for the unsupported notice.
            openFile(paths.find(isSupportedModel) ?? paths[0]);
          }
        })
        .then((u) => unlistens.push(u))
        .catch(() => {}),
      win
        ?.isFullscreen()
        .then((f) => (fullscreen = f))
        .catch(() => {}),
    ]);

    setTextureFailureListener(() => {
      if (currentModel && dropFailedTextures(currentModel)) requestRender();
    });

    // The renderer is created after the settings: antialiasing and the
    // resolution are fixed at creation.
    init(container!);
    sceneReady = true;
    if (initial) queuedFile = initial;
    showInfo = prefs.showInfo;

    window.addEventListener('resize', onWindowResize);
    window.addEventListener('dragover', onDragOver as EventListener);
    window.addEventListener('dragleave', onDragLeave as EventListener);
    window.addEventListener('drop', onDrop as EventListener);
    window.addEventListener('dragend', endDrag);
    document.addEventListener('keydown', onKeyDown);

    requestRender();
    ready = true;
    if (queuedFile) {
      const f = queuedFile;
      queuedFile = null;
      loadModel(f);
    }
    revealWindow();
  });

  onDestroy(() => {
    setTextureFailureListener(null);
    cancelAnimationFrame(rafId);
    unlistens.forEach((u) => u());
    window.removeEventListener('resize', onWindowResize);
    window.removeEventListener('dragover', onDragOver as EventListener);
    window.removeEventListener('dragleave', onDragLeave as EventListener);
    window.removeEventListener('drop', onDrop as EventListener);
    window.removeEventListener('dragend', endDrag);
    document.removeEventListener('keydown', onKeyDown);
    if (toastTimer) clearTimeout(toastTimer);
  });
</script>

{#if !fullscreen}
  <TitleBar
    {t}
    {title}
    infoOn={showInfo}
    onopen={openFileDialog}
    oninfo={() => (showInfo = !showInfo)}
    onsettings={() => (showSettings = true)}
  />
{/if}

<div
  id="drop-zone"
  class:hidden={!showDrop}
  class:drag-over={dragging}
  class:empty={!hasModel}
  onclick={openFileDialog}
  role="button"
  tabindex="0"
  onkeydown={(e) => e.key === 'Enter' && openFileDialog()}
>
  <div class="drop-card">
    <svg class="drop-icon" viewBox="0 0 48 48" aria-hidden="true">
      <path d="M24 5l16 9v20l-16 9-16-9V14z" />
      <path d="M8 14l16 9 16-9M24 23v20" />
    </svg>
    <h1>3Dv</h1>
    <p>{t.drag_message}</p>
    <p class="dim">{t.click_message}</p>
    <p class="formats">GLB · GLTF · OBJ · FBX · STL · PLY · DAE · 3DS</p>
  </div>
</div>
<div id="canvas-container" bind:this={container}></div>

<div id="loading-overlay" class:hidden={!loading}>
  <div class="loading-card">
    <div class="spinner"></div>
    <div>
      <p>{t.loading}</p>
      <p id="loading-progress">{progress}</p>
    </div>
  </div>
</div>

<div id="info-panel" class:hidden={!showInfo || !hasModel}>
  <div class="info-row"><span>{t.info_format}</span><b>{info.format}</b></div>
  <div class="info-row"><span>{t.info_file}</span><b>{info.file}</b></div>
  <div class="info-row"><span>{t.info_size}</span><b>{info.size}</b></div>
  <div class="info-row"><span>{t.info_triangles}</span><b>{info.triangles}</b></div>
  <div class="info-row"><span>{t.info_vertices}</span><b>{info.vertices}</b></div>
  <div class="info-row"><span>{t.info_objects}</span><b>{info.objects}</b></div>
  <div class="info-row"><span>{t.info_animations}</span><b>{info.animations}</b></div>
  <div class="info-row"><span>{t.info_load}</span><b>{info.load}</b></div>
</div>

{#if showSettings}
  <SettingsDialog
    {t}
    onclose={() => (showSettings = false)}
    onlicenses={() => (showLicenses = true)}
    onsetdefault={setAsDefault}
  />
{/if}

{#if showLicenses}
  <LicensesDialog {t} onclose={() => (showLicenses = false)} />
{/if}

<div id="toast" class:hidden={!toastVisible}>{toast}</div>

<style>
  #canvas-container {
    width: 100%;
    height: 100%;
  }

  #drop-zone {
    position: absolute;
    inset: 0;
    z-index: 10;
    display: flex;
    justify-content: center;
    align-items: center;
    background: var(--drop-veil);
    transition: background 0.2s;
  }
  #drop-zone.empty {
    background: var(--bg-app);
  }
  .drop-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 36px 56px;
    border: 2px dashed transparent;
    border-radius: 18px;
    text-align: center;
    pointer-events: none;
    transition:
      border-color 0.15s,
      background 0.15s;
  }
  #drop-zone:hover .drop-card {
    border-color: var(--border-soft);
  }
  #drop-zone.drag-over .drop-card {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .drop-icon {
    width: 56px;
    height: 56px;
    margin-bottom: 6px;
    fill: none;
    stroke: var(--accent);
    stroke-width: 2;
    stroke-linejoin: round;
  }
  h1 {
    margin: 0 0 6px;
    font-size: 30px;
    font-weight: 600;
    letter-spacing: 0.5px;
  }
  .drop-card p {
    margin: 0;
    font-size: 14px;
  }
  .dim {
    color: var(--fg-dim);
  }
  .formats {
    margin-top: 14px !important;
    color: var(--fg-faint);
    font-size: 11px !important;
    letter-spacing: 0.6px;
  }

  #loading-overlay {
    position: absolute;
    inset: 0;
    z-index: 15;
    display: flex;
    justify-content: center;
    align-items: center;
    pointer-events: none;
  }
  .loading-card {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 18px;
    border-radius: 12px;
    background: var(--bg-glass);
    backdrop-filter: blur(14px);
    border: 1px solid color-mix(in srgb, var(--fg) 10%, transparent);
    box-shadow: var(--shadow);
  }
  .loading-card p {
    margin: 0;
  }
  .spinner {
    width: 22px;
    height: 22px;
    border: 2.5px solid var(--border-soft);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  #loading-progress {
    margin-top: 2px;
    font-size: 12px;
    color: var(--fg-dim);
    min-height: 15px;
  }

  #toast {
    position: absolute;
    left: 50%;
    bottom: 28px;
    transform: translateX(-50%);
    max-width: 70%;
    padding: 9px 16px;
    border-radius: 10px;
    background: var(--bg-glass);
    backdrop-filter: blur(14px);
    border: 1px solid color-mix(in srgb, var(--fg) 10%, transparent);
    box-shadow: var(--shadow);
    font-size: 13px;
    text-align: center;
    z-index: 60;
    pointer-events: none;
  }

  #info-panel {
    position: absolute;
    left: 12px;
    bottom: 12px;
    padding: 9px 13px;
    border-radius: 10px;
    background: var(--bg-glass);
    backdrop-filter: blur(14px);
    border: 1px solid color-mix(in srgb, var(--fg) 10%, transparent);
    font-size: 12px;
    line-height: 1.6;
    z-index: 12;
    pointer-events: none;
    min-width: 190px;
  }
  .info-row {
    display: flex;
    justify-content: space-between;
    gap: 16px;
  }
  .info-row span {
    color: var(--fg-dim);
  }
  .info-row b {
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
</style>
