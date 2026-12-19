# Texturen für die MakeHuman-Figur (wird von build_player_mh.py ausgeführt, braucht dessen Namen:
# V, UV, bodyF, FLIP, M, dom, b(), eyeC, eyeY, eyeZ, HEAD …).
#
# Idee: Für jeden Bildpunkt der Textur ist bekannt, welche Stelle am Körper er zeigt (Dreiecke im
# UV-Raum rastern, 3D-Position interpolieren). Damit lässt sich die Textur „auf den Körper malen“:
# Augenbrauen über den Augen, rote Lippen, Schatten in den Augenhöhlen, Poren überall …
#
# Ergebnis (TEX):
#   skin_albedo  Hautdetails, hell und neutral (das Spiel multipliziert mit dem Hautton)
#   skin_normal  Poren, Falten (Tangentenraum)
#   cloth_normal Trikotstoff (Strickmuster), sock_normal Rippen der Stutzen
#   und game/data/players/kitmap.png: welche Trikot-Zone ein Bildpunkt ist (für Muster, Nummer, Name)
import io as _io
import math as _m

from PIL import Image as _Image

TS = 1024  # Texturgröße


def _png(arr):
    im = _Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))
    bio = _io.BytesIO()
    im.save(bio, 'PNG', compress_level=6)
    return bio.getvalue()


def _noise(n, scale, seed, octaves=4):
    """glattes Rauschen (Summe von Wert-Rauschen), 0..1, kachelbar"""
    rng = np.random.default_rng(seed)
    out = np.zeros((n, n))
    amp, tot = 1.0, 0.0
    for o in range(octaves):
        k = max(2, int(scale * 2 ** o))
        g_ = rng.random((k, k))
        im = _Image.fromarray((g_ * 255).astype(np.uint8)).resize((n, n), _Image.BICUBIC)
        # kachelbar: auf das Gitter wrap-around legen
        out += amp * np.asarray(im, float) / 255.0
        tot += amp
        amp *= 0.5
    return out / tot


def _raster(faces, attrs, nearest=()):
    """Dreiecke im UV-Raum rastern. attrs: Liste von Vertex-Arrays (NV×k). → (Maske, [Bilder])"""
    mask = np.zeros((TS, TS), bool)
    outs = [np.zeros((TS, TS, a.shape[1])) for a in attrs]
    for _, vi, ti in faces:
        for t in tri(vi, ti):
            uv = np.array([[UV[k[1], 0], 1 - UV[k[1], 1]] for k in t]) * TS
            x0, y0 = np.floor(uv.min(axis=0)).astype(int)
            x1, y1 = np.ceil(uv.max(axis=0)).astype(int)
            x0, y0 = max(x0, 0), max(y0, 0)
            x1, y1 = min(x1, TS - 1), min(y1, TS - 1)
            if x1 < x0 or y1 < y0:
                continue
            xs, ys = np.meshgrid(np.arange(x0, x1 + 1) + 0.5, np.arange(y0, y1 + 1) + 0.5)
            a, b_, c = uv
            den = (b_[1] - c[1]) * (a[0] - c[0]) + (c[0] - b_[0]) * (a[1] - c[1])
            if abs(den) < 1e-12:
                continue
            l1 = ((b_[1] - c[1]) * (xs - c[0]) + (c[0] - b_[0]) * (ys - c[1])) / den
            l2 = ((c[1] - a[1]) * (xs - c[0]) + (a[0] - c[0]) * (ys - c[1])) / den
            l3 = 1 - l1 - l2
            ins = (l1 >= -0.02) & (l2 >= -0.02) & (l3 >= -0.02)
            if not ins.any():
                continue
            yy, xx = np.nonzero(ins)
            yy, xx = yy + y0, xx + x0
            mask[yy, xx] = True
            L = np.stack([l1[ins], l2[ins], l3[ins]], axis=1)
            near = np.argmax(L, axis=1)
            for ai, (o, arr) in enumerate(zip(outs, attrs)):
                va = arr[[k[0] for k in t]]
                # Zonen nicht mischen (sonst entstehen am Übergang Zwischenwerte = falsche Zone)
                o[yy, xx] = va[near] if ai in nearest else L @ va
    return mask, outs


def _dilate(img, mask, n=6):
    """Ränder der UV-Inseln nach außen fortsetzen (keine Nähte beim Mip-Mapping)"""
    img = img.copy()
    m = mask.copy()
    for _ in range(n):
        acc = np.zeros_like(img)
        cnt = np.zeros(mask.shape)
        for dy, dx in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            sm = np.roll(m, (dy, dx), (0, 1))
            acc += np.roll(img, (dy, dx), (0, 1)) * sm[..., None]
            cnt += sm
        new = (~m) & (cnt > 0)
        img[new] = acc[new] / cnt[new][:, None]
        m = m | new
    return img


def _height_to_normal(h, strength):
    gy, gx = np.gradient(h)
    n = np.stack([-gx * strength, -gy * strength, np.ones_like(h)], axis=-1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    return (n * 0.5 + 0.5) * 255


def _smooth01(x):
    x = np.clip(x, 0, 1)
    return x * x * (3 - 2 * x)


print('Texturen …')
_fi = [f for f in bodyF]
_vn = NRM
_reg = np.zeros((NV, 1))
for _i, (_k, _v) in enumerate((('torso', 1), ('sleeve_l', 3), ('hips', 5), ('thigh', 5), ('socks', 6), ('boots', 7))):
    _reg[M[_k], 0] = np.where(_reg[M[_k], 0] == 0, _v, _reg[M[_k], 0])
_short = M['sleeve_s'].astype(float)[:, None]
_mask, (_P, _N, _R, _S) = _raster(_fi, [V, _vn, _reg, _short], nearest=(2, 3))
X, Y, Z = _P[..., 0], _P[..., 1], _P[..., 2]

# ---------------------------------------------------------------- Haut: Farbe
_low = _noise(TS, 6, 1, 3)
_mid = _noise(TS, 40, 2, 3)
_pore = _noise(TS, 220, 3, 2)
alb = np.ones((TS, TS, 3)) * 0.93
alb *= (0.98 + 0.04 * _low)[..., None]
alb *= (0.993 + 0.014 * _mid)[..., None]
alb *= (0.99 + 0.02 * _pore)[..., None]
_head = _mask & (Y > HEAD[b('Neck'), 1] - 0.02)
_front = Z > eyeZ - 0.03
_ax = np.abs(X)


def _blob(cx, cy, cz, r):
    return np.exp(-(((_ax - cx) ** 2 + (Y - cy) ** 2 + (Z - cz) ** 2) / (r * r)))


_red = np.array([1.0, 0.8, 0.78])
# Wangen, Nase, Ohren, Lippen etwas röter; Augenhöhlen und Nasenflügel dunkler
_cheek = _blob(0.042, eyeY - 0.035, eyeZ - 0.005, 0.022) * _head
_nose = _blob(0.0, eyeY - 0.04, eyeZ + 0.035, 0.014) * _head
_ear = _blob(0.075, eyeY - 0.01, eyeZ - 0.085, 0.02) * _head
for _w, _s in ((_cheek, 0.35), (_nose, 0.35), (_ear, 0.4)):
    alb *= (1 - _s * _w[..., None] * (1 - _red))
_lips = _head & _front & (Y > eyeY - 0.086) & (Y < eyeY - 0.06) & (_ax < 0.027) & (Z > eyeZ + 0.005)
_lipw = _smooth01((0.027 - _ax) / 0.008) * _lips
alb *= (1 - 0.5 * _lipw[..., None] * (1 - np.array([0.9, 0.55, 0.52])))
_sock = np.exp(-(((_ax - 0.032) ** 2) / 0.0004 + ((Y - eyeY) ** 2) / 0.00025)) * _head * _front
alb *= (1 - 0.22 * _sock)[..., None]
# Augenbrauen: Härchen-Rauschen, weicher Rand
_bx = (_ax - 0.012) / 0.046
_by = (Y - (eyeY + 0.016 + 0.012 * np.sin(np.clip(_bx, 0, 1) * _m.pi) * 0.6)) / 0.011
_brow = _head & _front & (_bx > 0) & (_bx < 1) & (np.abs(_by) < 1)
_bw = _brow * _smooth01(1 - np.abs(_by)) * _smooth01(np.minimum(_bx, 1 - _bx) * 6)
_strands = _noise(TS, 300, 7, 1)
_bw = _bw * (0.55 + 0.6 * _strands)
alb *= (1 - 0.8 * np.clip(_bw, 0, 1)[..., None])
# Bartschatten (leicht, dunkle Haut zeigt ihn kaum): das Spiel legt Bärte als eigene Flächen darüber
_jaw = _head & _front & (Y < eyeY - 0.05) & ~_lips
alb *= (1 - 0.06 * _jaw * (0.6 + 0.4 * _pore))[..., None]
# Knie, Ellbogen, Fingerknöchel leicht gerötet
_knee = np.exp(-(((Y - HEAD[b('LeftLeg'), 1]) ** 2) / 0.0012)) * (Z > 0.02) * (_ax > 0.05)
alb *= (1 - 0.12 * _knee[..., None] * (1 - _red))
alb = _dilate(alb * 255, _mask)
TEX['skin_albedo'] = _png(alb)

# ---------------------------------------------------------------- Haut: Normalen
_h = 0.03 * _pore + 0.02 * _mid
# Stirnfalten (fein), Lippenrillen
_fore = _head & _front & (Y > eyeY + 0.03) & (Y < eyeY + 0.07)
_h += 0.25 * _fore * np.sin((Y - eyeY) * 900) * 0.5
_h += 0.3 * _lipw * np.sin(X * 2500) * 0.5
TEX['skin_normal'] = _png(_dilate(_height_to_normal(_h, 1.4), _mask))

# ---------------------------------------------------------------- Stoff (Trikot, Hose), Stutzen
_yy, _xx = np.mgrid[0:TS, 0:TS] / TS
_knit = 0.5 + 0.5 * np.sin((_xx * 3 + _yy) * 2 * _m.pi * 140) * np.sin((_xx * 3 - _yy) * 2 * _m.pi * 140)
_knit = 0.8 * _knit + 0.2 * _noise(TS, 90, 11, 2)
# Falten an Achseln, Taille, Ellbogen (aus der Körperlage)
_fold = np.zeros((TS, TS))
_arm_y = HEAD[b('LeftArm'), 1]
#_fold += np.exp(-((Y - (_arm_y - 0.08)) ** 2) / 0.003) * (_ax > 0.12) * np.sin(Z * 180 + Y * 60)
#_fold += np.exp(-((Y - (HEAD[b('Hips'), 1] + 0.12)) ** 2) / 0.002) * np.sin(_ax * 140 + Z * 90) * 0.7
_fold += _noise(TS, 8, 12, 2) * 0.8
_cloth_h = 0.5 * _knit + 0.3 * _fold
TEX['cloth_normal'] = _png(_dilate(_height_to_normal(_cloth_h, 1.2), _mask))
_rib = 0.5 + 0.5 * np.sin(np.arctan2(X - np.sign(X) * 0.15, Z) * 40)
TEX['sock_normal'] = _png(_dilate(_height_to_normal(_rib * _mask + 0.2 * _knit, 1.5), _mask))

# ---------------------------------------------------------------- Trikot-Zonen (für das Spiel)
# R: Zone (0 nichts, 1 Rumpf, 2 Kragen, 3 Ärmel, 4 Bündchen, 5 Hose, 6 Stutzen, 7 Schuh)
# G: Winkel um den Körper (0..255, 128 = vorn Mitte, 0/255 = hinten Mitte; Ärmel: um den Arm)
# B: Höhe in der Zone (0 unten … 255 oben)
_zone = np.rint(_R[..., 0]).astype(int) * _mask
_zone[(_zone == 3) & (_S[..., 0] > 0.5)] = 8  # Kurzarm-Bereich (kurze Ärmel enden dort)
_ang = np.arctan2(X, Z)  # 0 vorn
_waist = HEAD[b('Hips'), 1] + 0.10
_neck = HEAD[b('Neck'), 1]
_hgt = np.zeros((TS, TS))
_t = (_zone == 1)
_hgt[_t] = (Y[_t] - _waist) / (_neck - _waist)
_z5 = (_zone == 5)
_hgt[_z5] = (Y[_z5] - (HEAD[b('LeftLeg'), 1] + 0.09)) / (_waist - HEAD[b('LeftLeg'), 1] - 0.09)
_z6 = (_zone == 6)
_hgt[_z6] = (Y[_z6] - (HEAD[b('LeftFoot'), 1] + 0.05)) / (HEAD[b('LeftLeg'), 1] - 0.07 - HEAD[b('LeftFoot'), 1] - 0.05)
_arm = (_zone == 3) | (_zone == 8)
_sx = np.sign(X)
for _side, _sgn in (('Left', 1), ('Right', -1)):
    a_, t_ = HEAD[b(_side + 'Arm')], TAIL[b(_side + 'ForeArm')]
    ax_ = (t_ - a_) / np.linalg.norm(t_ - a_)
    sel = _arm & (_sx == _sgn)
    rel = _P[sel] - a_
    _hgt[sel] = 1 - (rel @ ax_) / np.linalg.norm(t_ - a_)
    perp = rel - np.outer(rel @ ax_, ax_)
    _ang[sel] = np.arctan2(perp[:, 0] * _sgn, perp[:, 2])
# Kragen und Ärmelbündchen
_zone[_t & (_hgt > 0.93) & (np.abs(_ang) < 1.2)] = 2
_g = ((_ang / (2 * _m.pi) + 0.5) * 255) % 256
_kit = np.stack([_zone * 30, _g, np.clip(_hgt, 0, 1) * 255], axis=-1)
_kit = _kit * _mask[..., None]
# Inselränder: Wert des nächsten Bildpunkts übernehmen (nicht mitteln – gemittelte Zonen wären falsche Zonen)
from scipy.ndimage import distance_transform_edt as _edt
_km = _mask & (_zone > 0)
_dist, (_iy, _ix) = _edt(~_km, return_indices=True)
_kit = np.where((_dist <= 10)[..., None], _kit[_iy, _ix], 0)
_ks = 512
_kim = _Image.fromarray(_kit.astype(np.uint8)).resize((_ks, _ks), _Image.NEAREST)
_kp = os.path.join(ROOT, 'game', 'data', 'players', 'kitmap.png')
os.makedirs(os.path.dirname(_kp), exist_ok=True)
_kim.save(_kp)
print(f'  Texturen: {", ".join(TEX)}; Trikot-Zonen → {_kp}')
