// Anbindung an wuefl-libs (Banner, Dialoge). Lädt die Module von der
// konfigurierten Basis-URL und fällt ohne Internet auf einfache Varianten zurück.
export const WUEFL_BASE = (localStorage.getItem('wkick.wuefl') || 'https://open.wuefl.de/wuefl-libs/').replace(/\/?$/, '/');

let bannerMod = null;
let dialogMod = null;

async function load(path) {
  try {
    return await import(/* @vite-ignore */ WUEFL_BASE + path);
  } catch (e) {
    console.warn('wuefl-libs nicht erreichbar:', path, e);
    return null;
  }
}

export function esc(s) {
  return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

/** Benachrichtigung (info | success | warning | error) */
export async function banner(text, type = 'info', duration = 3500) {
  bannerMod ??= (await load('banner/banner.js')) || false;
  if (bannerMod && bannerMod.showBanner) return bannerMod.showBanner(esc(text), type, duration);
  // Fallback
  const el = document.createElement('div');
  el.className = `wk-toast wk-toast--${type}`;
  el.textContent = text;
  document.body.append(el);
  setTimeout(() => el.remove(), duration);
}

/** Dialog (Promise → { submit, data, action }) */
export async function dialog(o) {
  dialogMod ??= (await load('userDialog/userDialog.js')) || false;
  if (dialogMod && dialogMod.userDialog) {
    const res = await dialogMod.userDialog({ position: 'center', ...o });
    return typeof res === 'boolean' ? { submit: res, data: {} } : res;
  }
  // Fallback mit <dialog>
  return new Promise((resolve) => {
    const d = document.createElement('dialog');
    d.className = 'wk-dialog card';
    d.innerHTML = `<h3>${o.title}</h3><div>${o.content || ''}</div>
      <div class="wk-row">${o.onlyConfirm ? '' : `<button class="button" data-nav value="cancel">${esc(o.cancelText || 'Abbrechen')}</button>`}
      <button class="button hightlight" data-nav value="ok">${esc(o.confirmText || 'OK')}</button></div>`;
    document.body.append(d);
    d.addEventListener('click', (e) => {
      const b = e.target.closest('button');
      if (!b) return;
      const data = Object.fromEntries(new FormData(d.querySelector('form') || document.createElement('form')));
      d.close(); d.remove();
      resolve({ submit: b.value === 'ok', data, action: b.value === 'ok' ? 'submit' : 'cancel' });
    });
    d.showModal();
    d.querySelector('button[value=ok]').focus();
  });
}

export async function confirm(title, text, confirmText = 'Ja', cancelText = 'Nein', type = 'normal') {
  const r = await dialog({ title, content: `<p>${text}</p>`, confirmText, cancelText, type });
  return !!r.submit;
}
