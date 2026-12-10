import fs from 'node:fs/promises';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { previewIds } from './publish-community-map-guide.mjs';

const terrainColors = { Fertile: '#e6d49d', Mountain: '#c4c6cf', Forest: '#b8d5b8', Barren: '#e5c4aa' };
const seatColors = ['#b54735', '#216fa0', '#7b4c9e', '#796515'];
const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');
const coordinate = ({ q, r }) => `${q},${r}`;
const finitePosition = (position) => Number.isInteger(position?.q) && Number.isInteger(position?.r);

export function validateLayouts(data) {
  if (
    data?.coordinateSystem !== 'axial-flat-top' ||
    !Array.isArray(data.layouts) ||
    data.layouts.length !== 6
  )
    throw new Error('Expected six canonical axial-flat-top layouts');
  const ids = data.layouts.map((layout) => `${layout.map}_${layout.players}`).sort();
  if (JSON.stringify(ids) !== JSON.stringify([...previewIds].sort()))
    throw new Error('Expected Standard and CommunityV1 for 2, 3, and 4 players');
  for (const layout of data.layouts) {
    if (layout.homeLayout !== 'ClockwiseV1' || !Array.isArray(layout.regions))
      throw new Error('Unexpected canonical home layout');
    const positions = new Set();
    const seats = [];
    for (const region of layout.regions) {
      if (
        !['home', 'unexplored'].includes(region.type) ||
        !finitePosition(region.anchor) ||
        region.hexes?.length !== 4
      )
        throw new Error('Invalid canonical region');
      if (region.type === 'home') {
        seats.push(region.seat);
        if (region.hexes.filter((hex) => hex.startingCity).length !== 1)
          throw new Error('Each home needs exactly one starting city');
      }
      for (const hex of region.hexes) {
        if (!finitePosition(hex) || positions.has(coordinate(hex)))
          throw new Error('Duplicate or invalid canonical hex');
        positions.add(coordinate(hex));
        if (region.type === 'home' && !Object.hasOwn(terrainColors, hex.terrain))
          throw new Error('Unexpected standard home terrain');
        if (
          region.type === 'unexplored' &&
          (hex.startingCity || (hex.terrain && hex.terrain !== 'Unexplored'))
        )
          throw new Error('Preview must not reveal randomized terrain');
      }
    }
    if (JSON.stringify(seats.sort()) !== JSON.stringify(Array.from({ length: layout.players }, (_, i) => i)))
      throw new Error('Home seats do not match player count');
  }
  return data;
}

// Flat-top axial coordinates: x = 3q/2, y = sqrt(3)(r + q/2).
export function projectHex({ q, r }) {
  return { x: 1.5 * q, y: Math.sqrt(3) * (r + q / 2) };
}
const number = (value) => Number(value.toFixed(3));

export function layoutSvg(layout) {
  const hexes = layout.regions.flatMap((region) => region.hexes);
  const centers = hexes.map(projectHex);
  const minX = Math.min(...centers.map(({ x }) => x)) - 1;
  const maxX = Math.max(...centers.map(({ x }) => x)) + 1;
  const minY = Math.min(...centers.map(({ y }) => y)) - Math.sqrt(3) / 2;
  const maxY = Math.max(...centers.map(({ y }) => y)) + Math.sqrt(3) / 2;
  const radius = Math.min(34, 1000 / (maxX - minX), 650 / (maxY - minY));
  const width = 1100;
  const mapHeight = (maxY - minY) * radius;
  const height = Math.ceil(mapHeight + 220);
  const shiftX = (width - (maxX - minX) * radius) / 2 - minX * radius;
  const shiftY = 100 - minY * radius;
  const title = `${layout.map === 'Standard' ? 'Standard' : 'Community'} · ${layout.players} players`;
  const unknown = layout.regions.filter((region) => region.type === 'unexplored').length;
  const parts = [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img" aria-labelledby="title description">`,
    `<title id="title">${title}</title>`,
    `<desc id="description">Original schematic. ${layout.players} standard home regions and ${unknown} unexplored regions; ${hexes.length} hexes. H labels mark starting cities. Question marks hide randomized terrain.</desc>`,
    `<rect width="100%" height="100%" fill="#faf8f2"/>`,
    `<g font-family="Arial, sans-serif" text-anchor="middle" fill="#28343c">`,
    `<text x="550" y="38" font-size="25" font-weight="700">${title}</text>`,
    `<text x="550" y="66" font-size="16">${layout.players} home regions · ${unknown} unexplored regions · ${hexes.length} hexes</text>`,
  ];
  for (const region of layout.regions) {
    const boundary = new Map();
    const labels = [];
    for (const hex of region.hexes) {
      const p = projectHex(hex);
      const x = p.x * radius + shiftX;
      const y = p.y * radius + shiftY;
      const vertices = Array.from({ length: 6 }, (_, index) => {
        const angle = (Math.PI * index) / 3;
        return [number(x + radius * Math.cos(angle)), number(y + radius * Math.sin(angle))];
      });
      const home = region.type === 'home';
      parts.push(
        `<polygon data-hex="${coordinate(hex)}" points="${vertices.map((v) => v.join(',')).join(' ')}" fill="${home ? terrainColors[hex.terrain] : '#e5e9ec'}" stroke="#adb7bd" stroke-width="1"/>`,
      );
      for (let index = 0; index < 6; index++) {
        const a = vertices[index];
        const b = vertices[(index + 1) % 6];
        // Round only the edge key so floating point noise cannot split shared edges.
        const key = [a, b]
          .map((v) => v.map((n) => n.toFixed(2)).join(','))
          .sort()
          .join('|');
        if (boundary.has(key)) boundary.delete(key);
        else boundary.set(key, [a, b]);
      }
      if (home && hex.startingCity) {
        labels.push(
          `<text x="${number(x)}" y="${number(y - 2)}" font-size="${number(radius * 0.62)}" fill="${seatColors[region.seat]}" font-weight="700">H${region.seat + 1}</text>`,
        );
        labels.push(
          `<text x="${number(x)}" y="${number(y + radius * 0.43)}" font-size="${number(radius * 0.32)}">${hex.terrain}</text>`,
        );
      } else {
        labels.push(
          `<text x="${number(x)}" y="${number(y + 4)}" font-size="${number(radius * (home ? 0.34 : 0.62))}"${home ? '' : ' fill="#687780"'}>${home ? hex.terrain : '?'}</text>`,
        );
      }
    }
    parts.push(
      `<g fill="none" stroke="${region.type === 'home' ? seatColors[region.seat] : '#78878f'}" stroke-width="${region.type === 'home' ? '3' : '2'}" stroke-linejoin="round">`,
    );
    for (const [a, b] of boundary.values()) parts.push(`<path d="M ${a.join(' ')} L ${b.join(' ')}"/>`);
    parts.push('</g>', ...labels);
  }
  const bottom = Math.ceil(mapHeight + 132);
  parts.push(
    `<text x="550" y="${bottom}" font-size="16">H1–H${layout.players}: starting homes · ?: unexplored terrain · bold outlines: regions</text>`,
    `<text x="550" y="${bottom + 25}" font-size="14">Standard home terrain shown; civilization-specific starting regions still apply.</text>`,
    `<text x="550" y="${bottom + 48}" font-size="14">Geometry preview only. Random terrain and rules unchanged. No balance or sanction claim.</text>`,
    '</g></svg>\n',
  );
  return { svg: parts.join('\n'), width, height };
}

export async function buildPreviews({ layoutsPath, output, svgOnly = false }) {
  const source = await fs.readFile(layoutsPath);
  const data = validateLayouts(JSON.parse(source));
  await fs.mkdir(output, { recursive: true });
  const manifest = { sourceSha256: sha256(source), previews: [] };
  let browser;
  try {
    if (!svgOnly) {
      const { chromium } = await import('playwright');
      browser = await chromium.launch({ headless: true });
    }
    for (const layout of data.layouts) {
      const id = `${layout.map}_${layout.players}`;
      const base = `map-${layout.map === 'Standard' ? 'standard' : 'community'}-${layout.players}p`;
      const { svg, width, height } = layoutSvg(layout);
      await fs.writeFile(path.join(output, `${base}.svg`), svg);
      const item = { id, svg: `${base}.svg`, width, height };
      if (browser) {
        const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1 });
        await page.route('**/*', (route) => route.abort());
        await page.setContent(`<html><body style="margin:0">${svg}</body></html>`);
        const png = await page.locator('svg').screenshot({ type: 'png', animations: 'disabled' });
        await page.close();
        item.file = `${base}.png`;
        item.sha256 = sha256(png);
        // Board-overview screenshots use BGS's documented public image namespace.
        item.key = `screenshot-${base}-${item.sha256.slice(0, 20)}`;
        await fs.writeFile(path.join(output, item.file), png);
      }
      manifest.previews.push(item);
    }
  } finally {
    await browser?.close();
  }
  await fs.writeFile(path.join(output, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n');
  return manifest;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  if (
    args.some((arg) => arg !== '--svg-only' && !arg.startsWith('--layouts=') && !arg.startsWith('--output='))
  )
    throw new Error('Use [--layouts=<canonical.json>] [--output=<directory>] [--svg-only]');
  const root = fileURLToPath(new URL('..', import.meta.url));
  buildPreviews({
    layoutsPath:
      args.find((arg) => arg.startsWith('--layouts='))?.slice(10) ??
      path.join(root, '../docs/community-map-layouts.json'),
    output:
      args.find((arg) => arg.startsWith('--output='))?.slice(9) ?? path.join(root, 'dist/community-maps'),
    svgOnly: args.includes('--svg-only'),
  })
    .then((result) => console.log(JSON.stringify(result, null, 2)))
    .catch((error) => {
      console.error(error.message);
      process.exitCode = 1;
    });
}
