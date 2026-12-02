

const AdminAPI = (() => {
  const TOKEN_KEY = 'wb_admin_key';

  function token() {
    return sessionStorage.getItem(TOKEN_KEY) || '';
  }

  function setToken(value) {
    if (value) sessionStorage.setItem(TOKEN_KEY, value);
    else sessionStorage.removeItem(TOKEN_KEY);
  }

  async function call(method, path, body) {
    const headers = {};
    if (body !== undefined) headers['Content-Type'] = 'application/json';
    if (token()) headers['X-Admin-Key'] = token();

    let res;
    try {
      res = await fetch(path, {
        method,
        headers,
        body: body === undefined ? undefined : JSON.stringify(body),
      });
    } catch (_) {
      const err = new Error('Cannot reach the bridge API');
      err.code = 'network';
      throw err;
    }

    if (res.status === 401) {
      setToken('');
      const err = new Error('Admin key rejected');
      err.code = 'auth';
      throw err;
    }

    const text = await res.text();
    let data = null;
    if (text) {
      try { data = JSON.parse(text); } catch (_) { data = null; }
    }

    if (!res.ok) {
      const message =
        (data && data.error && data.error.message) ||
        'Request failed (' + res.status + ')';
      const err = new Error(message);
      err.code = (data && data.error && data.error.code) || 'http';
      err.status = res.status;
      throw err;
    }

    return data;
  }

  async function list() {
    const data = await call('GET', '/admin/keys');
    return (data && data.keys) || [];
  }

  async function create(payload) {
    return call('POST', '/admin/keys', payload);
  }

  async function remove(id) {
    return call('DELETE', '/admin/keys/' + encodeURIComponent(id));
  }

  async function setStatus(id, status) {
    return call('PUT', '/admin/keys/' + encodeURIComponent(id), { status });
  }

  async function topup(id, tokens) {
    return call('POST', '/admin/keys/' + encodeURIComponent(id) + '/topup', { tokens });
  }

  async function resetCounters(id) {
    return call('POST', '/admin/keys/' + encodeURIComponent(id) + '/reset');
  }

  async function listAccounts() {
    return call('GET', '/admin/accounts');
  }

  async function oauthStart() {
    return call('POST', '/admin/oauth/start', {});
  }

  async function oauthPoll() {
    return call('POST', '/admin/oauth/poll', {});
  }

  async function oauthCancel() {
    return call('POST', '/admin/oauth/cancel', {});
  }

  return {
    token,
    setToken,
    list,
    create,
    remove,
    setStatus,
    topup,
    resetCounters,
    listAccounts,
    oauthStart,
    oauthPoll,
    oauthCancel,
    isDemo: () => false,
  };
})();

window.AdminAPI = AdminAPI;
