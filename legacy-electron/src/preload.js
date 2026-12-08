// Jembatan aman antara tampilan (renderer) dan proses utama.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('mate', {
  setClickThrough: (ignore) => ipcRenderer.send('set-clickthrough', ignore),
  dragMove: (dx, dy) => ipcRenderer.send('drag-move', { dx, dy }),
  showMenu: () => ipcRenderer.send('show-menu'),
  modelError: (msg) => ipcRenderer.send('model-error', msg),
  onCursor: (cb) => ipcRenderer.on('cursor', (_e, c) => cb(c)),
  onLoadModel: (cb) => ipcRenderer.on('load-model', (_e, m) => cb(m)),
  onUseBuiltIn: (cb) => ipcRenderer.on('use-builtin', () => cb()),
});
