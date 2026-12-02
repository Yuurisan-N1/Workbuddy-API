

const Store = (() => {
  const state = {
    keys: [],
    loaded: false,      // data pertama sudah masuk?
    loading: false,
    error: null,
    errorCode: null,
    view: 'keys',       // keys | settings
    q: '',              // kata kunci pencarian
    filter: 'all',      // all | active | revoked
    fresh: false,       // true hanya pada render pertama
  };

  const listeners = new Set();

  function get() {
    return state;
  }

  function subscribe(fn) {
    listeners.add(fn);
    return () => listeners.delete(fn);
  }

  function emit() {
    listeners.forEach((fn) => fn(state));
  }

  function set(patch) {
    Object.assign(state, patch);
    emit();
  }

  
  async function load() {
    if (state.loading) return;
    state.loading = true;
    state.error = null;
    emit();

    const firstLoad = !state.loaded;

    try {
      const keys = await AdminAPI.list();
      state.keys = keys;
      state.loaded = true;
      state.error = null;
      state.errorCode = null;
      state.fresh = firstLoad;
    } catch (err) {
      state.error = err.message;
      state.errorCode = err.code;
      state.loaded = true;
      state.fresh = false;
    } finally {
      state.loading = false;
    }

    emit();
  }

  return { get, subscribe, set, load };
})();

window.Store = Store;
