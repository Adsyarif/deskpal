# Live2D character packs

DeskPal can show Cubism 3/4 Live2D models. The runtime it needs, the **Live2D Cubism Core**, is proprietary, so DeskPal does not ship it. Each user installs it once.

## Install the Cubism Core

1. Download the **Cubism SDK for Web** from live2d.com and accept its license. Check whether your use needs a release license.
2. Copy `Core/live2dcubismcore.min.js` from the SDK into the `live2d` folder of the DeskPal data directory:
   - Windows: `%APPDATA%\app.deskpal.desktop\live2d\live2dcubismcore.min.js`
3. Restart DeskPal.

Without this file, Live2D packs still import, with a warning. Characters that use them fall back to the built-in sprite.

Do not commit this file to the repository and do not add it to the installer.

## Pack layout

A Live2D pack is flat: every file sits in the zip root. A `.model3.json` that references a file in a subfolder, such as `tex/texture_00.png`, is rejected. Before you zip a model exported from Cubism Editor, move every file to one folder and edit the paths in the `.model3.json` to bare file names.

```
manifest.json
hiyori.model3.json
hiyori.moc3
texture_00.png
hiyori.physics3.json        (optional)
idle.motion3.json           (one per motion)
```

`manifest.json`:

```json
{
  "manifest_version": 2,
  "id": "hiyori",
  "name": "Hiyori",
  "renderer": "live2d",
  "model": { "file": "hiyori.model3.json", "width": 300, "height": 400 },
  "states": {
    "idle":  { "loop": true,  "clip": "Idle" },
    "happy": { "loop": false, "duration_ms": 2000, "clip": "TapBody" }
  },
  "fallback_state": "idle",
  "anchor": { "x": 150, "y": 400 },
  "bubble_offset": { "x": 0, "y": -10 },
  "floor_mode": "ground",
  "capabilities": { "can_walk": false, "has_expressions": false, "has_voice": false, "can_sit_on_window": false }
}
```

- `clip` is a motion **group** name from the `.model3.json` `Motions` object. A state without a known group uses the fallback state's group, then idle's.
- Looping states restart their group's motion when it ends.

## Import checks

- The `.model3.json` must have `"Version": 3`. Every reference in it must be a plain file name that exists in the zip, with matching case.
- The `.moc3` must start with the `MOC3` header.
- Textures must be PNGs of at most 4096×4096, and there can be at most 16 of them.
- Every referenced `.json` file must parse.
- `Sound` entries in motions are ignored.
