// Alat bantu kecil untuk animasi prosedural.
export const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
export const lerp = (a, b, t) => a + (b - a) * t;
export const smooth = (t) => { t = clamp(t, 0, 1); return t * t * (3 - 2 * t); };
export const rand = (a, b) => a + Math.random() * (b - a);
export const pick = (arr) => arr[Math.floor(Math.random() * arr.length)];

// Bobot aksi: naik halus di awal, turun halus di akhir.
export function actionWeight(t, duration, fade = 0.25) {
  return Math.min(smooth(t / fade), smooth((duration - t) / fade));
}

// Pengatur kedipan mata alami (sesekali kedip dua kali).
export class Blinker {
  constructor() { this.next = rand(1.5, 4); this.t = -1; }
  update(dt) {
    this.next -= dt;
    if (this.next <= 0 && this.t < 0) { this.t = 0; }
    if (this.t >= 0) {
      this.t += dt;
      const d = 0.16;
      const v = this.t < d / 2 ? this.t / (d / 2) : 1 - (this.t - d / 2) / (d / 2);
      if (this.t >= d) {
        this.t = -1;
        this.next = Math.random() < 0.2 ? 0.12 : rand(2, 5.5);
        return 0;
      }
      return clamp(v, 0, 1);
    }
    return 0;
  }
}
