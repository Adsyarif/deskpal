// DeskPal - proses utama (main process) Electron.
// Mengatur jendela transparan, ikon tray, menu, dan penyimpanan pengaturan.
const { app, BrowserWindow, Tray, Menu, ipcMain, dialog, screen, nativeImage } = require('electron');
const path = require('path');
const fs = require('fs');

// Hanya satu DeskPal yang boleh berjalan.
if (!app.requestSingleInstanceLock()) {
  app.quit();
}

const SIZES = {
  kecil: { width: 240, height: 360 },
  sedang: { width: 320, height: 480 },
  besar: { width: 440, height: 660 },
};

const configPath = () => path.join(app.getPath('userData'), 'pengaturan.json');
let config = { size: 'sedang', modelPath: null, x: null, y: null, alwaysOnTop: true };

function loadConfig() {
  try {
    config = { ...config, ...JSON.parse(fs.readFileSync(configPath(), 'utf8')) };
  } catch (_) { /* belum ada pengaturan: pakai bawaan */ }
  if (!SIZES[config.size]) config.size = 'sedang';
}

function saveConfig() {
  try {
    fs.mkdirSync(path.dirname(configPath()), { recursive: true });
    fs.writeFileSync(configPath(), JSON.stringify(config, null, 2));
  } catch (e) {
    console.error('Gagal menyimpan pengaturan:', e);
  }
}

let win = null;
let tray = null;
let cursorTimer = null;

function defaultPosition(size) {
  const wa = screen.getPrimaryDisplay().workArea;
  return { x: wa.x + wa.width - size.width - 40, y: wa.y + wa.height - size.height };
}

function createWindow() {
  const size = SIZES[config.size];
  let pos = { x: config.x, y: config.y };
  // Kalau posisi tersimpan berada di luar layar (misal monitor dicabut), kembali ke pojok kanan bawah.
  const onScreen = pos.x !== null && screen.getAllDisplays().some((d) => {
    const b = d.workArea;
    return pos.x + size.width / 2 >= b.x && pos.x + size.width / 2 <= b.x + b.width &&
      pos.y + size.height / 2 >= b.y && pos.y + size.height / 2 <= b.y + b.height;
  });
  if (!onScreen) pos = defaultPosition(size);

  win = new BrowserWindow({
    ...size,
    x: pos.x,
    y: pos.y,
    transparent: true,
    frame: false,
    resizable: false,
    maximizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    hasShadow: false,
    backgroundColor: '#00000000',
    alwaysOnTop: config.alwaysOnTop,
    icon: path.join(__dirname, '..', 'assets', 'icon.png'),
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      backgroundThrottling: false,
    },
  });
  if (config.alwaysOnTop) win.setAlwaysOnTop(true, 'screen-saver');

  // Awalnya tembus klik; renderer akan mematikannya saat kursor tepat di atas karakter.
  win.setIgnoreMouseEvents(true, { forward: true });
  win.loadFile(path.join(__dirname, 'index.html'));

  win.webContents.on('did-finish-load', () => {
    if (config.modelPath && fs.existsSync(config.modelPath)) {
      sendModel(config.modelPath);
    }
  });

  win.on('moved', () => {
    const [x, y] = win.getPosition();
    config.x = x; config.y = y; saveConfig();
  });

  // Kirim posisi kursor (relatif ke jendela) supaya karakter bisa melirik ke arah mouse.
  cursorTimer = setInterval(() => {
    if (!win || win.isDestroyed() || !win.isVisible()) return;
    const p = screen.getCursorScreenPoint();
    const b = win.getBounds();
    win.webContents.send('cursor', { x: p.x - b.x, y: p.y - b.y, w: b.width, h: b.height });
  }, 50);

  win.on('closed', () => { win = null; clearInterval(cursorTimer); });
}

function sendModel(filePath) {
  try {
    const data = fs.readFileSync(filePath);
    win.webContents.send('load-model', { name: path.basename(filePath), data });
  } catch (e) {
    dialog.showErrorBox('DeskPal', 'Tidak bisa membaca file model:\n' + e.message);
  }
}

async function chooseModel() {
  const res = await dialog.showOpenDialog(win, {
    title: 'Pilih model VRM',
    filters: [{ name: 'Model VRM', extensions: ['vrm'] }],
    properties: ['openFile'],
  });
  if (res.canceled || !res.filePaths[0]) return;
  config.modelPath = res.filePaths[0];
  saveConfig();
  sendModel(config.modelPath);
}

function useBuiltIn() {
  config.modelPath = null;
  saveConfig();
  win.webContents.send('use-builtin');
}

function setSize(name) {
  config.size = name;
  saveConfig();
  const b = win.getBounds();
  const s = SIZES[name];
  // Pertahankan posisi kaki (bawah-tengah) saat ukuran berubah.
  win.setBounds({
    x: Math.round(b.x + b.width / 2 - s.width / 2),
    y: Math.round(b.y + b.height - s.height),
    width: s.width,
    height: s.height,
  });
  buildMenus();
}

function resetPosition() {
  const s = SIZES[config.size];
  const p = defaultPosition(s);
  win.setBounds({ ...p, ...s });
}

function toggleAlwaysOnTop() {
  config.alwaysOnTop = !config.alwaysOnTop;
  saveConfig();
  win.setAlwaysOnTop(config.alwaysOnTop, 'screen-saver');
  buildMenus();
}

function toggleVisible() {
  if (win.isVisible()) win.hide(); else win.show();
  buildMenus();
}

function menuTemplate() {
  const autoStart = app.getLoginItemSettings().openAtLogin;
  return [
    { label: win && win.isVisible() ? 'Sembunyikan' : 'Tampilkan', click: toggleVisible },
    { type: 'separator' },
    { label: 'Muat model VRM…', click: chooseModel },
    { label: 'Pakai karakter bawaan (Mochi)', click: useBuiltIn },
    {
      label: 'Ukuran',
      submenu: Object.keys(SIZES).map((name) => ({
        label: name[0].toUpperCase() + name.slice(1),
        type: 'radio',
        checked: config.size === name,
        click: () => setSize(name),
      })),
    },
    { label: 'Selalu di atas jendela lain', type: 'checkbox', checked: config.alwaysOnTop, click: toggleAlwaysOnTop },
    { label: 'Kembalikan ke pojok kanan bawah', click: resetPosition },
    {
      label: 'Jalankan saat Windows menyala',
      type: 'checkbox',
      checked: autoStart,
      click: () => { app.setLoginItemSettings({ openAtLogin: !autoStart }); buildMenus(); },
    },
    { type: 'separator' },
    { label: 'Keluar', click: () => app.quit() },
  ];
}

function buildMenus() {
  if (!tray) return;
  tray.setContextMenu(Menu.buildFromTemplate(menuTemplate()));
}

// ---- Pesan dari renderer ----
ipcMain.on('set-clickthrough', (_e, ignore) => {
  if (!win) return;
  if (ignore) win.setIgnoreMouseEvents(true, { forward: true });
  else win.setIgnoreMouseEvents(false);
});

// Menggeser jendela saat karakter di-drag. Pakai setBounds dengan ukuran tetap
// agar jendela tidak membesar sendiri di layar dengan scaling (bug lama Windows).
ipcMain.on('drag-move', (_e, { dx, dy }) => {
  if (!win) return;
  const b = win.getBounds();
  const s = SIZES[config.size];
  win.setBounds({ x: Math.round(b.x + dx), y: Math.round(b.y + dy), width: s.width, height: s.height });
});

ipcMain.on('show-menu', () => {
  if (!win) return;
  Menu.buildFromTemplate(menuTemplate()).popup({ window: win });
});

ipcMain.on('model-error', (_e, msg) => {
  dialog.showErrorBox('DeskPal', 'Model VRM gagal dimuat:\n' + msg + '\n\nKembali ke karakter bawaan.');
  config.modelPath = null;
  saveConfig();
});

app.whenReady().then(() => {
  loadConfig();
  createWindow();
  tray = new Tray(nativeImage.createFromPath(path.join(__dirname, '..', 'assets', 'tray.png')));
  tray.setToolTip('DeskPal');
  tray.on('click', toggleVisible);
  buildMenus();
});

app.on('second-instance', () => { if (win) { win.show(); buildMenus(); } });
app.on('window-all-closed', () => app.quit());
