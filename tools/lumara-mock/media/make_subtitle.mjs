// Writes subtitle.sup, a tiny PGS (Blu-ray picture subtitle) file: a white
// 320x40 bar on a 1920x1080 screen, shown from 1 s to 60 s (libpgs skips a first
// picture at exactly 0 s, which no real film has). Written by hand so
// the repository needs no copyrighted disc rip and no encoder.
// Format: http://blog.thescorpius.com/index.php/2017/07/15/presentation-graphic-stream-sup-files-bluray-subtitle-format/
//
// Usage: node tools/lumara-mock/media/make_subtitle.mjs
//
// clip.mp4 next to it is 12 s of a moving square (160x90, VP9), recorded from a
// canvas with Chrome's MediaRecorder as fragmented MP4 with a key frame about
// every 2 s. VP9 because the old Chromium test builds have no H.264.
import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [W, H, w, h] = [1920, 1080, 320, 40];
const [x, y] = [(W - w) / 2, 940];
const u16 = (n) => [n >> 8, n & 255];
const u24 = (n) => [n >> 16, (n >> 8) & 255, n & 255];

// One segment: "PG", presentation time (90 kHz), decode time, type, size, body.
const segment = (seconds, type, body) => {
  const head = Buffer.alloc(13);
  head.write('PG', 0, 'latin1');
  head.writeUInt32BE(Math.round(seconds * 90000), 2);
  head[10] = type;
  head.writeUInt16BE(body.length, 11);
  return Buffer.concat([head, Buffer.from(body)]);
};
const PALETTE = 0x14, OBJECT = 0x15, COMPOSITION = 0x16, WINDOW = 0x17, END = 0x80;
const window = [1, 0, ...u16(x), ...u16(y), ...u16(w), ...u16(h)];
// Run-length row: `w` pixels of colour 1, then end of line.
const row = [0, 0xc0 | (w >> 8), w & 255, 1, 0, 0];
const pixels = Array.from({ length: h }, () => row).flat();

const show = [
  segment(1, COMPOSITION, [...u16(W), ...u16(H), 0x10, ...u16(0), 0x80, 0, 0, 1, ...u16(0), 0, 0, ...u16(x), ...u16(y)]),
  segment(1, WINDOW, window),
  segment(1, PALETTE, [0, 0, 1, 235, 128, 128, 255]),
  segment(1, OBJECT, [...u16(0), 0, 0xc0, ...u24(pixels.length + 4), ...u16(w), ...u16(h), ...pixels]),
  segment(1, END, []),
];
const clear = [
  segment(60, COMPOSITION, [...u16(W), ...u16(H), 0x10, ...u16(1), 0, 0, 0, 0]),
  segment(60, WINDOW, window),
  segment(60, END, []),
];
const out = join(dirname(fileURLToPath(import.meta.url)), 'subtitle.sup');
writeFileSync(out, Buffer.concat([...show, ...clear]));
console.log(`wrote ${out}`);
