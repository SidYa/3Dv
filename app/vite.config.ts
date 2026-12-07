import { readFileSync } from 'node:fs'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig, type Plugin } from 'vite'

const host = process.env.TAURI_DEV_HOST;

// The viewer's native FBX path needs FBXLoader's internals (its parser
// classes and module state), so vite/fbx-native.js is appended to the
// module rather than imported. Pre-bundling would skip the transform, hence
// the exclude below.
const FBX_LOADER = /three[\\/]examples[\\/]jsm[\\/]loaders[\\/]FBXLoader\.js$/
function fbxNative(): Plugin {
  const glue = new URL('./vite/fbx-native.js', import.meta.url)
  return {
    name: '3dv-fbx-native',
    transform(code, id) {
      if (!FBX_LOADER.test(id.split('?')[0])) return
      return { code: code + '\n' + readFileSync(glue, 'utf8'), map: null }
    },
  }
}

// DRACOLoader names two decoder builds by URL, and Vite ships every file so
// named. loaders.ts always picks the glTF-only one (DRACO_GLTF_CONFIG); the
// general build (~1 MB of JS and WASM) is never fetched, so its URLs go.
const DRACO_LOADER = /three[\\/]examples[\\/]jsm[\\/]loaders[\\/]DRACOLoader\.js$/
const DRACO_GENERAL = /new URL\( '\.\.\/libs\/draco\/draco_(decoder\.wasm|wasm_wrapper\.js|decoder\.js)', import\.meta\.url \)\.toString\(\)/g
function dracoGltfOnly(): Plugin {
  return {
    name: '3dv-draco-gltf-only',
    transform(code, id) {
      if (!DRACO_LOADER.test(id.split('?')[0])) return
      const out = code.replace(DRACO_GENERAL, "''")
      if (out === code) this.warn('DRACOLoader changed: the general decoder build is shipped again')
      return { code: out, map: null }
    },
  }
}

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  plugins: [svelte(), fbxNative(), dracoGltfOnly()],
  optimizeDeps: { exclude: ['three/examples/jsm/loaders/FBXLoader.js', 'three/examples/jsm/loaders/DRACOLoader.js'] },
  clearScreen: false,
  server: {
    port: 1440,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: 'ws', host, port: 1441 } : undefined,
    watch: { ignored: ['**/core/**'] },
  },
  // Modern WebViews only: no syntax down-levelling, less code to parse at start.
  build: {
    target: ['es2022', 'chrome105'],
  },
})
