

const UI = (() => {
  

  const ICONS = {
    key: '<circle cx="15.2" cy="8.8" r="3.4"/><path d="M12.8 11.2 4.5 19.5v-2.6h2.6v-2.6h2.6l2.5-2.5"/>',
    list: '<path d="M4 6.5h16M4 12h16M4 17.5h10"/>',
    sliders: '<path d="M4 8h9M17.5 8H20M4 16h3.5M12 16h8"/><circle cx="15.2" cy="8" r="2.1"/><circle cx="9.8" cy="16" r="2.1"/>',
    plus: '<path d="M12 5.5v13M5.5 12h13"/>',
    refresh: '<path d="M19.5 11a7.5 7.5 0 1 0-2.2 6.1"/><path d="M19.5 5v6h-6"/>',
    trash: '<path d="M4.5 7h15M9.5 7V4.6h5V7M6.8 7l1 12.4h8.4L17.2 7M10.2 10.6v5.6M13.8 10.6v5.6"/>',
    copy: '<rect x="9" y="9" width="10.5" height="11" rx="2.2"/><path d="M15 5.6A1.6 1.6 0 0 0 13.4 4H6.2A2.2 2.2 0 0 0 4 6.2v8.4A1.6 1.6 0 0 0 5.6 16"/>',
    check: '<path d="M5 12.4 9.6 17 19 7"/>',
    x: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>',
    bolt: '<path d="M13.2 3 5.5 13.8h4.9L10 21l7.6-10.9h-4.8L13.2 3z"/>',
    shield: '<path d="M12 3.2 19 6v5.4c0 4.5-2.9 7.9-7 9.4-4.1-1.5-7-4.9-7-9.4V6l7-2.8z"/>',
    more: '<path d="M6.4 12h.01M12 12h.01M17.6 12h.01"/>',
    search: '<circle cx="11" cy="11" r="6.2"/><path d="M19.8 19.8 15.7 15.7"/>',
    lock: '<rect x="5" y="10.2" width="14" height="9.8" rx="2.4"/><path d="M8.4 10.2V7.6a3.6 3.6 0 1 1 7.2 0v2.6"/>',
    alert: '<circle cx="12" cy="12" r="8.6"/><path d="M12 7.8v4.9M12 16.1h.01"/>',
    activity: '<path d="M3 12.5h3.8L9.3 6l4.2 12 2.2-5.5H21"/>',
    gauge: '<path d="M4.2 17.4a8.4 8.4 0 1 1 15.6 0"/><path d="M12 13.4 15.6 9.8"/>',
  };

  function icon(name, cls) {
    const body = ICONS[name] || ICONS.key;
    return (
      '<svg class="ico' + (cls ? ' ' + cls : '') + '" viewBox="0 0 24 24" fill="none" ' +
      'stroke="currentColor" stroke-width="1.6" stroke-linecap="round" ' +
      'stroke-linejoin="round" aria-hidden="true">' + body + '</svg>'
    );
  }

  

  const ESC_MAP = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, (c) => ESC_MAP[c]);
  }

  function round1(v) {
    return String(Math.round(v * 10) / 10).replace(/\.0$/, '');
  }

  function fmt(n) {
    if (n == null || isNaN(n)) return '-';
    n = Number(n);
    if (n === 0) return '0';
    if (n >= 1e9) return round1(n / 1e9) + 'B';
    if (n >= 1e6) return round1(n / 1e6) + 'M';
    if (n >= 1e3) return round1(n / 1e3) + 'K';
    return String(n);
  }

  
  function cap(n) {
    return n === 0 || n == null ? '∞' : fmt(n);
  }

  function pct(used, limit) {
    if (!limit) return null;
    return Math.max(0, Math.min(100, (used / limit) * 100));
  }

  function fillClass(p) {
    if (p == null) return '';
    if (p >= 90) return 'bad';
    if (p >= 70) return 'warn';
    return '';
  }

  

  function toast(message, kind) {
    const host = document.getElementById('toasts');
    if (!host) return;

    const node = document.createElement('div');
    node.className = 'toast' + (kind ? ' ' + kind : '');
    const glyph = kind === 'ok' ? 'check' : kind === 'err' ? 'alert' : kind === 'warn' ? 'alert' : 'bolt';
    node.innerHTML = icon(glyph) + '<span>' + esc(message) + '</span>';
    host.appendChild(node);

    setTimeout(() => {
      node.classList.add('out');
      setTimeout(() => node.remove(), 220);
    }, 3400);
  }

  

  let openCount = 0;

  function modal(opts) {
    const scrim = document.createElement('div');
    scrim.className = 'scrim';

    const box = document.createElement('div');
    box.className = 'modal lg lg-pop';
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-modal', 'true');
    box.setAttribute('aria-labelledby', 'modal-title');
    box.setAttribute('tabindex', '-1');
    if (opts.width) box.style.maxWidth = opts.width + 'px';

    const head = document.createElement('div');
    head.className = 'modal-head';
    head.innerHTML =
      '<h2 id="modal-title">' + esc(opts.title) + '</h2>' +
      (opts.sub ? '<p>' + esc(opts.sub) + '</p>' : '');
    box.appendChild(head);

    if (opts.content) {
      const body = document.createElement('div');
      body.className = 'modal-body';
      body.innerHTML = opts.content;
      box.appendChild(body);
    }

    if (opts.footer) {
      const foot = document.createElement('div');
      foot.className = 'modal-foot';
      foot.innerHTML = opts.footer;
      box.appendChild(foot);
    }

    scrim.appendChild(box);
    document.body.appendChild(scrim);

    openCount += 1;
    document.body.classList.add('is-locked');

    const previous = document.activeElement;
    let closed = false;

    function focusables() {
      return box.querySelectorAll(
        'a[href],button:not([disabled]),input:not([disabled]),select:not([disabled]),' +
        'textarea:not([disabled]),[tabindex]:not([tabindex="-1"])'
      );
    }

    function onKey(e) {
      if (e.key === 'Escape') {
        e.preventDefault();
        close();
        return;
      }
      if (e.key !== 'Tab') return;
      const f = focusables();
      if (!f.length) return;
      const first = f[0];
      const last = f[f.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
    }

    function close() {
      if (closed) return;
      closed = true;
      document.removeEventListener('keydown', onKey, true);
      scrim.classList.add('closing');
      setTimeout(() => {
        scrim.remove();
        openCount -= 1;
        if (openCount <= 0) {
          openCount = 0;
          document.body.classList.remove('is-locked');
        }
        if (opts.onClose) opts.onClose();
        if (previous && previous.focus) {
          try { previous.focus(); } catch (_) {}
        }
      }, 170);
    }

    document.addEventListener('keydown', onKey, true);
    scrim.addEventListener('mousedown', (e) => {
      if (e.target === scrim) close();
    });
    scrim.addEventListener('click', (e) => {
      if (e.target.closest('[data-close]')) close();
    });

    requestAnimationFrame(() => {
      let target = box.querySelector('input:not([type="hidden"]),select,textarea');
      if (!target) target = box.querySelector('.modal-foot .btn-primary,.modal-foot .btn-danger');
      (target || box).focus();
    });

    return { el: box, scrim, close };
  }

  
  function confirm(opts) {
    return new Promise((resolve) => {
      let settled = false;
      const m = modal({
        title: opts.title,
        sub: opts.body,
        width: 392,
        footer:
          '<button class="btn" data-close>Cancel</button>' +
          '<button class="btn ' + (opts.danger ? 'btn-danger' : 'btn-primary') + '" data-yes>' +
          esc(opts.confirmText || 'Confirm') + '</button>',
        onClose: () => {
          if (!settled) { settled = true; resolve(false); }
        },
      });
      m.el.querySelector('[data-yes]').addEventListener('click', () => {
        settled = true;
        m.close();
        resolve(true);
      });
    });
  }

  

  let menuEl = null;

  function closeMenu() {
    if (menuEl) { menuEl.remove(); menuEl = null; }
    document.removeEventListener('click', onMenuOutside, true);
    document.removeEventListener('keydown', onMenuKey, true);
    window.removeEventListener('scroll', closeMenu, true);
  }

  function onMenuOutside(e) {
    if (menuEl && !menuEl.contains(e.target)) closeMenu();
  }

  function onMenuKey(e) {
    if (e.key === 'Escape') { e.stopPropagation(); closeMenu(); }
  }

  function menu(anchor, items) {
    closeMenu();

    const node = document.createElement('div');
    node.className = 'menu';
    node.innerHTML = items
      .map((it) =>
        it.sep
          ? '<div class="sep"></div>'
          : '<button data-k="' + esc(it.key) + '"' + (it.danger ? ' class="danger"' : '') + '>' +
            icon(it.icon || 'bolt') + esc(it.label) + '</button>'
      )
      .join('');
    document.body.appendChild(node);
    menuEl = node;

    const r = anchor.getBoundingClientRect();
    const w = node.offsetWidth;
    const h = node.offsetHeight;
    let left = Math.min(r.right - w, window.innerWidth - w - 10);
    left = Math.max(10, left);
    let top = r.bottom + 6;
    if (top + h > window.innerHeight - 10) top = Math.max(10, r.top - h - 6);
    node.style.left = left + 'px';
    node.style.top = top + 'px';

    node.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-k]');
      if (!btn) return;
      closeMenu();
      const hit = items.filter((i) => i.key === btn.dataset.k)[0];
      if (hit && hit.onSelect) hit.onSelect();
    });

    setTimeout(() => {
      document.addEventListener('click', onMenuOutside, true);
      document.addEventListener('keydown', onMenuKey, true);
      window.addEventListener('scroll', closeMenu, true);
    }, 0);
  }

  

  function meter(label, used, limit) {
    const p = pct(used, limit);
    const width = p == null ? 100 : p;
    return (
      '<div class="meter">' +
        '<div class="meter-top"><span>' + label + '</span>' +
          '<b>' + cap(used) + ' / ' + cap(limit) + '</b></div>' +
        '<div class="track"><div class="fill ' + fillClass(p) + '" ' +
          'style="width:' + width.toFixed(1) + '%"></div></div>' +
      '</div>'
    );
  }

  function rowHTML(key) {
    const q = key.quota || {};
    const revoked = key.status !== 'active';
    const name = key.name || 'unnamed';

    return (
      '<div class="row" data-id="' + esc(key.id) + '">' +
        '<div class="r-main">' +
          '<div class="r-name">' +
            '<i class="dot' + (revoked ? ' off' : '') + '"></i>' +
            '<span class="nm">' + esc(name) + '</span>' +
            (key.secret_masked ? '<span class="tag">' + esc(key.secret_masked) + '</span>' : '') +
          '</div>' +
          '<div class="r-id">' + esc(key.id) +
            (key.rpm ? ' - ' + key.rpm + ' rpm' : ' - no rate limit') + '</div>' +
        '</div>' +
        '<div class="r-meters">' +
          meter('tokens', q.used_tokens, q.tokens) +
          meter('requests', q.used_requests, q.requests) +
        '</div>' +
        '<div class="r-actions">' +
          '<button class="switch" role="switch" aria-checked="' + String(!revoked) + '"' +
            ' aria-label="' + (revoked ? 'Activate ' : 'Revoke ') + esc(name) + '"' +
            ' data-act="toggle" data-id="' + esc(key.id) + '"></button>' +
          '<button class="ibtn" aria-label="More actions for ' + esc(name) + '"' +
            ' data-act="menu" data-id="' + esc(key.id) + '">' + icon('more') + '</button>' +
        '</div>' +
      '</div>'
    );
  }

  function skeletonRows() {
    let out = '';
    for (let i = 0; i < 3; i++) {
      out +=
        '<div class="row" style="pointer-events:none">' +
          '<div class="r-main">' +
            '<div class="sk" style="width:38%;height:12px"></div>' +
            '<div class="sk" style="width:56%;height:9px;margin-top:8px"></div>' +
          '</div>' +
          '<div class="r-meters">' +
            '<div class="meter"><div class="sk" style="height:3px;margin-top:16px"></div></div>' +
            '<div class="meter"><div class="sk" style="height:3px;margin-top:16px"></div></div>' +
          '</div>' +
          '<div class="r-actions"><div class="sk" style="width:38px;height:22px;border-radius:999px"></div></div>' +
        '</div>';
    }
    return out;
  }

  function field(id, label, value, opts) {
    opts = opts || {};
    let control;
    if (opts.options) {
      control =
        '<select class="input" id="' + id + '">' +
        opts.options
          .map(
            (o) =>
              '<option value="' + esc(o[0]) + '"' +
              (String(o[0]) === String(value) ? ' selected' : '') + '>' + esc(o[1]) + '</option>'
          )
          .join('') +
        '</select>';
    } else {
      control =
        '<input class="input" id="' + id + '" type="' + (opts.type || 'text') + '"' +
        ' value="' + esc(value == null ? '' : value) + '"' +
        (opts.placeholder ? ' placeholder="' + esc(opts.placeholder) + '"' : '') +
        (opts.autocomplete ? ' autocomplete="' + opts.autocomplete + '"' : '') + '>';
    }
    return (
      '<div class="field"><label for="' + id + '">' + esc(label) + '</label>' +
      control + '</div>'
    );
  }

  return {
    icon, esc, fmt, cap, pct, fillClass,
    toast, modal, confirm, menu, closeMenu,
    meter, rowHTML, skeletonRows, field,
  };
})();

window.UI = UI;
