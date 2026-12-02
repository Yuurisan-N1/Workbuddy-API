

(() => {
  const root = document.getElementById('root');
  let freshUsed = false;

  

  function renderLogin(message) {
    root.innerHTML =
      '<div class="login">' +
        '<form class="login-card lg lg-hero" id="login-form" novalidate>' +
          '<div class="login-mark">' + UI.icon('shield') + '</div>' +
          '<h1>Admin access</h1>' +
          '<p>Enter the admin key to manage API keys on this bridge.</p>' +
          '<div class="field">' +
            '<label for="ak">Admin key</label>' +
            '<input class="input" id="ak" type="password" autocomplete="off" ' +
              'spellcheck="false" placeholder="paste your key">' +
          '</div>' +
          '<p class="login-err" id="lerr" role="alert">' + (message ? UI.esc(message) : '') + '</p>' +
          '<button class="btn btn-primary btn-block" type="submit" id="login-btn">Unlock</button>' +
          '<p class="login-foot">' + UI.icon('lock') + 'Stored in this tab only</p>' +
        '</form>' +
      '</div>';

    const form = document.getElementById('login-form');
    const input = document.getElementById('ak');
    const errEl = document.getElementById('lerr');
    const btn = document.getElementById('login-btn');

    setTimeout(() => input.focus(), 60);

    form.addEventListener('submit', async (e) => {
      e.preventDefault();

      const key = input.value.trim();
      if (!key) {
        errEl.textContent = 'Enter a key first.';
        input.focus();
        return;
      }

      btn.disabled = true;
      btn.textContent = 'Verifying…';
      errEl.textContent = '';

      AdminAPI.setToken(key);
      try {
        const keys = await AdminAPI.list();

        
        mountShell();
        Store.set({
          keys,
          loaded: true,
          loading: false,
          error: null,
          errorCode: null,
          fresh: true,
        });

        UI.toast('Unlocked', 'ok');
      } catch (err) {
        AdminAPI.setToken('');
        btn.disabled = false;
        btn.textContent = 'Unlock';
        errEl.textContent =
          err.code === 'network'
            ? 'Network unreachable. Check the bridge is running.'
            : 'That key was rejected.';
        input.value = '';
        input.focus();
      }
    });
  }

  function lock(message) {
    AdminAPI.setToken('');
    Store.set({
      keys: [],
      loaded: false,
      loading: false,
      error: null,
      errorCode: null,
      view: 'keys',
      q: '',
      filter: 'all',
      fresh: false,
    });
    freshUsed = false;
    renderLogin(message);
  }

  

  function mountShell() {
    root.innerHTML =
      '<div class="shell">' +
        '<aside class="rail">' +
          '<div class="brand">' +
            '<div class="brand-mark">' + UI.icon('key') + '</div>' +
            '<div class="brand-text"><strong>WorkBuddy</strong><span>Bridge admin</span></div>' +
          '</div>' +
          '<nav class="nav" aria-label="Sections">' +
            '<a class="nav-item" href="#keys" data-view="keys">' +
              UI.icon('list') + '<span>Keys</span></a>' +
            '<a class="nav-item" href="#accounts" data-view="accounts">' +
              UI.icon('lock') + '<span>Accounts</span></a>' +
            '<a class="nav-item" href="#settings" data-view="settings">' +
              UI.icon('sliders') + '<span>Settings</span></a>' +
          '</nav>' +
          '<div class="rail-quota">' +
            '<div class="rq-head">Token quota</div>' +
            '<div class="rq-val" id="rq-val">-</div>' +
            '<div class="track" id="rq-track">' +
              '<div class="fill" id="rq-fill" style="width:0%"></div></div>' +
          '</div>' +
        '</aside>' +
        '<main class="main" id="main"></main>' +
      '</div>';

    root.querySelector('.nav').addEventListener('click', (e) => {
      const link = e.target.closest('[data-view]');
      if (!link) return;
      e.preventDefault();
      Store.set({ view: link.dataset.view });
    });

    const main = document.getElementById('main');

    main.addEventListener('click', (e) => {
      const seg = e.target.closest('.seg button');
      if (seg) {
        Store.set({ filter: seg.dataset.filter });
        return;
      }

      const hit = e.target.closest('[data-act]');
      if (!hit) return;
      const act = hit.dataset.act;

      if (act === 'refresh') return doRefresh(hit);
      if (act === 'new') return createModal();
      if (act === 'clear-filter') return Store.set({ q: '', filter: 'all' });
      if (act === 'lock') return lock();

      const key = Store.get().keys.filter((k) => k.id === hit.dataset.id)[0];
      if (!key) return;

      if (act === 'toggle') toggleKey(hit, key);
      else if (act === 'menu') openRowMenu(hit, key);
    });

    main.addEventListener('input', (e) => {
      if (e.target.id === 'q') Store.set({ q: e.target.value });
    });
  }

  function doRefresh(btn) {
    const glyph = btn.querySelector('.ico');
    btn.disabled = true;
    if (glyph) glyph.classList.add('spin');
    Store.load().then(() => {
      btn.disabled = false;
      if (glyph) glyph.classList.remove('spin');
    });
  }

  

  function syncRail() {
    const s = Store.get();

    root.querySelectorAll('.nav-item').forEach((item) => {
      if (item.dataset.view === s.view) item.setAttribute('aria-current', 'page');
      else item.removeAttribute('aria-current');
    });

  }

  function renderView() {
    const main = document.getElementById('main');
    if (!main) return;

    const s = Store.get();
    syncRail();

    if (s.view === 'settings') renderSettings(main);
    else if (s.view === 'accounts') renderAccounts(main);
    else renderKeys(main);

    main.dataset.view = s.view;
  }

  function renderKeys(main) {
    const s = Store.get();

    main.innerHTML =
      '<header class="topbar">' +
        '<div>' +
          '<h1>API keys</h1>' +
          '<p class="sub" id="head-sub">Loading…</p>' +
        '</div>' +
        '<div class="topbar-actions">' +
          '<button class="btn" data-act="refresh">' + UI.icon('refresh') + 'Refresh</button>' +
          '<button class="btn btn-primary" data-act="new">' + UI.icon('plus') + 'New key</button>' +
        '</div>' +
      '</header>' +

      '<section class="stats lg">' +
        '<div class="stat">' +
          '<div class="stat-label">' + UI.icon('bolt') + 'Tokens used</div>' +
          '<div class="stat-value" id="st-tokens">-</div>' +
          '<div class="stat-sub" id="st-tokens-sub">-</div>' +
        '</div>' +
        '<div class="stat">' +
          '<div class="stat-label">' + UI.icon('activity') + 'Requests</div>' +
          '<div class="stat-value" id="st-req">-</div>' +
          '<div class="stat-sub" id="st-req-sub">-</div>' +
        '</div>' +
        '<div class="stat">' +
          '<div class="stat-label">' + UI.icon('key') + 'Active keys</div>' +
          '<div class="stat-value" id="st-active">-</div>' +
          '<div class="stat-sub" id="st-active-sub">-</div>' +
        '</div>' +
        '<div class="stat">' +
          '<div class="stat-label">' + UI.icon('gauge') + 'Avg / request</div>' +
          '<div class="stat-value" id="st-avg">-</div>' +
          '<div class="stat-sub">across all keys</div>' +
        '</div>' +
      '</section>' +

      '<section class="panel lg">' +
        '<div class="panel-head">' +
          '<div class="seg" role="group" aria-label="Filter keys">' +
            '<button data-filter="all" aria-pressed="true">All</button>' +
            '<button data-filter="active" aria-pressed="false">Active</button>' +
            '<button data-filter="revoked" aria-pressed="false">Revoked</button>' +
          '</div>' +
          '<label class="search">' + UI.icon('search') +
            '<input id="q" type="search" placeholder="Search name or ID" ' +
              'autocomplete="off" spellcheck="false" aria-label="Search keys">' +
          '</label>' +
        '</div>' +
        '<div class="rows" id="rows"></div>' +
      '</section>';

    const q = document.getElementById('q');
    if (q && s.q) q.value = s.q;

    freshUsed = false;
    paint();
  }

  let pollTimer = null;

  function renderAccounts(main) {
    main.innerHTML =
      '<header class="topbar">' +
        '<div><h1>Accounts</h1><p class="sub">WorkBuddy accounts in the pool</p></div>' +
      '</header>' +

      '<section class="panel lg" style="margin-bottom:18px">' +
        '<div class="panel-head"><span class="ph-title">Loaded accounts</span></div>' +
        '<div id="account-list" class="srow"><div class="d">loading</div></div>' +
      '</section>' +

      '<section class="panel lg">' +
        '<div class="panel-head"><span class="ph-title">Connect with OAuth</span></div>' +
        '<div class="srow">' +
          '<div><div class="k">New login link</div>' +
            '<div class="d">Open the link in a browser where the workbuddy account is logged in. The bridge saves the token by itself.</div></div>' +
          '<div class="v"><button class="btn btn-primary" data-act="oauth-start">Start</button></div>' +
        '</div>' +
        '<div class="srow" id="oauth-row" style="display:none">' +
          '<div><div class="k">Waiting for approval</div>' +
            '<div class="d"><a id="oauth-link" href="#" target="_blank" rel="noopener">open the login link</a></div></div>' +
          '<div class="v" id="oauth-status">waiting <button class="btn" data-act="oauth-cancel" style="margin-left:8px">Cancel</button></div>' +
        '</div>' +
      '</section>';

    const startBtn = main.querySelector('[data-act="oauth-start"]');
    if (startBtn) {
      startBtn.addEventListener('click', async () => {
        startBtn.disabled = true;
        try {
          const res = await AdminAPI.oauthStart();
          const row = document.getElementById('oauth-row');
          const link = document.getElementById('oauth-link');
          const status = document.getElementById('oauth-status');
          row.style.display = '';
          link.href = res.link;
          status.textContent = 'waiting';
          startPolling(loadAccountList);
        } catch (err) {
          UI.toast(err.message || 'the link could not be created', 'err');
        }
        startBtn.disabled = false;
      });
    }
    loadAccountList();
  }

  function startPolling(after) {
    if (pollTimer) return;
    pollTimer = setInterval(async () => {
      try {
        const res = await AdminAPI.oauthPoll();
        if (res.saved) {
          clearInterval(pollTimer);
          pollTimer = null;
          UI.toast('Account ' + res.nickname + ' was saved, restart the bridge to load it', 'ok');
          if (after) after();
        } else if (!res.pending) {
          clearInterval(pollTimer);
          pollTimer = null;
          const status = document.getElementById('oauth-status');
          if (status) status.textContent = 'link expired, start again';
        }
      } catch (err) {
        clearInterval(pollTimer);
        pollTimer = null;
      }
    }, 4000);
  }

  async function loadAccountList() {
    const box = document.getElementById('account-list');
    if (!box) return;
    try {
      const res = await AdminAPI.listAccounts();
      if (!res.accounts.length) {
        box.innerHTML = '<div class="d">No account yet. Connect one with OAuth below.</div>';
        return;
      }
      box.innerHTML = res.accounts.map((a) =>
        '<div class="srow">' +
          '<div><div class="k">' + UI.esc(a.name) + '</div>' +
            '<div class="d">source ' + a.source + '</div></div>' +
          '<div class="v">' + (a.expires_in > 0 ? Math.floor(a.expires_in / 3600) + 'h left' : 'no expiry') + '</div>' +
        '</div>').join('');
    } catch (err) {
      box.innerHTML = '<div class="d">The account list could not be loaded.</div>';
    }
  }

  function renderSettings(main) {
    const s = Store.get();

    const endpoints = [
      ['GET', '/admin/keys', 'list every key'],
      ['POST', '/admin/keys', 'create a key'],
      ['PUT', '/admin/keys/:id', 'change status'],
      ['DELETE', '/admin/keys/:id', 'delete permanently'],
      ['POST', '/admin/keys/:id/topup', 'add tokens'],
      ['POST', '/admin/keys/:id/reset', 'zero the counters'],
    ];

    main.innerHTML =
      '<header class="topbar">' +
        '<div><h1>Settings</h1><p class="sub">Session and runtime</p></div>' +
      '</header>' +

      '<section class="panel lg" style="margin-bottom:18px">' +
        '<div class="panel-head"><span class="ph-title">Session</span></div>' +
        '<div class="srow">' +
          '<div><div class="k">Admin key</div>' +
            '<div class="d">Held in sessionStorage for this tab only</div></div>' +
          '<div class="v">' + (AdminAPI.token() ? 'active' : 'not set') + '</div>' +
        '</div>' +
        '<div class="srow">' +
          '<div><div class="k">Data source</div>' +
            '<div class="d">Live bridge API</div></div>' +
          '<div class="v">live</div>' +
        '</div>' +
        '<div class="srow">' +
          '<div><div class="k">Origin</div>' +
            '<div class="d">Requests are relative, never cross-origin</div></div>' +
          '<div class="v">' + UI.esc(location.origin) + '</div>' +
        '</div>' +
        '<div class="srow">' +
          '<div><div class="k">Lock panel</div>' +
            '<div class="d">Forget the key and return to the login screen</div></div>' +
          '<button class="btn" data-act="lock">' + UI.icon('lock') + 'Lock</button>' +
        '</div>' +
      '</section>' +

      '<section class="panel lg">' +
        '<div class="panel-head"><span class="ph-title">Endpoints</span></div>' +
        endpoints
          .map((e) => {
            const cls = e[0] === 'GET' ? 'get' : e[0] === 'POST' ? 'post' : e[0] === 'PUT' ? 'put' : 'del';
            return (
              '<div class="ep"><span class="m ' + cls + '">' + e[0] + '</span>' +
              '<span class="p">' + UI.esc(e[1]) + '</span>' +
              '<span class="d">' + UI.esc(e[2]) + '</span></div>'
            );
          })
          .join('') +
      '</section>';

    paintRailQuota(s);
  }

  

  function paint() {
    const s = Store.get();
    const rows = document.getElementById('rows');
    if (!rows) return;

    document.querySelectorAll('.seg button').forEach((b) => {
      b.setAttribute('aria-pressed', String(b.dataset.filter === s.filter));
    });

    const headSub = document.getElementById('head-sub');

    if (!s.loaded && !s.error) {
      if (headSub) headSub.textContent = 'Loading…';
      rows.innerHTML = UI.skeletonRows();
      return;
    }

    if (s.error) {
      if (headSub) headSub.textContent = s.error;
      rows.innerHTML =
        '<div class="empty">' +
          '<div class="empty-ico">' + UI.icon('alert') + '</div>' +
          '<h3>Could not load keys</h3>' +
          '<p>' + UI.esc(s.error) + '</p>' +
          '<button class="btn" data-act="refresh">' + UI.icon('refresh') + 'Try again</button>' +
        '</div>';
      return;
    }

    
    let active = 0;
    let tokensUsed = 0;
    let tokensCap = 0;
    let reqUsed = 0;
    let reqCap = 0;
    let unlimited = false;

    s.keys.forEach((k) => {
      const q = k.quota || {};
      if (k.status === 'active') active += 1;
      tokensUsed += q.used_tokens || 0;
      reqUsed += q.used_requests || 0;
      if (q.tokens) tokensCap += q.tokens;
      else unlimited = true;
      if (q.requests) reqCap += q.requests;
    });

    if (headSub) {
      headSub.textContent =
        s.keys.length + (s.keys.length === 1 ? ' key' : ' keys') + ' - ' + active + ' active';
    }

    setText('st-tokens', UI.fmt(tokensUsed));
    setText('st-tokens-sub', unlimited ? 'no aggregate limit' : 'of ' + UI.fmt(tokensCap) + ' total');
    setText('st-req', UI.fmt(reqUsed));
    setText('st-req-sub', reqCap ? 'of ' + UI.fmt(reqCap) + ' total' : 'no request cap');
    setText('st-active', String(active));
    setText('st-active-sub', 'of ' + s.keys.length + ' total');
    setText('st-avg', reqUsed ? UI.fmt(Math.round(tokensUsed / reqUsed)) : '-');

    paintRailQuota(s);

    
    const q = s.q.trim().toLowerCase();
    const list = s.keys.filter((k) => {
      if (s.filter === 'active' && k.status !== 'active') return false;
      if (s.filter === 'revoked' && k.status === 'active') return false;
      if (!q) return true;
      return (
        String(k.name || '').toLowerCase().indexOf(q) > -1 ||
        String(k.id || '').toLowerCase().indexOf(q) > -1
      );
    });

    if (!s.keys.length) {
      rows.classList.remove('fresh');
      rows.innerHTML =
        '<div class="empty">' +
          '<div class="empty-ico">' + UI.icon('key') + '</div>' +
          '<h3>No API keys yet</h3>' +
          '<p>Create the first key to start accepting requests.</p>' +
          '<button class="btn btn-primary" data-act="new">' + UI.icon('plus') + 'Create key</button>' +
        '</div>';
      return;
    }

    if (!list.length) {
      rows.classList.remove('fresh');
      rows.innerHTML =
        '<div class="empty">' +
          '<div class="empty-ico">' + UI.icon('search') + '</div>' +
          '<h3>Nothing matches</h3>' +
          '<p>No key matches this filter or search term.</p>' +
          '<button class="btn" data-act="clear-filter">Clear filters</button>' +
        '</div>';
      return;
    }

    rows.innerHTML = list.map(UI.rowHTML).join('');

    if (s.fresh && !freshUsed) {
      rows.classList.add('fresh');
      freshUsed = true;
    } else {
      rows.classList.remove('fresh');
    }
  }

  function paintRailQuota(s) {
    const val = document.getElementById('rq-val');
    if (!val) return;

    let used = 0;
    let total = 0;
    let unlimited = false;
    s.keys.forEach((k) => {
      const q = k.quota || {};
      used += q.used_tokens || 0;
      if (q.tokens) total += q.tokens;
      else unlimited = true;
    });

    val.innerHTML = UI.fmt(used) + ' <small>/ ' + (unlimited ? 'no limit' : UI.fmt(total)) + '</small>';

    const fill = document.getElementById('rq-fill');
    const track = document.getElementById('rq-track');
    if (track) track.style.display = unlimited ? 'none' : '';
    if (fill && !unlimited) {
      const p = UI.pct(used, total) || 0;
      fill.style.width = p.toFixed(1) + '%';
      fill.className = 'fill ' + UI.fillClass(p);
    }
  }

  function setText(id, value) {
    const el = document.getElementById(id);
    if (el) el.textContent = value;
  }

  

  async function toggleKey(btn, key) {
    const next = key.status === 'active' ? 'revoked' : 'active';
    btn.setAttribute('aria-checked', String(next === 'active'));
    btn.disabled = true;

    try {
      await AdminAPI.setStatus(key.id, next);
      key.status = next;
      UI.toast(next === 'active' ? 'Key activated' : 'Key revoked', 'ok');
      paint();
    } catch (err) {
      btn.setAttribute('aria-checked', String(key.status === 'active'));
      handleError(err);
    } finally {
      btn.disabled = false;
    }
  }

  function openRowMenu(anchor, key) {
    UI.menu(anchor, [
      { key: 'topup', label: 'Top up quota', icon: 'plus', onSelect: () => topupModal(key) },
      { key: 'reset', label: 'Reset counters', icon: 'refresh', onSelect: () => resetFlow(key) },
      { key: 'copy', label: 'Copy key ID', icon: 'copy', onSelect: () => copyId(key) },
      { sep: true },
      { key: 'delete', label: 'Delete key', icon: 'trash', danger: true, onSelect: () => deleteFlow(key) },
    ]);
  }

  async function copyId(key) {
    try {
      await copyText(key.id);
      UI.toast('Key ID copied', 'ok');
    } catch (_) {
      UI.toast('Copy blocked by the browser', 'err');
    }
  }

  async function deleteFlow(key) {
    const ok = await UI.confirm({
      title: 'Delete this key?',
      body: '“' + (key.name || key.id) + '” stops working immediately. This cannot be undone.',
      confirmText: 'Delete key',
      danger: true,
    });
    if (!ok) return;

    try {
      await AdminAPI.remove(key.id);
      UI.toast('Key deleted', 'ok');
      Store.load();
    } catch (err) {
      handleError(err);
    }
  }

  async function resetFlow(key) {
    const ok = await UI.confirm({
      title: 'Reset usage counters?',
      body: 'Tokens and requests used by “' + (key.name || key.id) + '” go back to zero. Quota limits stay.',
      confirmText: 'Reset counters',
    });
    if (!ok) return;

    try {
      await AdminAPI.resetCounters(key.id);
      UI.toast('Counters reset', 'ok');
      Store.load();
    } catch (err) {
      handleError(err);
    }
  }

  function handleError(err) {
    if (err && err.code === 'auth') {
      lock('Session expired. Enter your admin key again.');
      return;
    }
    UI.toast((err && err.message) || 'Something went wrong', 'err');
  }

  

  function createModal() {
    const m = UI.modal({
      title: 'New API key',
      sub: 'Limits can be changed later with top up.',
      width: 452,
      content:
        '<div class="field" style="margin-bottom:13px">' +
          '<label for="f-name">Name</label>' +
          '<input class="input" id="f-name" type="text" placeholder="e.g. production">' +
        '</div>' +
        '<div class="field" style="margin-bottom:13px">' +
          '<label for="f-rpm">Requests / minute</label>' +
          '<select class="input" id="f-rpm">' +
            '<option value="0">no limit</option><option value="10">10</option>' +
            '<option value="30">30</option><option value="60" selected>60</option>' +
            '<option value="120">120</option>' +
          '</select>' +
        '</div>' +
        '<div class="field" style="margin-bottom:13px">' +
          '<label for="f-tokens">Token quota</label>' +
          '<select class="input" id="f-tokens">' +
            '<option value="unlimited">unlimited</option><option value="500K">500K</option>' +
            '<option value="5M" selected>5M</option><option value="50M">50M</option>' +
            '<option value="1B">1B</option>' +
          '</select>' +
        '</div>' +
        '<div class="field" style="margin-bottom:13px">' +
          '<label for="f-requests">Request quota</label>' +
          '<select class="input" id="f-requests">' +
            '<option value="unlimited">unlimited</option><option value="100">100</option>' +
            '<option value="1000" selected>1 000</option><option value="10000">10 000</option>' +
          '</select>' +
        '</div>' +
        '<div class="field">' +
          '<label for="f-reset">Reset cycle</label>' +
          '<select class="input" id="f-reset">' +
            '<option value="none">none</option><option value="daily">daily</option>' +
            '<option value="weekly">weekly</option><option value="monthly" selected>monthly</option>' +
          '</select>' +
        '</div>',
      footer:
        '<button class="btn" data-close>Cancel</button>' +
        '<button class="btn btn-primary" data-create>Create key</button>',
    });

    const btn = m.el.querySelector('[data-create]');

    async function submit() {
      const name = m.el.querySelector('#f-name').value.trim() || 'unnamed';
      const payload = {
        name,
        tokens: m.el.querySelector('#f-tokens').value,
        requests: m.el.querySelector('#f-requests').value,
        rpm: parseInt(m.el.querySelector('#f-rpm').value, 10) || 0,
        reset: m.el.querySelector('#f-reset').value,
        reset_time: '03:00',
      };

      btn.disabled = true;
      btn.textContent = 'Creating…';

      try {
        const data = await AdminAPI.create(payload);
        m.close();
        UI.toast('Key created', 'ok');
        await Store.load();

        const secret = data && (typeof data.key === 'string' ? data.key : data.key && data.key.secret);
        if (secret) setTimeout(() => secretModal(secret), 190);
      } catch (err) {
        btn.disabled = false;
        btn.textContent = 'Create key';
        handleError(err);
      }
    }

    btn.addEventListener('click', submit);
    m.el.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && e.target.tagName === 'INPUT') {
        e.preventDefault();
        submit();
      }
    });
  }

  function secretModal(secret) {
    const m = UI.modal({
      title: 'Key created',
      sub: 'This is the only time the secret is shown. Store it now.',
      width: 452,
      content:
        '<div class="secret"><code id="sec">' + UI.esc(secret) + '</code>' +
          '<button class="btn" id="sec-copy">' + UI.icon('copy') + 'Copy</button></div>' +
        '<div class="notice">' + UI.icon('alert') +
          '<span>If you lose this value you cannot recover it - you will have to create a new key.</span>' +
        '</div>',
      footer: '<button class="btn btn-primary" data-close>Done</button>',
    });

    const copyBtn = m.el.querySelector('#sec-copy');
    copyBtn.addEventListener('click', () => {
      copyText(secret)
        .then(() => {
          copyBtn.innerHTML = UI.icon('check') + 'Copied';
          UI.toast('Secret copied', 'ok');
          setTimeout(() => { copyBtn.innerHTML = UI.icon('copy') + 'Copy'; }, 2000);
        })
        .catch(() => UI.toast('Copy blocked - select the text manually', 'err'));
    });
  }

  function topupModal(key) {
    const m = UI.modal({
      title: 'Top up quota',
      sub: 'Adds to the limit without touching usage counters.',
      width: 392,
      content: UI.field('f-topup', 'Tokens to add', '5M', {
        options: [['500K', '500K'], ['5M', '5M'], ['50M', '50M'], ['1B', '1B']],
      }),
      footer:
        '<button class="btn" data-close>Cancel</button>' +
        '<button class="btn btn-primary" data-topup>Add tokens</button>',
    });

    const btn = m.el.querySelector('[data-topup]');
    btn.addEventListener('click', async () => {
      btn.disabled = true;
      btn.textContent = 'Adding…';
      try {
        await AdminAPI.topup(key.id, m.el.querySelector('#f-topup').value);
        m.close();
        UI.toast('Quota topped up', 'ok');
        Store.load();
      } catch (err) {
        btn.disabled = false;
        btn.textContent = 'Add tokens';
        handleError(err);
      }
    });
  }

  

  function copyText(text) {
    if (navigator.clipboard && window.isSecureContext) {
      return navigator.clipboard.writeText(text);
    }
    return new Promise((resolve, reject) => {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.style.cssText = 'position:fixed;top:-9999px;opacity:0';
      document.body.appendChild(ta);
      ta.select();
      let ok = false;
      try { ok = document.execCommand('copy'); } catch (_) {}
      ta.remove();
      ok ? resolve() : reject(new Error('copy blocked'));
    });
  }

  

  Store.subscribe((s) => {
    if (s.errorCode === 'auth' && document.getElementById('main')) {
      lock('Session expired. Enter your admin key again.');
      return;
    }

    const main = document.getElementById('main');
    if (!main) return;

    if (main.dataset.view !== s.view) renderView();
    else paint();
  });

  
  document.addEventListener('keydown', (e) => {
    if (e.key !== '/' || e.metaKey || e.ctrlKey || e.altKey) return;
    const t = e.target;
    if (t && (t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.isContentEditable)) return;
    const q = document.getElementById('q');
    if (q) {
      e.preventDefault();
      q.focus();
      q.select();
    }
  });

  

  if (AdminAPI.token()) {
    mountShell();
    Store.load();
  } else {
    renderLogin();
  }
})();
