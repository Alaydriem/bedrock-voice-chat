// Bedrock Dedicated Server provisioning, used by `dev-server.js --bds`.
//
// Errors throw rather than exit, as in `bds.js`.

const { execFileSync, spawn, spawnSync } = require('child_process');
const {
  chmodSync,
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} = require('fs');
const path = require('path');

const { buildAndDeployBds, buildBdsPack } = require('./bds');
const { Download } = require('./download');

const BDS_VERSION = '1.26.66.1';
const MANIFEST = '.bvc-dev.json';

// Operator state that an upgrade must not overwrite. The zip ships defaults for each of these.
const PRESERVED = [
  'server.properties',
  'allowlist.json',
  'permissions.json',
  'worlds',
  'config',
  'development_behavior_packs',
  'development_resource_packs',
];

// bvc-launcher's exit code for a world BDS has not created yet (Launcher::WORLD_NOT_CREATED).
const WORLD_NOT_CREATED = 2;
// How long the first start may take to create the world and report "Server started.".
const FIRST_START_TIMEOUT_MS = 180_000;

const modsDir = path.join(__dirname, '..');
const repoRoot = path.join(modsDir, '..');
const isWindows = process.platform === 'win32';

class BedrockServer {
  // Server directory: BDS_SERVER_PATH, else mods/.dev/bds. Created when missing.
  static serverDir(env) {
    const dir = env.BDS_SERVER_PATH || path.join(modsDir, '.dev', 'bds');
    mkdirSync(dir, { recursive: true });
    return dir;
  }

  static exe(serverDir) {
    return path.join(serverDir, isWindows ? 'bedrock_server.exe' : 'bedrock_server');
  }

  static url(version) {
    const platform = isWindows ? 'bin-win' : 'bin-linux';
    return `https://www.minecraft.net/bedrockdedicatedserver/${platform}/bedrock-server-${version}.zip`;
  }

  // Installs BDS_VERSION (default BDS_VERSION above) into `serverDir`. A manifest records the
  // installed version, so later runs make no network calls. A different version upgrades in
  // place and keeps the PRESERVED files. A server that has no manifest was installed by hand and
  // is used as it is.
  static async provision(serverDir, env) {
    const version = env.BDS_VERSION || BDS_VERSION;
    const manifestFile = path.join(serverDir, MANIFEST);
    const exe = BedrockServer.exe(serverDir);

    if (existsSync(exe) && !existsSync(manifestFile)) {
      console.log(`[dev-server] using the BDS install in ${serverDir} as it is (no ${MANIFEST})`);
      return;
    }
    const installed = existsSync(manifestFile)
      ? JSON.parse(readFileSync(manifestFile, 'utf8')).version
      : null;
    if (existsSync(exe) && installed === version) {
      console.log(`[dev-server] ${serverDir} is provisioned for BDS ${version}`);
      return;
    }

    const zip = path.join(serverDir, `bedrock-server-${version}.zip`);
    const staging = path.join(serverDir, '.bvc-dev-extract');
    rmSync(staging, { recursive: true, force: true });
    mkdirSync(staging);
    try {
      await Download.file(BedrockServer.url(version), zip, null);
      BedrockServer.extract(zip, staging);
      const upgrade = existsSync(exe);
      for (const entry of readdirSync(staging)) {
        const dest = path.join(serverDir, entry);
        if (upgrade && PRESERVED.includes(entry) && existsSync(dest)) continue;
        cpSync(path.join(staging, entry), dest, { recursive: true, force: true });
      }
      if (!existsSync(exe)) throw new Error(`${path.basename(exe)} is not in ${zip}`);
      if (!isWindows) chmodSync(exe, 0o755);
      writeFileSync(manifestFile, `${JSON.stringify({ version }, null, 2)}\n`);
      console.log(
        `[dev-server] ${upgrade ? `upgraded BDS ${installed} to` : 'installed BDS'} ${version} in ${serverDir}`
      );
    } finally {
      rmSync(staging, { recursive: true, force: true });
      rmSync(zip, { force: true });
    }
  }

  // Installs BDS, builds the packs when `build` is set, and has the launcher install them and
  // prepare the world. Returns the server directory, ready to start.
  static async setup(env, { noNet, build }) {
    const serverDir = BedrockServer.serverDir(env);
    await BedrockServer.provision(serverDir, env);
    // The launcher installs the full add-on. The no-net variant is outside its scope, so
    // bds.js deploys that one once the launcher has prepared the world.
    if (noNet) {
      BedrockServer.unstageAddon(serverDir);
    } else if (build) {
      buildBdsPack();
      BedrockServer.stageAddon(serverDir);
    }
    await BedrockServer.prepare(serverDir, env);
    if (noNet && build) buildAndDeployBds(serverDir, true);
    return serverDir;
  }

  // The launcher installs the add-on from the path a release puts it at.
  static addonPath(serverDir) {
    return path.join(serverDir, 'bvc', 'packs', 'bvc-bds-pack.mcaddon');
  }

  // Puts the full add-on built in mods/bds/ where the launcher reads it.
  static stageAddon(serverDir) {
    const built = path.join(modsDir, 'bds', 'bedrock-voice-chat.mcaddon');
    if (!existsSync(built)) throw new Error(`BDS add-on not found: ${built}`);
    const dest = BedrockServer.addonPath(serverDir);
    mkdirSync(path.dirname(dest), { recursive: true });
    copyFileSync(built, dest);
    console.log(`[dev-server] staged ${path.basename(built)} for the launcher`);
  }

  // The no-net packs are deployed by bds.js. A staged full add-on would replace them.
  static unstageAddon(serverDir) {
    rmSync(BedrockServer.addonPath(serverDir), { force: true });
  }

  static launcherBin(env) {
    if (env.BVC_LAUNCHER_BIN) return env.BVC_LAUNCHER_BIN;
    const exe = isWindows ? 'bvc-launcher.exe' : 'bvc-launcher';
    return path.join(repoRoot, 'server', 'target', 'debug', exe);
  }

  // Runs `bvc-launcher prepare`: installs the staged add-on, allows the script modules, and
  // enables Beta APIs and the packs on the world. When BDS has not created the world yet, starts
  // it once to create it and prepares again.
  static async prepare(serverDir, env) {
    const bin = BedrockServer.launcherBin(env);
    if (!existsSync(bin)) {
      throw new Error(`bvc-launcher not found at ${bin}. Run: mise run build-launcher`);
    }
    const run = () => spawnSync(bin, ['prepare', serverDir], { stdio: 'inherit' }).status;

    let code = run();
    if (code === WORLD_NOT_CREATED) {
      await BedrockServer.createWorld(serverDir);
      code = run();
    }
    if (code !== 0) throw new Error(`bvc-launcher prepare exited with ${code}`);
  }

  // Starts BDS until it reports "Server started.", by which point it has written the world, then
  // stops it.
  static createWorld(serverDir) {
    console.log('\n[dev-server] starting BDS once to create the world\n');
    return new Promise((resolve, reject) => {
      const proc = spawn(BedrockServer.exe(serverDir), [], {
        cwd: serverDir,
        stdio: ['pipe', 'pipe', 'inherit'],
      });
      const timer = setTimeout(() => {
        proc.kill();
        reject(new Error('BDS did not report "Server started." while creating the world'));
      }, FIRST_START_TIMEOUT_MS);
      let stopping = false;
      proc.stdout.on('data', (chunk) => {
        process.stdout.write(chunk);
        if (!stopping && chunk.toString().includes('Server started.')) {
          stopping = true;
          proc.stdin.write('stop\n');
        }
      });
      proc.on('error', (e) => {
        clearTimeout(timer);
        reject(e);
      });
      proc.on('exit', (code) => {
        clearTimeout(timer);
        if (stopping) resolve();
        else reject(new Error(`BDS exited with ${code} before it created the world`));
      });
    });
  }

  // Windows ships bsdtar, which reads zip, as System32\tar.exe. The full path matters: a Git Bash
  // `tar` earlier on PATH is GNU tar, which does not.
  static extract(zip, dest) {
    if (isWindows) {
      const tar = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'tar.exe');
      execFileSync(tar, ['-xf', zip, '-C', dest], { stdio: 'inherit' });
    } else {
      execFileSync('unzip', ['-q', '-o', zip, '-d', dest], { stdio: 'inherit' });
    }
  }
}

module.exports = { BedrockServer, BDS_VERSION };
