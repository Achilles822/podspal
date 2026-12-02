import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const typeBuf = Buffer.from(type, "ascii");
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crcBuf]);
}

function encodePng(width, height, rgba) {
  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    raw[y * (stride + 1)] = 0;
    rgba.copy(raw, y * (stride + 1) + 1, y * stride, (y + 1) * stride);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;
  const idat = zlib.deflateSync(raw, { level: 9 });
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    pngChunk("IHDR", ihdr),
    pngChunk("IDAT", idat),
    pngChunk("IEND", Buffer.alloc(0)),
  ]);
}

function sdRoundedBox(px, py, bx, by, r) {
  const qx = Math.abs(px) - bx + r;
  const qy = Math.abs(py) - by + r;
  return (
    Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) +
    Math.min(Math.max(qx, qy), 0) -
    r
  );
}

function sdSegment(px, py, ax, ay, bx, by) {
  const pax = px - ax;
  const pay = py - ay;
  const bax = bx - ax;
  const bay = by - ay;
  const h = Math.max(0, Math.min(1, (pax * bax + pay * bay) / (bax * bax + bay * bay)));
  return Math.hypot(pax - bax * h, pay - bay * h);
}

function smoothstep(edge0, edge1, x) {
  const t = Math.max(0, Math.min(1, (x - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}

function renderIcon(size) {
  const rgba = Buffer.alloc(size * size * 4);
  const aa = 1.6 / size;

  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      // Normalized coords in [-1, 1]
      const u = ((x + 0.5) / size) * 2 - 1;
      const v = ((y + 0.5) / size) * 2 - 1;

      // Squircle glass tile background
      const dTile = sdRoundedBox(u, v, 0.86, 0.86, 0.42);
      const tileAlpha = 1 - smoothstep(-aa, aa, dTile);

      if (tileAlpha <= 0.001) continue;

      // Deep luminous liquid-glass blue/cyan gradient
      const gradT = Math.max(0, Math.min(1, (u * 0.45 + v * 0.75 + 1.0) * 0.5));
      let r = 42 + (14 - 42) * gradT;
      let g = 148 + (82 - 148) * gradT;
      let b = 255 + (214 - 255) * gradT;

      // Top-left glass specular highlight
      const spec = Math.exp(-((u + 0.35) ** 2 + (v + 0.48) ** 2) * 3.2);
      r += spec * 85;
      g += spec * 95;
      b += spec * 70;

      // Rim highlight along tile border
      const rim = Math.exp(-Math.abs(dTile + 0.035) * 28) * (v < 0.2 ? 0.65 : 0.25);
      r += rim * 140;
      g += rim * 165;
      b += rim * 190;

      // Left & right AirPods silhouettes (clean crisp white)
      const leftHead = Math.hypot((u + 0.26) * 1.0, (v + 0.14) * 1.15) - 0.195;
      const leftStem = sdSegment(u, v, -0.19, 0.0, -0.16, 0.44) - 0.068;
      const dLeft = Math.min(leftHead, leftStem);

      const rightHead = Math.hypot((u - 0.26) * 1.0, (v + 0.14) * 1.15) - 0.195;
      const rightStem = sdSegment(u, v, 0.19, 0.0, 0.16, 0.44) - 0.068;
      const dRight = Math.min(rightHead, rightStem);

      const dPods = Math.min(dLeft, dRight);
      const podAlpha = 1 - smoothstep(-aa, aa, dPods);

      // Subtle sensor dot inside each earbud head
      const dLeftDot = Math.hypot(u + 0.31, v + 0.15) - 0.042;
      const dRightDot = Math.hypot(u - 0.31, v + 0.15) - 0.042;
      const dotAlpha = 1 - smoothstep(-aa, aa, Math.min(dLeftDot, dRightDot));

      if (podAlpha > 0) {
        const podShade = 248 - Math.max(0, v) * 24;
        r = r * (1 - podAlpha) + podShade * podAlpha;
        g = g * (1 - podAlpha) + (podShade + 2) * podAlpha;
        b = b * (1 - podAlpha) + 255 * podAlpha;

        if (dotAlpha > 0) {
          const blend = dotAlpha * podAlpha * 0.72;
          r = r * (1 - blend) + 32 * blend;
          g = g * (1 - blend) + 74 * blend;
          b = b * (1 - blend) + 148 * blend;
        }
      }

      const idx = (y * size + x) * 4;
      rgba[idx] = Math.max(0, Math.min(255, Math.round(r)));
      rgba[idx + 1] = Math.max(0, Math.min(255, Math.round(g)));
      rgba[idx + 2] = Math.max(0, Math.min(255, Math.round(b)));
      rgba[idx + 3] = Math.max(0, Math.min(255, Math.round(tileAlpha * 255)));
    }
  }

  return encodePng(size, size, rgba);
}

function encodeIco(pngBuffers, sizes) {
  const count = pngBuffers.length;
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2); // icon
  header.writeUInt16LE(count, 4);

  const entries = [];
  let offset = 6 + count * 16;
  for (let i = 0; i < count; i++) {
    const entry = Buffer.alloc(16);
    const s = sizes[i];
    entry[0] = s >= 256 ? 0 : s;
    entry[1] = s >= 256 ? 0 : s;
    entry[2] = 0;
    entry[3] = 0;
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(pngBuffers[i].length, 8);
    entry.writeUInt32LE(offset, 12);
    offset += pngBuffers[i].length;
    entries.push(entry);
  }
  return Buffer.concat([header, ...entries, ...pngBuffers]);
}

const outDir = path.resolve("src-tauri/icons");
fs.mkdirSync(outDir, { recursive: true });

const png16 = renderIcon(16);
const png32 = renderIcon(32);
const png48 = renderIcon(48);
const png128 = renderIcon(128);
const png256 = renderIcon(256);

fs.writeFileSync(path.join(outDir, "32x32.png"), png32);
fs.writeFileSync(path.join(outDir, "128x128.png"), png128);
fs.writeFileSync(path.join(outDir, "128x128@2x.png"), png256);
fs.writeFileSync(path.join(outDir, "icon.ico"), encodeIco([png16, png32, png48, png256], [16, 32, 48, 256]));
console.log("Generated PodsPal icons successfully in", outDir);
