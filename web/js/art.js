// Grafiken: Vereinswappen (aus dem Datenpaket oder automatisch erzeugt) und Trikots.
import { esc } from './wuefl.js';

function hexToRgb(c) {
  c = String(c || '#888').replace('#', '');
  if (c.length === 3) c = c.split('').map((x) => x + x).join('');
  return [0, 2, 4].map((i) => parseInt(c.slice(i, i + 2), 16) || 0);
}
const light = (c) => { const [r, g, b] = hexToRgb(c); return 0.299 * r + 0.587 * g + 0.114 * b > 150; };

let uid = 0;

/**
 * Wappen als HTML. Logo-Quelle: season.logo > team.logo (URL relativ zum Paket oder data:-URI).
 * Ohne Logo wird ein Schild aus Vereinsfarben und Kürzel gezeichnet.
 */
export function crest(team, season, size = 96) {
  const logo = season?.logo || team?.logo;
  if (logo) {
    const src = /^(data:|https?:|\/)/.test(logo) ? logo : `data/${team.packBase || ''}${logo}`;
    return `<img class="crest" src="${esc(src)}" alt="${esc(team.name)}" width="${size}" height="${size}" onerror="this.replaceWith(Object.assign(document.createElement('span'),{innerHTML:this.dataset.fb}))" data-fb="${esc(crestSvg(team, season, size))}">`;
  }
  return crestSvg(team, season, size);
}

export function crestSvg(team, season, size = 96) {
  const kit = season?.kits?.home || {};
  const a = kit.shirt || '#888888';
  let b = kit.pattern_color || kit.shorts || '#ffffff';
  if (b.toLowerCase() === a.toLowerCase()) b = light(a) ? '#222222' : '#ffffff';
  const txt = light(a) ? '#111111' : '#ffffff';
  const short = esc((team?.short || team?.name || '?').slice(0, 3).toUpperCase());
  const id = `cr${++uid}`;
  const national = team?.kind === 'national';
  const shape = national
    ? 'M50 4 L92 18 L92 50 C92 74 72 90 50 98 C28 90 8 74 8 50 L8 18 Z'
    : 'M12 8 H88 V48 C88 74 70 88 50 96 C30 88 12 74 12 48 Z';
  const stripes = kit.pattern === 'stripes'
    ? [20, 40, 60, 80].map((x) => `<rect x="${x - 5}" y="0" width="10" height="100" fill="${b}"/>`).join('')
    : kit.pattern === 'hoops'
      ? [22, 46, 70].map((y) => `<rect x="0" y="${y}" width="100" height="10" fill="${b}"/>`).join('')
      : kit.pattern === 'half' ? `<rect x="50" y="0" width="50" height="100" fill="${b}"/>` : `<rect x="0" y="62" width="100" height="40" fill="${b}"/>`;
  return `<svg class="crest" viewBox="0 0 100 100" width="${size}" height="${size}" aria-label="${esc(team?.name || '')}">
    <defs><clipPath id="${id}"><path d="${shape}"/></clipPath>
      <linearGradient id="${id}g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".25"/><stop offset=".6" stop-color="#fff" stop-opacity="0"/></linearGradient></defs>
    <g clip-path="url(#${id})"><rect width="100" height="100" fill="${a}"/>${stripes}<rect width="100" height="100" fill="url(#${id}g)"/></g>
    <path d="${shape}" fill="none" stroke="${light(a) && light(b) ? '#333' : '#fff'}" stroke-width="4"/>
    ${national ? '<path d="M50 10 l3 6 6 1 -4.5 4 1 6.5 -5.5 -3 -5.5 3 1 -6.5 -4.5 -4 6 -1z" fill="#ffd93b"/>' : ''}
    <text x="50" y="${national ? 60 : 54}" text-anchor="middle" font-family="system-ui,sans-serif" font-weight="900" font-size="${short.length > 2 ? 26 : 32}"
      fill="${txt}" stroke="${light(a) ? '#fff' : '#000'}" stroke-opacity=".35" stroke-width="1.5" paint-order="stroke">${short}</text>
  </svg>`;
}

/** Trikot als SVG (Muster: plain | stripes | hoops | half) */
export function kitSvg(kit, size = 120, number = '') {
  const a = kit?.shirt || '#888';
  const b = kit?.pattern_color || '#fff';
  const sl = kit?.sleeves || a;
  const shorts = kit?.shorts || '#fff';
  const socks = kit?.socks || a;
  const id = `k${++uid}`;
  const body = 'M30 18 L42 12 C46 18 54 18 58 12 L70 18 L70 70 L30 70 Z';
  const pat = kit?.pattern === 'stripes'
    ? [36, 46, 56, 66].map((x) => `<rect x="${x - 3}" y="0" width="6" height="100" fill="${b}"/>`).join('')
    : kit?.pattern === 'hoops'
      ? [24, 38, 52, 66].map((y) => `<rect x="0" y="${y}" width="100" height="7" fill="${b}"/>`).join('')
      : kit?.pattern === 'half' ? `<rect x="50" y="0" width="50" height="100" fill="${b}"/>` : '';
  const numCol = light(a) ? '#111' : '#fff';
  return `<svg class="kit" viewBox="0 0 100 112" width="${size}" height="${size * 1.12}">
    <defs><clipPath id="${id}"><path d="${body}"/></clipPath></defs>
    <path d="M30 18 L14 30 L22 44 L30 38 Z" fill="${sl}" stroke="#0004"/>
    <path d="M70 18 L86 30 L78 44 L70 38 Z" fill="${sl}" stroke="#0004"/>
    <g clip-path="url(#${id})"><rect width="100" height="100" fill="${a}"/>${pat}</g>
    <path d="${body}" fill="none" stroke="#0005" stroke-width="1.2"/>
    <path d="M42 12 C46 18 54 18 58 12" fill="none" stroke="${b}" stroke-width="2"/>
    ${number ? `<text x="50" y="52" text-anchor="middle" font-family="system-ui,sans-serif" font-weight="800" font-size="20" fill="${numCol}">${esc(number)}</text>` : ''}
    <path d="M30 72 L70 72 L72 90 L53 90 L50 82 L47 90 L28 90 Z" fill="${shorts}" stroke="#0004"/>
    <rect x="32" y="94" width="12" height="16" rx="3" fill="${socks}" stroke="#0004"/>
    <rect x="56" y="94" width="12" height="16" rx="3" fill="${socks}" stroke="#0004"/>
  </svg>`;
}

export const KIT_NAMES = { home: 'Heimtrikot', away: 'Auswärtstrikot', third: 'Ausweichtrikot' };

/** Länder-Kürzel → Name */
export const COUNTRIES = {
  DE: 'Deutschland', AT: 'Österreich', CH: 'Schweiz', ES: 'Spanien', GB: 'England', EN: 'England', FR: 'Frankreich', IT: 'Italien',
  NL: 'Niederlande', PT: 'Portugal', BE: 'Belgien', TR: 'Türkei', SC: 'Schottland', US: 'USA', BR: 'Brasilien', AR: 'Argentinien',
};
export const countryName = (c) => COUNTRIES[String(c || '').toUpperCase()] || c || 'Sonstige';
