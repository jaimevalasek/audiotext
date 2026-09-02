import { spawn, spawnSync, type ChildProcess } from 'node:child_process'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'

/**
 * Drives the real Windows binary through `tauri-driver`.
 *
 * This is the only automation the plan accepts as proof that the shipped app
 * works: a browser preview cannot exercise the tray, global accelerators,
 * microphone, clipboard or the SQLite file. Nothing here starts a dev server or
 * loads the prototype.
 *
 * Prerequisites, both external to npm:
 *   cargo install tauri-driver --locked
 *   Microsoft Edge WebDriver (msedgedriver) matching the installed WebView2
 *
 * Run it through the build coordinator: npm run test:e2e:desktop
 */
const APP_BINARY = resolve(
  process.cwd(),
  'src-tauri/target/debug/aioson-audiotext.exe',
)

let tauriDriver: ChildProcess | undefined

export const config: WebdriverIO.Config = {
  runner: 'local',
  specs: ['./tests/e2e/**/*.e2e.ts'],
  maxInstances: 1,
  // One window, one tray, one database: parallel sessions would violate the
  // single-instance invariant the app is built around.
  capabilities: [
    {
      // @ts-expect-error tauri:options is a tauri-driver extension capability
      'tauri:options': { application: APP_BINARY },
      browserName: 'wry',
    },
  ],
  reporters: ['spec'],
  framework: 'mocha',
  mochaOpts: {
    ui: 'bdd',
    timeout: 120_000,
  },
  hostname: '127.0.0.1',
  port: 4444,
  waitforTimeout: 15_000,

  onPrepare: () => {
    if (!existsSync(APP_BINARY)) {
      throw new Error(
        `Binário não encontrado em ${APP_BINARY}. Compile antes com: npm run tauri:dev (ou npm run build:desktop).`,
      )
    }
    const probe = spawnSync('tauri-driver', ['--help'], { encoding: 'utf8' })
    if (probe.error) {
      throw new Error(
        'tauri-driver não está no PATH. Instale com: cargo install tauri-driver --locked',
      )
    }
    tauriDriver = spawn('tauri-driver', [], { stdio: [null, process.stdout, process.stderr] })
  },

  onComplete: () => {
    tauriDriver?.kill()
  },
}
